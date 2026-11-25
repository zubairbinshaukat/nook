import assert from "node:assert/strict";
import test from "node:test";
import { readTarget, targetTip, targetWords } from "../src/core/state.ts";

// Where a session runs, as Rust says it (src-tauri/src/target.rs): the kinds the page knows, and the words of the ↗ for each.

const session = (target: NonNullable<ReturnType<typeof readTarget>>) => ({ target, title: null, project: "nook" });

test("T3 Code is a place the page knows, and its ↗ says so", () => {
  const target = readTarget({ kind: "t3code", pid: 14, label: "T3 Code", tabbed: false });
  assert.deepEqual(target, { kind: "t3code", label: "T3 Code", tabbed: false });
  assert.equal(targetTip(session(target!)), "Focus T3 Code");
  assert.equal(targetWords(target!), "Open T3 Code");
});

test("every other place keeps its words, and a kind the page does not know is no place", () => {
  assert.equal(targetTip(session(readTarget({ kind: "vscode", label: "VS Code", tabbed: false })!)), "Focus VS Code");
  assert.equal(targetTip(session(readTarget({ kind: "terminal", label: "PowerShell", tabbed: false })!)), "Focus PowerShell window");
  assert.equal(targetTip(session(readTarget({ kind: "claude", label: "Claude", tabbed: false })!)), "Open Claude");
  assert.equal(targetTip(session(readTarget({ kind: "unknown", label: "", tabbed: false })!)), null);
  assert.equal(readTarget({ kind: "t3 code", label: "T3 Code" }), null);
  assert.equal(readTarget({ kind: "t3code" }), null);
});
