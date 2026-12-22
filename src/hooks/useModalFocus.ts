import { useEffect, type RefObject } from "react";
import { getFocusable, nextInTrap } from "../lib/modalFocus";

/**
 * Keeps the keyboard inside an open dialog: focus moves in when it opens, Tab goes round inside
 * it, and focus returns to where it was when it closes. `first` picks what gets focus instead of
 * the first control.
 */
export function useModalFocus(
  panelRef: RefObject<HTMLElement | null>,
  open = true,
  firstRef?: RefObject<HTMLElement | null>,
) {
  useEffect(() => {
    if (!open) return;
    const before = document.activeElement as HTMLElement | null;
    const panel = panelRef.current;
    (firstRef?.current ?? (panel ? getFocusable(panel)[0] : null))?.focus();

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Tab" || !panelRef.current) return;
      const next = nextInTrap(
        getFocusable(panelRef.current),
        document.activeElement as HTMLElement | null,
        event.shiftKey,
      );
      if (!next) return;
      event.preventDefault();
      next.focus();
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      before?.focus?.();
    };
  }, [panelRef, open, firstRef]);
}
