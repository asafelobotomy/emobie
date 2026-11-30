import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { applyPadEdit, filterFontStyles, padSample } from "./fontPad.ts";
import { FONT_STYLES, applyFontStyle, type FontStyleId } from "./fontStyles.ts";

const style = (id: FontStyleId) => FONT_STYLES.find((item) => item.id === id)!;

/** Type `typed` at `at` (an index into the styled field) and return the edit. */
function type(id: FontStyleId, text: string, typed: string, at?: number) {
  const shown = style(id).transform(text);
  const pos = at ?? shown.length;
  const value = shown.slice(0, pos) + typed + shown.slice(pos);
  return applyPadEdit(style(id), text, value, pos + typed.length);
}

describe("font styles", () => {
  it("every style id is unique and changes plain letters", () => {
    assert.equal(new Set(FONT_STYLES.map((s) => s.id)).size, FONT_STYLES.length);
    for (const s of FONT_STYLES) {
      assert.notEqual(s.transform("Hello there"), "Hello there", s.id);
    }
  });

  it("styles that can be typed in turn back into the text they came from", () => {
    const sample = "the quick brown fox 0123456789";
    for (const s of FONT_STYLES) {
      if (!s.revert) continue;
      const back = s.revert(s.transform(sample));
      assert.equal(back.toLowerCase(), sample, s.id);
      assert.equal(s.transform(back), s.transform(sample), s.id);
    }
  });

  it("covers the newer styles and digits", () => {
    assert.equal(applyFontStyle("Ab1", "parenthesized"), "🄐⒝⑴");
    assert.equal(applyFontStyle("x2", "subscript"), "ₓ₂");
    assert.equal(applyFontStyle("Hi", "superscript"), "ᴴⁱ");
    assert.equal(applyFontStyle("ab c", "wide"), "a b   c");
    assert.equal(applyFontStyle("a1", "boldItalic"), "𝒂𝟏");
    assert.equal(applyFontStyle("a1", "negativeCircled"), "🅐❶");
    assert.equal(applyFontStyle("ab", "overline"), "a̅b̅");
  });

  it("keeps emoji and accented letters whole", () => {
    const family = "👨‍👩‍👧";
    assert.equal(applyFontStyle(`a${family}`, "strikethrough"), `a̶${family}`);
    assert.equal(applyFontStyle(`ab${family}`, "upsideDown"), `${family}qɐ`);
    assert.equal(applyFontStyle("é", "underline"), "é̲");
  });
});

describe("font pad editing", () => {
  it("styles what is typed at the end and keeps the caret after it", () => {
    const edit = type("bold", "Hi", "!x");
    assert.equal(edit.text, "Hi!x");
    assert.equal(edit.caret, "𝐇𝐢!𝐱".length);
  });

  it("styles text typed in the middle", () => {
    const edit = type("bold", "ac", "b", "𝐚".length);
    assert.equal(edit.text, "abc");
    assert.equal(edit.caret, "𝐚𝐛".length);
  });

  it("restyles pasted text that was already styled", () => {
    assert.equal(type("bold", "", "𝐚b").text, "ab");
  });

  it("backspace on a struck-through letter removes the letter", () => {
    const strike = style("strikethrough");
    const shown = strike.transform("ab");
    const edit = applyPadEdit(strike, "ab", shown.slice(0, -1), shown.length - 1);
    assert.equal(edit.text, "a");
    assert.equal(edit.caret, strike.transform("a").length);
  });

  it("leaves the text alone for styles shown as a preview", () => {
    assert.deepEqual(applyPadEdit(style("upsideDown"), "a", "ab", 2), {
      text: "ab",
      caret: 2,
    });
  });

  it("filters styles by name and samples the typed text", () => {
    assert.deepEqual(
      filterFontStyles("frak").map((s) => s.id),
      ["fraktur", "boldFraktur"],
    );
    assert.equal(filterFontStyles("  ").length, FONT_STYLES.length);
    assert.equal(padSample(""), "Abc 123");
    assert.equal(padSample("  hello world, this is long\nsecond"), "hello world,");
  });
});
