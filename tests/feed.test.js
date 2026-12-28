import assert from "node:assert/strict";
import { test } from "node:test";
import { caption, casualty, side, trace } from "../web/feed.js";

test("sounds come from where the patient would say they do", () => {
  assert.equal(side(3, 1), "Left");
  assert.equal(side(-3, 1), "Right");
  assert.equal(side(1, 3), "Ahead");
  assert.equal(side(1, -3), "Behind");
});

test("captions name the direction, except for the patient's own sounds", () => {
  assert.equal(caption("step-metal", 5, 0), "Left · Boots on metal");
  assert.equal(caption("reload", 0, 0), "You · Reloading");
  assert.equal(caption("whizz", 0, 0.3), "Bullet snaps past");
  // The player already knows about these.
  assert.equal(caption("step-metal", 0, 0), null);
  assert.equal(caption("pistol", 0, 0), null);
  assert.equal(caption("impact", 5, 5), null);
});

test("casualty numbers have four digits and belong to a name", () => {
  for (const name of ["", "A", "Sweaty Nostril", "🫀"]) assert.match(casualty(name), /^\d{4}$/);
  assert.equal(casualty("Vale"), casualty("Vale"));
  assert.notEqual(casualty("Vale"), casualty("Saye"));
});

test("a heartbeat starts and ends at rest", () => {
  assert.ok(Math.abs(trace(0)) < 0.01 && Math.abs(trace(1)) < 0.01);
  assert.ok(trace(0.31) > 0.8);
});
