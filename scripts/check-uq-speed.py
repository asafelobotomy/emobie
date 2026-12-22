#!/usr/bin/env python3
"""uq-speed 1.0.1: does this app open quickly, rest while nothing happens, and quit?

    check-uq-speed.py [options] -- ./build/app [arguments]

Opens the app's real window on its own X server (Xvfb), with a home folder and a session bus of
its own, then checks:

  open   the window is up within --open ms (the best of --runs starts, since CI machines stutter)
  idle   over --idle seconds with nobody touching it, the app and the programs it starts use at
         most --cpu percent of one core and wake at most --wakeups times a second
  quit   asked to close, it is gone within --quit ms. --hides: closing hides it to the tray, so
         the window has to go, and the process on SIGTERM

Prints one line per check and leaves with 1 when one fails. Needs Python 3, Xvfb, libX11 and
dbus-run-session. The limits are generous: they catch a page that never stops animating or a
timer at 250 a second, not a few milliseconds.
"""
import argparse
import ctypes
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

TICKS = os.sysconf("SC_CLK_TCK")


class Attributes(ctypes.Structure):  # XWindowAttributes
    _fields_ = [(n, ctypes.c_int) for n in ("x", "y", "width", "height", "border", "depth")] + [
        ("visual", ctypes.c_void_p), ("root", ctypes.c_ulong), ("cls", ctypes.c_int),
        ("bit_gravity", ctypes.c_int), ("win_gravity", ctypes.c_int),
        ("backing_store", ctypes.c_int), ("planes", ctypes.c_ulong), ("pixel", ctypes.c_ulong),
        ("save_under", ctypes.c_int), ("colormap", ctypes.c_ulong), ("installed", ctypes.c_int),
        ("map_state", ctypes.c_int), ("rest", ctypes.c_byte * 64)]


class ClientMessage(ctypes.Structure):  # XClientMessageEvent, padded to an XEvent
    _fields_ = [("type", ctypes.c_int), ("serial", ctypes.c_ulong), ("send", ctypes.c_int),
                ("display", ctypes.c_void_p), ("window", ctypes.c_ulong),
                ("message", ctypes.c_ulong), ("format", ctypes.c_int),
                ("data", ctypes.c_long * 5), ("rest", ctypes.c_byte * 128)]


class Screen:
    """The little of libX11 this needs: which windows are up, and asking one to close."""

    def __init__(self, name):
        x = self.x = ctypes.CDLL("libX11.so.6")
        x.XOpenDisplay.restype = ctypes.c_void_p
        x.XDefaultRootWindow.restype = x.XInternAtom.restype = ctypes.c_ulong
        self.ignore = ctypes.CFUNCTYPE(ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p)(
            lambda *_: 0)  # a window can go between two questions
        x.XSetErrorHandler(self.ignore)
        self.d = None
        end = time.monotonic() + 15
        while not self.d and time.monotonic() < end:
            time.sleep(0.05)
            self.d = x.XOpenDisplay(name.encode())
        if not self.d:
            sys.exit("check-uq-speed: Xvfb didn't start")
        self.d = ctypes.c_void_p(self.d)
        self.root = ctypes.c_ulong(x.XDefaultRootWindow(self.d))

    def windows(self):
        """The windows on screen that are big enough to be an app's."""
        root, parent = ctypes.c_ulong(), ctypes.c_ulong()
        kids, n = ctypes.POINTER(ctypes.c_ulong)(), ctypes.c_uint()
        self.x.XQueryTree(self.d, self.root, ctypes.byref(root), ctypes.byref(parent),
                          ctypes.byref(kids), ctypes.byref(n))
        found = []
        for i in range(n.value):
            a = Attributes()
            ok = self.x.XGetWindowAttributes(self.d, ctypes.c_ulong(kids[i]), ctypes.byref(a))
            if ok and a.map_state == 2 and a.width >= 120 and a.height >= 80:
                found.append(kids[i])
        if n.value:
            self.x.XFree(kids)
        return found

    def ask_to_close(self, window):
        atom = lambda name: self.x.XInternAtom(self.d, name, 0)
        e = ClientMessage(type=33, send=1, display=self.d, window=window,
                          message=atom(b"WM_PROTOCOLS"), format=32)
        e.data[0] = atom(b"WM_DELETE_WINDOW")
        self.x.XSendEvent(self.d, ctypes.c_ulong(window), 0, ctypes.c_long(0), ctypes.byref(e))
        self.x.XFlush(self.d)


def family(pid):
    """pid and everything under it."""
    pids = [pid]
    for p in pids:
        try:
            for t in os.listdir(f"/proc/{p}/task"):
                with open(f"/proc/{p}/task/{t}/children") as f:
                    pids += [int(c) for c in f.read().split()]
        except OSError:
            pass
    return pids


def used(pid):
    """(CPU seconds, wake-ups) so far of pid's family, with the children that already ended."""
    cpu = wakes = 0
    for p in family(pid):
        try:
            with open(f"/proc/{p}/stat") as f:
                cpu += sum(int(v) for v in f.read().rsplit(")", 1)[1].split()[11:15])
            for t in os.listdir(f"/proc/{p}/task"):
                with open(f"/proc/{p}/task/{t}/status") as f:
                    wakes += next(int(l.split()[1]) for l in f if l.startswith("voluntary"))
        except (OSError, StopIteration):
            pass
    return cpu / TICKS, wakes


def until(done, ms):
    """Milliseconds until done() holds, or None after ms."""
    start = time.monotonic()
    while (now := (time.monotonic() - start) * 1000) <= ms:
        if done():
            return now
        time.sleep(0.005)
    return None


def started_here(home):
    """What still runs of all that got our home folder: an engine, a daemon, a portal."""
    mark, found = f"UQ_SPEED_HOME={home}".encode(), []
    for p in filter(str.isdigit, os.listdir("/proc")):
        try:
            with open(f"/proc/{p}/environ", "rb") as f:
                if mark in f.read().split(b"\0") and int(p) != os.getpid():
                    found.append(int(p))
        except OSError:
            pass
    return found


def mounts(home):
    """What is mounted under our home folder, the innermost first."""
    with open("/proc/self/mounts") as f:
        paths = [re.sub(r"\\([0-7]{3})", lambda m: chr(int(m[1], 8)), l.split()[1]) for l in f]
    return [p for p in reversed(paths) if p.startswith(home + "/")]


def clean_up(home):
    """End what the app left running, undo what that mounted (the document portal has a FUSE
    folder at run/doc) and remove our home folder. None of it changes how the check ended."""
    for s in (signal.SIGTERM, signal.SIGKILL):
        for p in started_here(home):
            try:
                os.kill(p, s)
            except OSError:
                pass
        if until(lambda: not started_here(home), 3000) is not None:
            break
    for m in mounts(home):
        for tool in filter(shutil.which, ("fusermount3", "fusermount")):
            if subprocess.call([tool, "-u", "-z", m], stderr=subprocess.DEVNULL) == 0:
                break
    if left := mounts(home):  # deleting would reach through it, into what is mounted
        print(f"check-uq-speed: note: {left[0]} is still mounted, so {home} stays")
    else:  # not TemporaryDirectory: its ignore_cleanup_errors still raises when a chmod fails
        shutil.rmtree(home, ignore_errors=True)


class App:
    """One start of the app: the bus is started once, before, so it isn't part of the time."""

    def __init__(self, command, env, log):
        self.p = subprocess.Popen(command, env=env, stdout=log, stderr=log,
                                  start_new_session=True)

    def gone(self):
        return self.p.poll() is not None

    def end(self):
        for s in (signal.SIGTERM, signal.SIGKILL):
            if self.gone():
                break
            try:
                os.killpg(self.p.pid, s)
            except ProcessLookupError:
                break
            until(self.gone, 3000)


def options():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--open", type=float, default=4000, metavar="MS")
    p.add_argument("--runs", type=int, default=3, metavar="N")
    p.add_argument("--settle", type=float, default=5, metavar="S",
                   help="time to finish loading before the idle check")
    p.add_argument("--idle", type=float, default=8, metavar="S")
    p.add_argument("--cpu", type=float, default=4, metavar="PERCENT")
    p.add_argument("--wakeups", type=float, default=40, metavar="PER_SECOND")
    p.add_argument("--quit", type=float, default=3000, metavar="MS")
    p.add_argument("--hides", action="store_true")
    p.add_argument("command", nargs="+")
    return p.parse_args()


def check(o, env, log):
    screen = Screen(env["DISPLAY"])
    failed = []

    def say(name, text, ok):
        print(f"check-uq-speed: {'ok  ' if ok else 'FAIL'} {name}: {text}", flush=True)
        if not ok:
            failed.append(name)

    opened, app = [], None
    try:
        for run in range(o.runs):
            if app:
                app.end()
                until(lambda: not screen.windows(), 3000)
            app = App(o.command, env, log)
            ms = until(lambda: screen.windows() or app.gone(), max(o.open * 3, 20000))
            if ms is None or app.gone():
                code = f"left with {app.p.returncode}" if app.gone() else "showed no window"
                say("open", f"the app {code}", False)
                return failed
            opened.append(ms)
        say("open", f"window up after {min(opened):.0f} ms (at most {o.open:.0f}; "
            f"all: {', '.join(f'{m:.0f}' for m in opened)})", min(opened) <= o.open)

        time.sleep(o.settle)
        cpu, wakes = used(app.p.pid)
        time.sleep(o.idle)
        cpu2, wakes2 = used(app.p.pid)
        if app.gone():
            say("idle", f"the app left with {app.p.returncode}", False)
            return failed
        percent, rate = max(0, cpu2 - cpu) / o.idle * 100, max(0, wakes2 - wakes) / o.idle
        say("idle", f"{percent:.1f}% of a core (at most {o.cpu:g})", percent <= o.cpu)
        say("idle", f"{rate:.0f} wake-ups a second (at most {o.wakeups:g})", rate <= o.wakeups)

        for w in screen.windows():
            screen.ask_to_close(w)
        if o.hides:
            ms = until(lambda: not screen.windows() or app.gone(), o.quit)
            say("quit", "the window didn't close" if ms is None else
                f"window gone after {ms:.0f} ms", ms is not None)
            if not app.gone():
                app.p.terminate()
        ms = until(app.gone, o.quit)
        say("quit", f"still running {o.quit:.0f} ms later" if ms is None else
            f"gone after {ms:.0f} ms", ms is not None)
    finally:
        if app:
            app.end()
    return failed


def main():
    if "UQ_SPEED_HOME" not in os.environ:  # start again on a session bus of its own
        home = os.path.realpath(tempfile.mkdtemp(prefix="uq-speed-"))
        try:
            run = os.path.join(home, "run")
            os.mkdir(run, 0o700)
            env = dict(os.environ, UQ_SPEED_HOME=home, HOME=home, XDG_RUNTIME_DIR=run)
            for name in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME",
                         "WAYLAND_DISPLAY"):
                env.pop(name, None)
            code = subprocess.call(
                ["dbus-run-session", "--", sys.executable, os.path.abspath(__file__),
                 *sys.argv[1:]], env=env)
        finally:
            clean_up(home)
        sys.exit(code)
    o = options()
    env = dict(os.environ)
    env.setdefault("QT_QPA_PLATFORM", "xcb")
    env.setdefault("GDK_BACKEND", "x11")
    env.setdefault("LIBGL_ALWAYS_SOFTWARE", "1")
    path = os.path.join(env["HOME"], "log")
    ready, tell = os.pipe()
    server = subprocess.Popen(  # it picks a free display and says which
        ["Xvfb", "-displayfd", str(tell), "-screen", "0", "1280x900x24", "-nolisten", "tcp"],
        pass_fds=[tell], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    os.close(tell)
    try:
        env["DISPLAY"] = ":" + os.read(ready, 16).decode().strip()
        with open(path, "wb") as log:
            failed = check(o, env, log)
    finally:
        server.terminate()
        server.wait()
    if failed:
        with open(path, errors="replace") as f:
            print("check-uq-speed: the app's own messages:\n" + f.read()[-3000:])
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
