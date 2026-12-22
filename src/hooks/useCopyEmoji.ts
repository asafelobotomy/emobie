import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  readText,
  writeText,
} from "@tauri-apps/plugin-clipboard-manager";
import { invoke } from "@tauri-apps/api/core";
import { problem } from "../lib/problem";

export type CopyTextOptions = {
  /**
   * When true, copy then ask the input helper to paste.
   * Hides the window only when `hideForPaste` is also true.
   */
  autoPaste?: boolean;
  /** Hide before paste so the previous app receives Ctrl+V. */
  hideForPaste?: boolean;
  /** Value used for UI flash matching; defaults to the copied text. */
  flashKey?: string;
  /** Put the previous clipboard back after pasting (Settings → Restore clipboard). */
  restoreClipboard?: boolean;
};

const CLIPBOARD_RESTORE_DELAY_MS = 900;

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => {
    window.setTimeout(resolve, ms);
  });
}

async function hideWindowForPaste() {
  try {
    await getCurrentWindow().hide();
  } catch {
    // ignore
  }
}

async function showWindowAfterPaste() {
  try {
    const window = getCurrentWindow();
    await window.show();
    await window.setFocus();
  } catch {
    // ignore
  }
}

async function tryAutoPaste(
  text: string,
  hideForPaste: boolean,
  restoreClipboard: boolean,
): Promise<string | null> {
  let previous: string | null = null;
  if (restoreClipboard) {
    try {
      previous = await readText();
    } catch {
      previous = null;
    }
  }

  try {
    await writeText(text);
  } catch (error) {
    problem("[EMOBIE-010] could not copy for pasting", error);
    return "Copy failed";
  }

  // Let clipboard IPC finish before hide — wry can abort if the webview is
  // torn down mid custom-protocol response.
  await delay(100);

  if (hideForPaste) {
    await hideWindowForPaste();
    await delay(60);
  }

  try {
    await invoke("input_helper_inject_paste");
  } catch (error) {
    problem("[EMOBIE-010] could not paste", error);
    if (hideForPaste) {
      await showWindowAfterPaste();
    }
    return "Copied — paste unavailable";
  }

  if (previous !== null && previous !== text) {
    // Match emobie-inputd's restore delay: the target app reads the clipboard
    // when it *handles* Ctrl+V, which can lag on slow/Electron apps.
    window.setTimeout(() => {
      void writeText(previous).catch(() => undefined);
    }, CLIPBOARD_RESTORE_DELAY_MS);
  }
  return null;
}

export function useCopyText(onCopied?: (text: string) => void) {
  const [lastCopied, setLastCopied] = useState<string | null>(null);
  const [flashKey, setFlashKey] = useState<string | null>(null);
  const [copyError, setCopyError] = useState<string | null>(null);
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
      }
    };
  }, []);

  const copyText = useCallback(
    async (text: string, options: CopyTextOptions = {}) => {
      const flashKeyValue = options.flashKey ?? text;
      const finishOk = (statusText: string | null) => {
        onCopied?.(text);
        setCopyError(statusText);
        setLastCopied(text);
        setFlashKey(flashKeyValue);
        if (timerRef.current !== null) {
          window.clearTimeout(timerRef.current);
        }
        timerRef.current = window.setTimeout(() => {
          setFlashKey(null);
          setLastCopied(null);
          if (statusText) setCopyError(null);
        }, 1200);
      };

      if (options.autoPaste) {
        const pasteError = await tryAutoPaste(
          text,
          options.hideForPaste !== false,
          options.restoreClipboard === true,
        );
        if (pasteError === "Copy failed") {
          setCopyError(pasteError);
          setLastCopied(null);
          setFlashKey(null);
          if (timerRef.current !== null) {
            window.clearTimeout(timerRef.current);
          }
          timerRef.current = window.setTimeout(() => {
            setCopyError(null);
          }, 1600);
          return;
        }
        finishOk(pasteError);
        return;
      }

      try {
        await writeText(text);
      } catch (error) {
        problem("[EMOBIE-010] could not copy", error);
        setCopyError("Copy failed");
        setLastCopied(null);
        setFlashKey(null);
        if (timerRef.current !== null) {
          window.clearTimeout(timerRef.current);
        }
        timerRef.current = window.setTimeout(() => {
          setCopyError(null);
        }, 1600);
        return;
      }

      finishOk(null);
    },
    [onCopied],
  );

  return { copyText, lastCopied, flashKey, copyError };
}

/** @deprecated Prefer useCopyText; kept for emoji call sites. */
export function useCopyEmoji(onCopied: (emoji: string) => void) {
  const { copyText, lastCopied, flashKey, copyError } = useCopyText(onCopied);
  const copyEmoji = useCallback(
    (emoji: string, options?: CopyTextOptions) => copyText(emoji, options),
    [copyText],
  );
  return { copyEmoji, lastCopied, flashKey, copyError };
}
