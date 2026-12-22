const FOCUSABLE_SELECTOR =
  'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/** What Tab can reach inside `panel`, in order. */
export function getFocusable(panel: HTMLElement): HTMLElement[] {
  return Array.from(
    panel.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR),
  ).filter((el) => !el.hasAttribute("disabled") && el.offsetParent !== null);
}

/**
 * Where Tab has to be sent so that it stays among `items`: the other end when it would leave, the
 * first or last when focus is outside, and null when the browser's own next step is right.
 */
export function nextInTrap<T>(
  items: readonly T[],
  active: T | null,
  back: boolean,
): T | null {
  if (items.length === 0) return null;
  const first = items[0];
  const last = items[items.length - 1];
  const outside = active === null || !items.includes(active);
  if (back) return outside || active === first ? last : null;
  return outside || active === last ? first : null;
}
