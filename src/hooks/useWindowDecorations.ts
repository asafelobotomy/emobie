import { useEffect } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { problem } from "../lib/problem";

/** Apply OS title-bar decorations from the showTitleBar preference. */
export function useWindowDecorations(showTitleBar: boolean, enabled: boolean) {
  useEffect(() => {
    if (!enabled) return;
    const window = getCurrentWindow();
    void window.setDecorations(showTitleBar).catch((error) => {
      problem("[EMOBIE-012] could not change the window frame", error);
    });
  }, [showTitleBar, enabled]);
}
