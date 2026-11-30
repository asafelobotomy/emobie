/**
 * Unicode "font" styles for macro expansions and the Font style section.
 *
 * Like online font generators, these are not real fonts: each style swaps
 * plain letters/digits for look-alike Unicode characters, so the result
 * survives copy/paste and typing into any app. Characters a style has no
 * glyph for (punctuation, emoji, accents) pass through unchanged.
 *
 * The tables are written from the Unicode Standard's code charts (Mathematical
 * Alphanumeric Symbols, Letterlike Symbols, Enclosed Alphanumerics and
 * Supplement, Halfwidth and Fullwidth Forms, Phonetic Extensions, Superscripts
 * and Subscripts, Combining Diacritical Marks). No third-party data set is used.
 */

export type FontStyleId =
  | "bold"
  | "italic"
  | "boldItalic"
  | "script"
  | "boldScript"
  | "fraktur"
  | "boldFraktur"
  | "doubleStruck"
  | "sans"
  | "sansBold"
  | "sansItalic"
  | "sansBoldItalic"
  | "monospace"
  | "circled"
  | "negativeCircled"
  | "parenthesized"
  | "squared"
  | "negativeSquared"
  | "fullwidth"
  | "wide"
  | "smallCaps"
  | "superscript"
  | "subscript"
  | "upsideDown"
  | "strikethrough"
  | "slashThrough"
  | "underline"
  | "doubleUnderline"
  | "wavyUnderline"
  | "overline";

export type FontStyle = {
  id: FontStyleId;
  label: string;
  transform: (text: string) => string;
  /**
   * Back to plain text, so a field can show styled text while it is typed in.
   * Absent for styles that move or add characters (upside down, wide).
   */
  revert?: (text: string) => string;
};

type Codec = Pick<FontStyle, "transform" | "revert">;

const UPPER = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const LOWER = "abcdefghijklmnopqrstuvwxyz";
const DIGITS = "0123456789";
const BOLD_DIGITS = 0x1d7ce;
const SANS_DIGITS = 0x1d7e2;
const SANS_BOLD_DIGITS = 0x1d7ec;

type SegmenterLike = { segment(text: string): Iterable<{ segment: string }> };
const SegmenterCtor = (
  Intl as unknown as {
    Segmenter?: new (locale?: string, options?: { granularity: "grapheme" }) => SegmenterLike;
  }
).Segmenter;
const segmenter = SegmenterCtor ? new SegmenterCtor(undefined, { granularity: "grapheme" }) : null;

/** What a reader sees as one character: an emoji sequence or a letter with its accents stays whole. */
export function graphemes(text: string): string[] {
  if (!segmenter) return [...text];
  return Array.from(segmenter.segment(text), (part) => part.segment);
}

type Ranges = {
  upper?: number;
  lower?: number;
  digit?: number;
  /** Letters whose code point is not upper/lower + offset (reserved holes). */
  exceptions?: Record<string, string>;
};

/** One-to-one swaps. Where two plain letters share a glyph, revert gives the first one listed. */
function tableCodec(pairs: [string, string][]): Codec {
  const forward = new Map(pairs);
  const back = new Map<string, string>();
  for (const [plain, styled] of forward) {
    if (styled !== plain && !back.has(styled)) back.set(styled, plain);
  }
  const swap = (table: Map<string, string>) => (text: string) =>
    [...text].map((ch) => table.get(ch) ?? ch).join("");
  return { transform: swap(forward), revert: swap(back) };
}

function ranges({ upper, lower, digit, exceptions = {} }: Ranges): Codec {
  const pairs: [string, string][] = [];
  const fill = (source: string, base: number | undefined) => {
    if (base === undefined) return;
    [...source].forEach((ch, i) =>
      pairs.push([ch, exceptions[ch] ?? String.fromCodePoint(base + i)]),
    );
  };
  fill(UPPER, upper);
  fill(LOWER, lower);
  fill(DIGITS, digit);
  for (const pair of Object.entries(exceptions)) pairs.push(pair);
  return tableCodec(pairs);
}

function table(from: string, to: string): Codec {
  const target = [...to];
  return tableCodec([...from].map((ch, i) => [ch, target[i]]));
}

const PICTOGRAPH = /\p{Extended_Pictographic}/u;

/** Put a combining mark on every character except spaces and emoji (it breaks or misses those). */
function combining(mark: string): Codec {
  return {
    transform: (text) =>
      graphemes(text)
        .map((g) => (/^\s+$/.test(g) || PICTOGRAPH.test(g) ? g : g + mark))
        .join(""),
    revert: (text) => text.split(mark).join(""),
  };
}

const flipped = table(
  "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,!?'()[]<>&_",
  "ɐqɔpǝɟƃɥᴉɾʞlɯuodbɹsʇnʌʍxʎz∀ꓭƆᗡƎℲ⅁HIſꓘ⅂WNOԀꝹꓤS⊥∩ΛMX⅄Z0ƖᄅƐㄣϛ9ㄥ86˙'¡¿,)(][><⅋‾",
);

const perLine = (fn: (line: string) => string) => (text: string) =>
  text.split("\n").map(fn).join("\n");

const upsideDown: Codec = {
  transform: perLine((line) => graphemes(flipped.transform(line)).reverse().join("")),
};

const wide: Codec = {
  transform: perLine((line) => graphemes(line).join(" ")),
};

export const FONT_STYLES: FontStyle[] = [
  { id: "bold", label: "Bold", ...ranges({ upper: 0x1d400, lower: 0x1d41a, digit: BOLD_DIGITS }) },
  { id: "italic", label: "Italic", ...ranges({ upper: 0x1d434, lower: 0x1d44e, exceptions: { h: "ℎ" } }) },
  { id: "boldItalic", label: "Bold italic", ...ranges({ upper: 0x1d468, lower: 0x1d482, digit: BOLD_DIGITS }) },
  {
    id: "script",
    label: "Script",
    ...ranges({
      upper: 0x1d49c,
      lower: 0x1d4b6,
      exceptions: { B: "ℬ", E: "ℰ", F: "ℱ", H: "ℋ", I: "ℐ", L: "ℒ", M: "ℳ", R: "ℛ", e: "ℯ", g: "ℊ", o: "ℴ" },
    }),
  },
  { id: "boldScript", label: "Bold script", ...ranges({ upper: 0x1d4d0, lower: 0x1d4ea, digit: BOLD_DIGITS }) },
  {
    id: "fraktur",
    label: "Fraktur",
    ...ranges({
      upper: 0x1d504,
      lower: 0x1d51e,
      exceptions: { C: "ℭ", H: "ℌ", I: "ℑ", R: "ℜ", Z: "ℨ" },
    }),
  },
  { id: "boldFraktur", label: "Bold fraktur", ...ranges({ upper: 0x1d56c, lower: 0x1d586, digit: BOLD_DIGITS }) },
  {
    id: "doubleStruck",
    label: "Double-struck",
    ...ranges({
      upper: 0x1d538,
      lower: 0x1d552,
      digit: 0x1d7d8,
      exceptions: { C: "ℂ", H: "ℍ", N: "ℕ", P: "ℙ", Q: "ℚ", R: "ℝ", Z: "ℤ" },
    }),
  },
  { id: "sans", label: "Sans", ...ranges({ upper: 0x1d5a0, lower: 0x1d5ba, digit: SANS_DIGITS }) },
  { id: "sansBold", label: "Sans bold", ...ranges({ upper: 0x1d5d4, lower: 0x1d5ee, digit: SANS_BOLD_DIGITS }) },
  { id: "sansItalic", label: "Sans italic", ...ranges({ upper: 0x1d608, lower: 0x1d622, digit: SANS_DIGITS }) },
  {
    id: "sansBoldItalic",
    label: "Sans bold italic",
    ...ranges({ upper: 0x1d63c, lower: 0x1d656, digit: SANS_BOLD_DIGITS }),
  },
  { id: "monospace", label: "Monospace", ...ranges({ upper: 0x1d670, lower: 0x1d68a, digit: 0x1d7f6 }) },
  {
    id: "circled",
    label: "Circled",
    ...ranges({ upper: 0x24b6, lower: 0x24d0, digit: 0x2460 - 1, exceptions: { "0": "⓪" } }),
  },
  {
    id: "negativeCircled",
    label: "Black circled",
    ...ranges({ upper: 0x1f150, lower: 0x1f150, digit: 0x2776 - 1, exceptions: { "0": "⓿" } }),
  },
  {
    id: "parenthesized",
    label: "Parenthesized",
    ...ranges({ upper: 0x1f110, lower: 0x249c, digit: 0x2474 - 1, exceptions: { "0": "0" } }),
  },
  { id: "squared", label: "Squared", ...ranges({ upper: 0x1f130, lower: 0x1f130 }) },
  { id: "negativeSquared", label: "Black squared", ...ranges({ upper: 0x1f170, lower: 0x1f170 }) },
  { id: "fullwidth", label: "Fullwidth", ...ranges({ upper: 0xff21, lower: 0xff41, digit: 0xff10 }) },
  { id: "wide", label: "Wide spacing", ...wide },
  { id: "smallCaps", label: "Small caps", ...table(LOWER, "ᴀʙᴄᴅᴇꜰɢʜɪᴊᴋʟᴍɴᴏᴘǫʀsᴛᴜᴠᴡxʏᴢ") },
  {
    id: "superscript",
    label: "Superscript",
    ...table(
      `${LOWER}ABDEGHIJKLMNOPRTUVW${DIGITS}+-=()`,
      "ᵃᵇᶜᵈᵉᶠᵍʰⁱʲᵏˡᵐⁿᵒᵖqʳˢᵗᵘᵛʷˣʸᶻᴬᴮᴰᴱᴳᴴᴵᴶᴷᴸᴹᴺᴼᴾᴿᵀᵁⱽᵂ⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾",
    ),
  },
  {
    id: "subscript",
    label: "Subscript",
    ...table(`aehijklmnoprstuvx${DIGITS}+-=()`, "ₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓ₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎"),
  },
  { id: "upsideDown", label: "Upside down", ...upsideDown },
  { id: "strikethrough", label: "Strikethrough", ...combining("\u0336") },
  { id: "slashThrough", label: "Slashed", ...combining("\u0338") },
  { id: "underline", label: "Underline", ...combining("\u0332") },
  { id: "doubleUnderline", label: "Double underline", ...combining("\u0333") },
  { id: "wavyUnderline", label: "Wavy underline", ...combining("\u0330") },
  { id: "overline", label: "Overline", ...combining("\u0305") },
];

const BY_ID = new Map(FONT_STYLES.map((style) => [style.id, style]));

export function isFontStyleId(value: unknown): value is FontStyleId {
  return typeof value === "string" && BY_ID.has(value as FontStyleId);
}

/** Apply a font style to text; unknown/absent ids return the text unchanged. */
export function applyFontStyle(
  text: string,
  fontStyle: FontStyleId | null | undefined,
): string {
  if (!fontStyle) return text;
  return BY_ID.get(fontStyle)?.transform(text) ?? text;
}
