import assert from "node:assert/strict";
import { test } from "node:test";
import { fromCode, toCode } from "../web/avatar.js";

// As in `Look::CHOICES`.
const counts = [5, 4, 6, 8, 6, 3, 8, 8, 6, 11, 12, 6, 6, 12];
const last = counts.map((count) => count - 1);
const looks = [counts.map(() => 0), last, last.map((n) => n >> 1), last.map((n, i) => (i % 2 ? n : 0))];

test("codes bring back the look they were made from", () => {
  for (const look of looks) {
    const code = toCode(look);
    assert.match(code, /^[0-9A-HJKMNP-TV-Z]{5}-[0-9A-HJKMNP-TV-Z]{5}$/);
    assert.deepEqual([...fromCode(code, counts)], look);
  }
});

test("codes survive being typed by hand", () => {
  const code = toCode(looks[0]);
  assert.deepEqual([...fromCode(` ${code.toLowerCase().replace("-", " ").replaceAll("0", "o")} `, counts)], looks[0]);
});

test("nonsense is not a look", () => {
  for (const text of ["", "hello", "UUUUU-UUUUU", toCode(last).slice(1), toCode(last) + "0"]) {
    assert.equal(fromCode(text, counts), null, text);
  }
  // Valid letters, but for options that do not exist.
  assert.equal(fromCode("ZZZZZ-ZZZZZ", counts), null);
  assert.equal(fromCode("ZZZZZ-ZZZZY", counts), null);
});
