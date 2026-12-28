import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { slug } from "../web/feed.js";

const root = new URL("..", import.meta.url);

test("someone speaks every line of the campaign", () => {
  const missions = readFileSync(new URL("crates/sim/src/campaign/missions.rs", root), "utf8");
  const lines = [...missions.matchAll(/\b(?:Say|Call)\(\s*([A-Z]+),\s*"([^"]*)"/g)];
  assert.equal(lines.length, missions.match(/\b(?:Say|Call)\(/g).length);
  for (const [, speaker, line] of lines) {
    for (const suffix of speaker === "VALE" ? ["-man", "-woman"] : [""]) {
      const file = `assets/speech/${slug(line)}${suffix}.mp3`;
      assert.ok(existsSync(new URL(file, root)), `${file} is missing, see assets/README.md`);
    }
  }
});
