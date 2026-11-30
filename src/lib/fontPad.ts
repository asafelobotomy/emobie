import { FONT_STYLES, graphemes, type FontStyle } from "./fontStyles.ts";

/** Flash key the Font style section passes to the copy handler. */
export const FONT_PAD_FLASH_KEY = "font-pad";

export type PadEdit = {
  /** The plain text behind the field. */
  text: string;
  /** Where the caret belongs in the field's (styled) value. */
  caret: number;
};

/**
 * Work out the plain text after an edit to a field that shows styled text.
 *
 * `value` and `caret` are what the field holds after the keystroke; `text` is
 * the plain text it showed before. Text on each side of the caret is turned
 * back to plain, so anything typed or pasted is restyled as a whole.
 */
export function applyPadEdit(
  style: FontStyle,
  text: string,
  value: string,
  caret: number,
): PadEdit {
  const { revert } = style;
  if (!revert) return { text: value, caret };
  let before = revert(value.slice(0, caret));
  const after = revert(value.slice(caret));
  // Backspace on "a̶" removes only the mark: the letter has to go with it.
  const onlyMarkRemoved =
    before + after === text && value.length < style.transform(text).length;
  if (onlyMarkRemoved) before = graphemes(before).slice(0, -1).join("");
  return { text: before + after, caret: style.transform(before).length };
}

/** Styles whose name matches the search box; all of them when it is empty. */
export function filterFontStyles(query: string): FontStyle[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return FONT_STYLES;
  return FONT_STYLES.filter((style) =>
    style.label.toLowerCase().includes(needle),
  );
}

/** Short sample for a style button: the start of what was typed, else "Abc 123". */
export function padSample(text: string): string {
  const line = text.trim().split("\n")[0] ?? "";
  if (!line) return "Abc 123";
  return graphemes(line).slice(0, 12).join("");
}
