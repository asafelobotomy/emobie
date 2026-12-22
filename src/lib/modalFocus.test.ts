import assert from "node:assert/strict";
import test from "node:test";
import { nextInTrap } from "./modalFocus.ts";

const items = ["a", "b", "c"];

test("Tab goes round inside a dialog", () => {
  assert.equal(nextInTrap(items, "c", false), "a");
  assert.equal(nextInTrap(items, "a", true), "c");
});

test("the browser moves between the controls in the middle", () => {
  assert.equal(nextInTrap(items, "a", false), null);
  assert.equal(nextInTrap(items, "b", true), null);
});

test("focus outside the dialog is brought in", () => {
  assert.equal(nextInTrap(items, "behind", false), "a");
  assert.equal(nextInTrap(items, null, true), "c");
});

test("an empty dialog is left alone", () => {
  assert.equal(nextInTrap([], "a", false), null);
});
