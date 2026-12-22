import {
  DEFAULT_PREFERENCES,
  EMOTICON_STYLE_OPTIONS,
  SKIN_TONES,
  SORT_OPTIONS,
} from "../types/preferences.ts";
import type { Preferences } from "../types/preferences";

/** The preferences a person sets in Preferences (not counts, lists or what emobie remembers). */
export type SettingName =
  | "theme"
  | "emojiSize"
  | "recentMax"
  | "skinTone"
  | "hotkey"
  | "showTitleBar"
  | "launchOnStartup"
  | "startMinimizedToTray"
  | "allowMultipleInstances"
  | "sortBy"
  | "favoriteEmojiMacros"
  | "emoticonStyle"
  | "autoPasteOnCopy"
  | "expandAsYouType"
  | "expandTriggerMode"
  | "expandKeepTriggerSpace"
  | "expandExcludedApps"
  | "expandRestoreClipboard"
  | "pasteChordOverride"
  | "checkUpdatesOnStartup";

/** Whether a preference isn't at its default. */
export function isChanged(prefs: Preferences, name: SettingName): boolean {
  return JSON.stringify(prefs[name]) !== JSON.stringify(DEFAULT_PREFERENCES[name]);
}

/** A preference's default as Preferences names it, for the mark's tip. */
export function defaultWords(name: SettingName): string {
  const value = DEFAULT_PREFERENCES[name];
  if (typeof value === "boolean") return value ? "On" : "Off";
  switch (name) {
    case "theme":
      return "System";
    case "emojiSize":
      return "Medium";
    case "sortBy":
      return SORT_OPTIONS.find((o) => o.value === value)?.label ?? "";
    case "emoticonStyle":
      return EMOTICON_STYLE_OPTIONS.find((o) => o.value === value)?.label ?? "";
    case "skinTone":
      return SKIN_TONES.find((t) => t.tone === value)?.label ?? "";
    case "expandTriggerMode":
      return "After Space";
    case "expandExcludedApps":
      return "emobie's own list";
    case "pasteChordOverride":
      return "Auto-detect";
    default:
      return String(value);
  }
}
