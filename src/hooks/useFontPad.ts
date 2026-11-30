import { useCallback, useState } from "react";
import { FONT_STYLES, isFontStyleId, type FontStyleId } from "../lib/fontStyles";

const STORAGE_KEY = "emobie.fontPad.style";

function storedStyle(): FontStyleId {
  try {
    const saved = window.localStorage.getItem(STORAGE_KEY);
    if (isFontStyleId(saved)) return saved;
  } catch {
    // No storage: start from the first style.
  }
  return FONT_STYLES[0].id;
}

export type FontPad = {
  text: string;
  setText: (text: string) => void;
  styleId: FontStyleId;
  setStyleId: (id: FontStyleId) => void;
};

/** What the Font style section holds: kept while the window is open, the style across runs. */
export function useFontPad(): FontPad {
  const [text, setText] = useState("");
  const [styleId, setStyle] = useState<FontStyleId>(storedStyle);
  const setStyleId = useCallback((id: FontStyleId) => {
    setStyle(id);
    try {
      window.localStorage.setItem(STORAGE_KEY, id);
    } catch {
      // The choice still holds for this run.
    }
  }, []);
  return { text, setText, styleId, setStyleId };
}
