import assert from "node:assert/strict";
import test from "node:test";
import { setIslandLanguage, type Language } from "../src/core/i18n.ts";
import { subagentRequestWords } from "../src/views/subagent-copy.ts";
import type { Subagent } from "../src/core/state.ts";

const locales: Language[] = ["en", "uk", "pl", "ru"];
const question = "Check the boundary";
const typed = { id: "child-1", type: "Explore", description: "Name" } as Subagent;
const untyped = { id: "child-2", description: "Name" } as Subagent;

const expected = {
  en: {
    typedQuestion: "Name (Explore subagent) asks · Check the boundary",
    untypedQuestion: "Name (subagent) asks · Check the boundary",
    typedPermission: "Name (Explore subagent) needs permission · Check the boundary",
    untypedPermission: "Name (subagent) needs permission · Check the boundary",
  },
  uk: {
    typedQuestion: "Name (субагент типу Explore) запитує · Check the boundary",
    untypedQuestion: "Name (субагент) запитує · Check the boundary",
    typedPermission: "Name (субагент типу Explore) потребує дозволу · Check the boundary",
    untypedPermission: "Name (субагент) потребує дозволу · Check the boundary",
  },
  pl: {
    typedQuestion: "Name (subagent typu Explore) pyta · Check the boundary",
    untypedQuestion: "Name (subagent) pyta · Check the boundary",
    typedPermission: "Name (subagent typu Explore) potrzebuje pozwolenia · Check the boundary",
    untypedPermission: "Name (subagent) potrzebuje pozwolenia · Check the boundary",
  },
  ru: {
    typedQuestion: "Name (субагент типа Explore) спрашивает · Check the boundary",
    untypedQuestion: "Name (субагент) спрашивает · Check the boundary",
    typedPermission: "Name (субагент типа Explore) требует разрешения · Check the boundary",
    untypedPermission: "Name (субагент) требует разрешения · Check the boundary",
  },
} as const;

test("typed and untyped subagent requests use reviewed copy in all four languages", () => {
  try {
    for (const language of locales) {
      setIslandLanguage(language);
      const actual = {
        typedQuestion: subagentRequestWords(typed, true, question),
        untypedQuestion: subagentRequestWords(untyped, true, question),
        typedPermission: subagentRequestWords(typed, false, question),
        untypedPermission: subagentRequestWords(untyped, false, question),
      };
      assert.deepEqual(actual, expected[language], `${language} typed and untyped requests`);
      for (const copy of Object.values(actual)) {
        assert.match(copy, /^Name \(/, `${language} preserves the subagent name`);
        assert.doesNotMatch(copy, /\(\s|\s\)/, `${language} has no malformed parentheses spacing`);
        assert.ok(copy.endsWith(question), `${language} preserves the request text`);
      }
      assert.match(actual.untypedQuestion, /^Name \((?:subagent|субагент)\) /);
      assert.match(actual.typedQuestion, /Explore/);
    }
  } finally {
    setIslandLanguage("en");
  }
});
