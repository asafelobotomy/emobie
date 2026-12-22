import { invoke } from "@tauri-apps/api/core";
import { load, type Store } from "@tauri-apps/plugin-store";
import {
  type Preferences,
} from "../types/preferences";
import { mergePreferencePartials, userDataFingerprint } from "./mergePreferences";
import { normalizePreferences } from "./normalizePreferences";
import { problem } from "./problem";

const STORE_PATH = "emobie-preferences.json";

type PreferenceSnapshot = {
  source: string;
  preferences: Partial<Preferences>;
};

let storePromise: Promise<Store> | null = null;

function getStore(): Promise<Store> {
  if (!storePromise) {
    storePromise = load(STORE_PATH, { autoSave: true }).catch((error) => {
      storePromise = null;
      throw error;
    });
  }
  return storePromise;
}

async function loadSnapshots(): Promise<{
  ok: boolean;
  snapshots: PreferenceSnapshot[];
}> {
  try {
    const snapshots = await invoke<PreferenceSnapshot[]>(
      "load_preference_snapshots",
    );
    return { ok: true, snapshots };
  } catch (error) {
    problem("[EMOBIE-003] could not read the settings backups", error);
    return { ok: false, snapshots: [] };
  }
}

/**
 * `fresh` re-reads the store file first: the plugin keeps its own copy in memory, so a change
 * made by something else (the `emobie` command line, the uQ Settings page) is not seen otherwise.
 */
export async function readPreferences(fresh = false): Promise<Preferences> {
  let primary: Partial<Preferences> | undefined;
  let primaryLoaded = false;
  try {
    const store = await getStore();
    if (fresh) await store.reload({ ignoreDefaults: true });
    primary = (await store.get<Partial<Preferences>>("preferences")) ?? {};
    primaryLoaded = true;
  } catch (error) {
    problem("[EMOBIE-003] could not read the settings", error);
  }

  const { ok: snapshotsOk, snapshots } = await loadSnapshots();
  const extras = snapshots.map((snap) => snap.preferences);
  const merged = normalizePreferences(
    mergePreferencePartials(primary, extras),
  );

  const primaryFp = userDataFingerprint(primary ?? {});
  const mergedFp = userDataFingerprint(merged);

  // Persist recovered macros/favorites/recents back into the active store.
  if (mergedFp !== primaryFp) {
    await writePreferences(merged);
  } else if (primaryLoaded && snapshotsOk && !fresh) {
    // Refresh durable mirror only when we successfully read every source.
    await writeDurableOnly(merged);
  }

  return merged;
}

async function writeDurableOnly(prefs: Preferences): Promise<void> {
  try {
    // writeRev 0 = mirror refresh: Rust keeps the existing rev (never resets to 0).
    await invoke("save_durable_preferences", { preferences: prefs, writeRev: 0 });
  } catch (error) {
    problem("[EMOBIE-003] could not refresh the settings backup", error);
  }
}

export async function writePreferences(
  prefs: Preferences,
  writeRev = 0,
): Promise<boolean> {
  let storeOk = false;
  try {
    const store = await getStore();
    await store.set("preferences", prefs);
    await store.save();
    storeOk = true;
  } catch (error) {
    problem("[EMOBIE-003] could not save the settings", error);
  }

  try {
    await invoke("save_durable_preferences", {
      preferences: prefs,
      writeRev,
    });
  } catch (error) {
    problem("[EMOBIE-003] could not save the settings backup", error);
    // Active store write still counts as success when durable mirror fails
    // (e.g. Flatpak without xdg-data/emobie write access).
    return storeOk;
  }

  return storeOk;
}
