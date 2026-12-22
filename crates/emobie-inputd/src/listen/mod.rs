//! Trigger matching from one or more keyboard event devices.
//!
//! Key → char mapping uses libxkbcommon (session layout via XKB_DEFAULT_*).
//! Expansion runs on key *release* of the completing key so the focused app
//! has committed the trigger before we erase it.

mod devices;
mod keys;

pub use devices::can_listen;

use evdev::raw_stream::RawDevice;
use evdev::{InputEventKind, Synchronization};
use keys::{expire_stale_pending, handle_key, trim_buffer, PendingExpand};
use nix::poll::{poll, PollFd, PollFlags, PollTimeout};
use std::collections::HashSet;
use std::os::fd::{AsRawFd, BorrowedFd};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use crate::matcher::TriggerTrie;

use devices::list_input_paths;

/// Hotplug scan interval — avoid opening every event node more often than needed.
const HOTPLUG_INTERVAL: Duration = Duration::from_secs(5);
/// How long a device thread waits for input before re-checking `enabled`/`stop`.
const DEVICE_POLL_MS: u16 = 500;
/// Idle wait while expansion is disabled (no keyboard device is open).
const DISABLED_RECHECK: Duration = Duration::from_secs(1);

struct Shared {
    enabled: Arc<AtomicBool>,
    trie: Arc<Mutex<TriggerTrie>>,
    stop: Arc<AtomicBool>,
}

static SHARED: OnceLock<Shared> = OnceLock::new();
static STARTED: AtomicBool = AtomicBool::new(false);

/// Register the state the listener needs. Does not start listening.
pub fn configure(enabled: Arc<AtomicBool>, trie: Arc<Mutex<TriggerTrie>>, stop: Arc<AtomicBool>) {
    let _ = SHARED.set(Shared {
        enabled,
        trie,
        stop,
    });
}

/// Start the keyboard listener (once). Called only when expansion is enabled,
/// so a daemon that is only used for paste never opens keyboard event nodes.
pub fn ensure_running() {
    let Some(shared) = SHARED.get() else {
        return;
    };
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    spawn_listener(
        shared.enabled.clone(),
        shared.trie.clone(),
        shared.stop.clone(),
    );
}

/// Wait until the device has input (or the timeout elapses). Returns true when
/// there is something to read or the fd reported an error/hangup.
fn wait_readable(device: &RawDevice) -> bool {
    // SAFETY: `device` owns the fd and outlives this call.
    let fd = unsafe { BorrowedFd::borrow_raw(device.as_raw_fd()) };
    let mut fds = [PollFd::new(fd, PollFlags::POLLIN)];
    match poll(&mut fds, PollTimeout::from(DEVICE_POLL_MS)) {
        Ok(0) => false,
        Ok(_) => true,
        Err(_) => true,
    }
}

/// Bumped on resume: device threads close and the scan reopens them, since
/// an fd held across suspend can stay open yet never deliver events again.
static RESUME_EPOCH: AtomicU64 = AtomicU64::new(0);
/// Longer than `DEVICE_POLL_MS`, so device threads have exited (freeing their
/// slot) before the rescan, and udev has re-announced devices.
const RESUME_RESCAN_DELAY: Duration = Duration::from_millis(800);

/// Wakes the hotplug scan from its wait on resume.
static RESCAN_LOCK: Mutex<()> = Mutex::new(());
static RESCAN: Condvar = Condvar::new();

pub fn note_resume() {
    {
        // Under the lock, so a scan about to wait can't miss it.
        let _scan = RESCAN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        RESUME_EPOCH.fetch_add(1, Ordering::AcqRel);
    }
    RESCAN.notify_all();
    if let Some(pending) = PENDING_HOLDER.get() {
        if let Ok(mut guard) = pending.lock() {
            *guard = None;
        }
    }
    if let Some(buffer) = BUFFER_HOLDER.get() {
        if let Ok(mut guard) = buffer.lock() {
            guard.clear();
        }
    }
}

/// Sleep for `interval`, returning early (after a short settle) on resume.
fn sleep_until_rescan(interval: Duration) {
    let epoch = RESUME_EPOCH.load(Ordering::Acquire);
    let scan = RESCAN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let waited = RESCAN.wait_timeout_while(scan, interval, |()| {
        RESUME_EPOCH.load(Ordering::Acquire) == epoch
    });
    let resumed = waited.is_ok_and(|(_, timeout)| !timeout.timed_out());
    if resumed {
        thread::sleep(RESUME_RESCAN_DELAY);
    }
}

/// Wake-ups in a row that read nothing before a device counts as spinning.
const SPIN_LIMIT: u32 = 50;
/// Pause before a spinning device is reopened, so it can't eat a CPU core.
const SPIN_BACKOFF: Duration = Duration::from_secs(2);

/// Counts poll wake-ups that read no events. A device whose fd keeps polling
/// readable with nothing to read would otherwise loop without ever blocking.
#[derive(Default)]
struct SpinGuard {
    empty_in_a_row: u32,
}

impl SpinGuard {
    /// Record one read; true once the device has spun `SPIN_LIMIT` times in a row.
    fn empty_read(&mut self, empty: bool) -> bool {
        if empty {
            self.empty_in_a_row += 1;
        } else {
            self.empty_in_a_row = 0;
        }
        self.empty_in_a_row >= SPIN_LIMIT
    }
}

/// Last time any key event arrived (ms since the epoch).
static LAST_KEY_EVENT_MS: AtomicU64 = AtomicU64::new(0);
/// Set after a SYN_DROPPED so the next scan reconciles held keys at once.
static RECONCILE_NOW: AtomicBool = AtomicBool::new(false);
/// Keys must be quiet this long before held keys are checked against the kernel.
const RECONCILE_QUIET_MS: u64 = 1_500;

/// Keys the keymap thinks are held but no keyboard reports down lost their
/// release (device reopened mid-press, suspend, SYN_DROPPED). Left alone, a
/// stuck Ctrl/Alt/Super makes every key look like a shortcut and no trigger
/// matches until that modifier is pressed again.
fn reconcile_held() {
    let force = RECONCILE_NOW.swap(false, Ordering::AcqRel);
    let keymap = crate::keymap::shared();
    if !keymap.any_held() {
        return;
    }
    let quiet = keys::now_ms().saturating_sub(LAST_KEY_EVENT_MS.load(Ordering::Relaxed));
    if !force && quiet < RECONCILE_QUIET_MS {
        return;
    }
    let Some(down) = devices::keys_down() else {
        return;
    };
    let _gate = KEY_HANDLER.lock().unwrap_or_else(|e| e.into_inner());
    let released = keymap.release_keys_not_in(&down);
    if released > 0 {
        crate::diag::problem(crate::diag::Level::WARN, &format!(
            "[EMOBIE-008] {released} key(s) were stuck down after a lost release; cleared"
        ));
    }
}

static PENDING_HOLDER: OnceLock<Arc<Mutex<Option<PendingExpand>>>> = OnceLock::new();
static BUFFER_HOLDER: OnceLock<Arc<Mutex<String>>> = OnceLock::new();
/// Serialize key handling across device threads that share one buffer/pending.
static KEY_HANDLER: Mutex<()> = Mutex::new(());

/// Drop any pending expand (e.g. when expansion is disabled), restoring the
/// trigger into the match buffer so it stays aligned with the focused app.
pub fn clear_pending() {
    let Some(pending) = PENDING_HOLDER.get() else {
        return;
    };
    let Some(buffer) = BUFFER_HOLDER.get() else {
        if let Ok(mut guard) = pending.lock() {
            *guard = None;
        }
        return;
    };
    let cancelled = {
        let Ok(mut guard) = pending.lock() else {
            return;
        };
        guard.take()
    };
    if let Some(p) = cancelled {
        if let Ok(mut guard) = buffer.lock() {
            guard.push_str(&p.trigger);
            trim_buffer(&mut guard, crate::state::MAX_TRIGGER_LEN);
        }
    }
}

/// Push text back into the match buffer (e.g. when a queued expand is cancelled).
pub fn restore_to_buffer(text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(buffer) = BUFFER_HOLDER.get() {
        if let Ok(mut guard) = buffer.lock() {
            guard.push_str(text);
            trim_buffer(&mut guard, crate::state::MAX_TRIGGER_LEN);
        }
    }
}

fn spawn_device_thread(
    path: PathBuf,
    enabled: Arc<AtomicBool>,
    trie: Arc<Mutex<TriggerTrie>>,
    buffer: Arc<Mutex<String>>,
    pending: Arc<Mutex<Option<PendingExpand>>>,
    stop: Arc<AtomicBool>,
    alive: Arc<Mutex<HashSet<PathBuf>>>,
) {
    thread::spawn(move || {
        // Whatever happens below (including a panic, e.g. no xkb data on the
        // host), the path must leave `alive` so the hotplug scan can retry it.
        let cleanup_path = path.clone();
        let cleanup_alive = alive.clone();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let keymap = crate::keymap::shared();
            let epoch = RESUME_EPOCH.load(Ordering::Acquire);
            let result = (|| -> Result<(), ()> {
                let mut device = RawDevice::open(&path).map_err(|_| ())?;
                let mut spin = SpinGuard::default();
                loop {
                    if stop.load(Ordering::Relaxed) || RESUME_EPOCH.load(Ordering::Acquire) != epoch {
                        return Ok(());
                    }
                    // Expansion switched off: close the device promptly instead of
                    // continuing to read the keyboard.
                    if !enabled.load(Ordering::Relaxed) {
                        if let Ok(mut guard) = buffer.lock() {
                            guard.clear();
                        }
                        return Ok(());
                    }
                    keymap.reload_periodically();
                    expire_stale_pending(&pending, &buffer);
                    if !wait_readable(&device) {
                        continue;
                    }
                    // Raw reads, not evdev's synced stream: the synced stream holds a
                    // frame back until its SYN_REPORT (a key release could wait for the
                    // next key) and replays state after SYN_DROPPED itself. Keys only
                    // need the events; a lost release is repaired by `reconcile_held`.
                    let events: Vec<_> = match device.fetch_events() {
                        Ok(events) => events.collect(),
                        Err(_) => {
                            thread::sleep(Duration::from_millis(50));
                            return Err(());
                        }
                    };
                    if spin.empty_read(events.is_empty()) {
                        crate::diag::problem(crate::diag::Level::WARN, &format!(
                            "[EMOBIE-008] {} kept waking with nothing to read; reopening it",
                            device.name().unwrap_or("input device")
                        ));
                        thread::sleep(SPIN_BACKOFF);
                        return Err(());
                    }
                    keymap.reload_if_layout_changed();
                    for event in events {
                        match event.kind() {
                            InputEventKind::Key(key) => {
                                let _gate = KEY_HANDLER.lock().unwrap_or_else(|e| e.into_inner());
                                LAST_KEY_EVENT_MS.store(keys::now_ms(), Ordering::Relaxed);
                                handle_key(
                                    key,
                                    event.value(),
                                    keymap,
                                    &enabled,
                                    &buffer,
                                    &trie,
                                    &pending,
                                );
                            }
                            // The kernel dropped events: what was typed is unknown.
                            InputEventKind::Synchronization(Synchronization::SYN_DROPPED) => {
                                let _gate = KEY_HANDLER.lock().unwrap_or_else(|e| e.into_inner());
                                if let Ok(mut guard) = buffer.lock() {
                                    guard.clear();
                                }
                                RECONCILE_NOW.store(true, Ordering::Release);
                            }
                            _ => {}
                        }
                    }
                }
            })();
            let _ = result;
        }));
        let _ = cleanup_alive
            .lock()
            .map(|mut guard| guard.remove(&cleanup_path));
    });
}

fn spawn_listener(enabled: Arc<AtomicBool>, trie: Arc<Mutex<TriggerTrie>>, stop: Arc<AtomicBool>) {
    thread::spawn(move || {
        let buffer = Arc::new(Mutex::new(String::new()));
        let pending = Arc::new(Mutex::new(None));
        let _ = PENDING_HOLDER.set(pending.clone());
        let _ = BUFFER_HOLDER.set(buffer.clone());
        let alive = Arc::new(Mutex::new(HashSet::<PathBuf>::new()));
        loop {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if !enabled.load(Ordering::Relaxed) {
                thread::sleep(DISABLED_RECHECK);
                continue;
            }
            reconcile_held();
            let paths = list_input_paths();
            if paths.is_empty() {
                sleep_until_rescan(HOTPLUG_INTERVAL);
                continue;
            }
            for path in paths {
                let already = alive.lock().map(|g| g.contains(&path)).unwrap_or(true);
                if already {
                    continue;
                }
                if let Ok(mut guard) = alive.lock() {
                    guard.insert(path.clone());
                }
                spawn_device_thread(
                    path,
                    enabled.clone(),
                    trie.clone(),
                    buffer.clone(),
                    pending.clone(),
                    stop.clone(),
                    alive.clone(),
                );
            }
            sleep_until_rescan(HOTPLUG_INTERVAL);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{note_resume, sleep_until_rescan, SpinGuard, RESUME_RESCAN_DELAY, SPIN_LIMIT};
    use std::time::{Duration, Instant};

    #[test]
    fn a_resume_ends_the_wait_between_scans() {
        let start = Instant::now();
        let waiting = std::thread::spawn(|| sleep_until_rescan(Duration::from_secs(20)));
        std::thread::sleep(Duration::from_millis(50));
        note_resume();
        waiting.join().unwrap();
        assert!(start.elapsed() >= RESUME_RESCAN_DELAY);
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn spin_guard_trips_only_on_empty_reads_in_a_row() {
        let mut guard = SpinGuard::default();
        for _ in 0..SPIN_LIMIT - 1 {
            assert!(!guard.empty_read(true));
        }
        assert!(!guard.empty_read(false));
        for _ in 0..SPIN_LIMIT - 1 {
            assert!(!guard.empty_read(true));
        }
        assert!(guard.empty_read(true));
    }
}
