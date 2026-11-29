import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

test("native title permission is limited to the Settings and Agents windows", async () => {
  for (const window of ["settings", "agents"]) {
    const capability = JSON.parse(await readFile(new URL(`../src-tauri/capabilities/${window}-title.json`, import.meta.url), "utf8"));
    assert.deepEqual(capability.windows, [window]);
    assert.deepEqual(capability.permissions, ["core:window:allow-set-title"]);
  }
});
