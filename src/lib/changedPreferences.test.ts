import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { DEFAULT_PREFERENCES } from "../types/preferences.ts";
import { defaultWords, isChanged } from "./changedPreferences.ts";

describe("changed preferences", () => {
  it("nothing is changed to begin with", () => {
    assert.equal(isChanged(DEFAULT_PREFERENCES, "theme"), false);
    assert.equal(
      isChanged(
        { ...DEFAULT_PREFERENCES, expandExcludedApps: [...DEFAULT_PREFERENCES.expandExcludedApps] },
        "expandExcludedApps",
      ),
      false,
    );
  });

  it("a value or a list that differs is", () => {
    const prefs = { ...DEFAULT_PREFERENCES, recentMax: 40, expandExcludedApps: [] };
    assert.equal(isChanged(prefs, "recentMax"), true);
    assert.equal(isChanged(prefs, "expandExcludedApps"), true);
    assert.equal(isChanged(prefs, "theme"), false);
  });

  it("defaults are named the way Preferences names them", () => {
    assert.equal(defaultWords("showTitleBar"), "Off");
    assert.equal(defaultWords("checkUpdatesOnStartup"), "On");
    assert.equal(defaultWords("sortBy"), "Default order");
    assert.equal(defaultWords("emoticonStyle"), ":) style");
    assert.equal(defaultWords("recentMax"), "32");
  });
});
