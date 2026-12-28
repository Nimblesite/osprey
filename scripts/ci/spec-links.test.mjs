// [CI-SPEC-LINKS] The link check fails on a link that goes nowhere, and only on one.
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { anchorOf, anchorsOf, brokenLinks } from "./spec-links.mjs";

test("a heading gets the anchor the website gives it", () => {
  for (const [heading, anchor] of [
    ["The `any` Type — [TYPE-ANY]", "the-any-type--type-any"],
    ["Turning `any` off — [TYPE-ANY-OFF]", "turning-any-off--type-any-off"],
    ["Result<T, E> — [ERR-RESULT]", "resultt-e--err-result"],
    ["🚨 INVARIANT: WHAT MAKES A PROOF REAL 🚨", "-invariant-what-makes-a-proof-real-"],
    ["Two_words and 0061", "two_words-and-0061"],
    ["Größe", "größe"],
    ["See [the plan](plan.md)", "see-the-plan"],
  ]) assert.equal(anchorOf(heading), anchor);
});

test("a page's anchors: repeats are numbered, code is no heading, an id counts", () => {
  const page = "# One\n## Two\n## Two\n```\n# Not one\n```\n~~~~\n~~~\n# Nor this\n~~~~\n<a id=\"by-hand\"></a>\n### Three ###\n";
  assert.deepEqual([...anchorsOf(page)], ["one", "two", "two-1", "three", "by-hand"]);
});

test("each dead link is named at its line, and nothing else is", () => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "spec-links-"));
  try {
    fs.mkdirSync(path.join(folder, "language"));
    fs.writeFileSync(path.join(folder, "types.md"), "## The `any` Type — [TYPE-ANY]\n");
    fs.writeFileSync(path.join(folder, "language", "clojure.md"), [
      // The link that was red on the website: the heading is `the-any-type--type-any`.
      "[`any`](../types.md#any--type-any) and [`any`](../types.md#the-any-type--type-any)",
      "[gone](../missing.md) [web](https://example.com/#x) [mail](mailto:a@b.c) [root](/spec/)",
      "`[code](nowhere.md)`",
      "```",
      "[fenced](nowhere.md)",
      "```",
      "# Here",
      "[self](#here) [not here](#there) [folder](..) [file](../types.md)",
    ].join("\n"));
    const page = path.join(folder, "language", "clojure.md");
    assert.deepEqual(brokenLinks(folder), [
      `${page}:1: ../types.md#any--type-any: no such heading`,
      `${page}:2: ../missing.md: no such file`,
      `${page}:8: #there: no such heading`,
    ]);
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
});
