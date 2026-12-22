import { createContext, useContext } from "react";
import { defaultWords, isChanged } from "../lib/changedPreferences";
import type { SettingName } from "../lib/changedPreferences";
import type { Preferences } from "../types/preferences";

type Changes = {
  prefs: Preferences;
  /** Set a preference to its default, the way changing it by hand does. */
  putBack: (name: SettingName) => void;
};

/** Preferences' values, for the marks in its rows. */
export const ChangesContext = createContext<Changes | null>(null);

/**
 * Marks a row whose preference isn't at its default, as uQ Settings does: put it in the row, and
 * the row is tinted (settings.css) and gets a button that puts the default back. Draws nothing at
 * the default, and nothing while uQ's "Highlight changed settings" is off.
 */
export function ChangedMark({ name }: { name: SettingName }) {
  const changes = useContext(ChangesContext);
  if (!changes || !isChanged(changes.prefs, name)) return null;
  const tip = `Changed from the default (${defaultWords(name)}). Click to put it back.`;
  return (
    <button
      type="button"
      className="changed-mark"
      title={tip}
      aria-label={tip}
      onClick={() => changes.putBack(name)}
    >
      <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
        <path
          d="M7 9a7 7 0 1 1-1.5 6M6 4v5.5h5.5"
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
    </button>
  );
}
