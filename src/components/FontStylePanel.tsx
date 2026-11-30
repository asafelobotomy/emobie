import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { FontPad } from "../hooks/useFontPad";
import {
  FONT_PAD_FLASH_KEY,
  applyPadEdit,
  filterFontStyles,
  padSample,
} from "../lib/fontPad";
import { FONT_STYLES } from "../lib/fontStyles";
import { CheckIcon, CopyIcon } from "./Icons";

type FontStylePanelProps = {
  pad: FontPad;
  /** The toolbar's search text: narrows the list of styles. */
  query: string;
  flashKey: string | null;
  onCopy: (text: string, flashKey: string) => void;
};

export function FontStylePanel({ pad, query, flashKey, onCopy }: FontStylePanelProps) {
  const { text, setText, styleId, setStyleId } = pad;
  const style = FONT_STYLES.find((item) => item.id === styleId) ?? FONT_STYLES[0];
  const styled = style.transform(text);
  const inline = Boolean(style.revert);
  const fieldRef = useRef<HTMLTextAreaElement>(null);
  const caretRef = useRef<number | null>(null);
  const [edits, setEdits] = useState(0);
  // While an input method is composing, the field keeps what it wrote.
  const [composing, setComposing] = useState<string | null>(null);
  const copied = flashKey === FONT_PAD_FLASH_KEY;
  const styles = filterFontStyles(query);
  const sample = padSample(text);

  useEffect(() => {
    fieldRef.current?.focus();
  }, []);

  useLayoutEffect(() => {
    const caret = caretRef.current;
    if (caret === null) return;
    caretRef.current = null;
    fieldRef.current?.setSelectionRange(caret, caret);
  }, [edits]);

  const commit = (field: HTMLTextAreaElement) => {
    const edit = applyPadEdit(style, text, field.value, field.selectionStart);
    caretRef.current = edit.caret;
    setText(edit.text);
    setEdits((n) => n + 1);
  };

  const copy = () => {
    if (!text.trim()) return;
    onCopy(styled, FONT_PAD_FLASH_KEY);
  };

  return (
    <section className="main-pane font-pad" aria-label="Font style">
      <div className="font-pad-field">
        <textarea
          ref={fieldRef}
          className="font-pad-input"
          rows={3}
          value={composing ?? (inline ? styled : text)}
          placeholder={style.transform("Type here")}
          aria-label={`Text in ${style.label}`}
          spellCheck={false}
          onChange={(event) => {
            if (composing !== null) setComposing(event.target.value);
            else commit(event.target);
          }}
          onCompositionStart={(event) => setComposing(event.currentTarget.value)}
          onCompositionEnd={(event) => {
            setComposing(null);
            commit(event.currentTarget);
          }}
          onKeyDown={(event) => {
            if (event.key !== "Enter" || event.shiftKey) return;
            if (event.nativeEvent.isComposing) return;
            event.preventDefault();
            copy();
          }}
        />
        <button
          type="button"
          className={copied ? "font-pad-copy copied" : "font-pad-copy"}
          onClick={copy}
          disabled={!text.trim()}
          title="Copy (Enter)"
          aria-label={copied ? "Copied" : "Copy styled text"}
        >
          {copied ? <CheckIcon /> : <CopyIcon />}
        </button>
      </div>
      {!inline && text.trim() ? (
        <p className="font-pad-preview" aria-live="polite">
          {styled}
        </p>
      ) : null}
      <p className="font-pad-hint">
        {inline
          ? "Enter copies · Shift+Enter for a new line"
          : `${style.label} rearranges the text, so it shows below · Enter copies`}
      </p>
      {styles.length === 0 ? (
        <p className="empty-state">No font styles match your search.</p>
      ) : (
        <div className="font-style-grid" role="group" aria-label="Font style">
          {styles.map((item) => (
            <button
              key={item.id}
              type="button"
              className="font-style-btn"
              aria-pressed={item.id === style.id}
              onClick={() => {
                setStyleId(item.id);
                fieldRef.current?.focus();
              }}
            >
              <span className="font-style-sample">{item.transform(sample)}</span>
              <span className="font-style-label">{item.label}</span>
            </button>
          ))}
        </div>
      )}
    </section>
  );
}
