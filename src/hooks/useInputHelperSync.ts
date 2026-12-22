import { useEffect, useMemo, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { errorMessage } from "../lib/errorMessage";
import {
  expansionMatches,
  fitForHelper,
  type MacroEntry,
} from "../lib/macroHelpers";
import type { InputHelperStatus } from "../lib/inputHelper";
import type { Preferences } from "../types/preferences";
import { problem } from "../lib/problem";

export type HelperSyncPrefs = Pick<
  Preferences,
  | "expandAsYouType"
  | "expandTriggerMode"
  | "expandKeepTriggerSpace"
  | "expandRestoreClipboard"
  | "expandExcludedApps"
  | "pasteChordOverride"
>;

type Options = {
  ready: boolean;
  prefs: HelperSyncPrefs;
  /** Custom macros plus optional favorited-emoji macros. */
  expansionMacros: MacroEntry[];
  /** Bump after Grant restarts the daemon to re-apply state (in-memory state is lost). */
  reconcileNonce?: number;
  onStatus: (status: InputHelperStatus) => void;
  /** Called when sync/enable fails so settings can show a hard error. */
  onSyncError?: (message: string) => void;
};

/** Serialize helper IPC so cancelled effect runs cannot reorder enable/sync. */
let helperSyncChain: Promise<void> = Promise.resolve();

function enqueueHelperSync(work: () => Promise<void>): Promise<void> {
  const run = helperSyncChain.then(work, work);
  // Keep the chain alive even when work rejects.
  helperSyncChain = run.catch(() => {});
  return run;
}

/**
 * Starts emobie-inputd, applies options and — when Expand as you type is on —
 * syncs matches then enables listening. Enabling always goes
 * disable → sync → enable so a daemon already enabled at login can never
 * expand stale rules.
 */
export function useInputHelperSync({
  ready,
  prefs,
  expansionMacros,
  reconcileNonce = 0,
  onStatus,
  onSyncError,
}: Options) {
  const onStatusRef = useRef(onStatus);
  const onSyncErrorRef = useRef(onSyncError);
  onStatusRef.current = onStatus;
  onSyncErrorRef.current = onSyncError;

  const {
    expandAsYouType,
    expandTriggerMode,
    expandKeepTriggerSpace,
    expandRestoreClipboard,
    expandExcludedApps,
    pasteChordOverride,
  } = prefs;

  // Same as customExpansionMatches, keeping the count of macros the helper can't take.
  const { matches, skipped } = useMemo(
    () =>
      fitForHelper(
        expansionMatches(
          expansionMacros.filter(
            (macro) => macro.source === "custom" || macro.source === "favorite",
          ),
          expandTriggerMode,
          expandKeepTriggerSpace,
        ),
      ),
    [expansionMacros, expandTriggerMode, expandKeepTriggerSpace],
  );
  const matchesKey = JSON.stringify(matches);
  const excludedKey = JSON.stringify(expandExcludedApps);

  useEffect(() => {
    if (!ready) return;
    let cancelled = false;
    const isCurrent = () => !cancelled;

    const pushStatus = (status: InputHelperStatus) => {
      if (isCurrent()) onStatusRef.current(status);
    };
    const fail = (error: unknown, fallback: string) => {
      if (isCurrent()) onSyncErrorRef.current?.(errorMessage(error, fallback));
    };
    const call = async (cmd: string, args?: Record<string, unknown>) => {
      const status = await invoke<InputHelperStatus>(cmd, args);
      pushStatus(status);
      return status;
    };

    void enqueueHelperSync(async () => {
      if (!isCurrent()) return;
      let started: InputHelperStatus;
      try {
        started = await call("input_helper_ensure_started");
      } catch (error) {
        fail(error, "Could not start emobie-inputd.");
        return;
      }
      if (!isCurrent()) return;

      try {
        await call("input_helper_set_options", {
          restoreClipboard: expandRestoreClipboard,
          pasteChord: pasteChordOverride,
          excludeApps: JSON.parse(excludedKey) as string[],
        });
      } catch (error) {
        // Options are best-effort; older helpers may lack set_options.
        if (isCurrent()) problem("[EMOBIE-012] could not pass the settings to the input helper", error);
      }
      if (!isCurrent()) return;

      try {
        await call("input_helper_set_enabled", { enabled: false });
      } catch (error) {
        fail(error, "Could not pause text expansion on the helper.");
        return;
      }
      if (!expandAsYouType || !isCurrent()) return;
      // The opt-in read rule is the consent record: a preference saved by an
      // older release must not start keyboard reading on its own.
      if (!started.keyboardReadConfigured) {
        fail(null, "Expand as you type needs keyboard access — turn it off and on in Settings to grant it.");
        return;
      }

      try {
        await call("input_helper_sync_matches", {
          matches: JSON.parse(matchesKey),
        });
      } catch (error) {
        fail(error, "Could not send your macros to the helper — Expand stays off.");
        return;
      }
      if (!isCurrent()) return;

      try {
        await call("input_helper_set_enabled", { enabled: true });
      } catch (error) {
        fail(error, "Could not turn on text expansion.");
        return;
      }
      if (skipped > 0) {
        fail(
          null,
          `${skipped} macro${skipped === 1 ? " is" : "s are"} too long for Expand and won't expand; the others do. Shorten ${skipped === 1 ? "it" : "them"} in Macros.`,
        );
      }
    });

    return () => {
      cancelled = true;
    };
  }, [
    ready,
    expandAsYouType,
    expandRestoreClipboard,
    pasteChordOverride,
    excludedKey,
    matchesKey,
    skipped,
    reconcileNonce,
  ]);
}
