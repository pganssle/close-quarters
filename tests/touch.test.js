import assert from "node:assert/strict";
import { test } from "node:test";
import { Resolution, steer } from "../web/touch.js";

test("a resting thumb does not walk", () => {
  assert.deepEqual(steer(3, -3), { x: 0, y: 0, sprint: false });
});

test("up is forwards, and half way is half the pace", () => {
  const { x, y, sprint } = steer(0, -23);
  assert.ok(Math.abs(x) < 1e-9 && Math.abs(y - 0.5) < 1e-9 && !sprint);
});

test("pushing further runs, but only forwards", () => {
  assert.equal(steer(0, -90).sprint, true);
  assert.equal(steer(0, -50).sprint, false);
  assert.equal(steer(0, 90).sprint, false);
  assert.equal(steer(90, 0).sprint, false);
  assert.ok(Math.hypot(steer(90, -90).x, steer(90, -90).y) <= 1.000001);
});

test("the resolution drops while frames are slow, down to a limit", () => {
  const resolution = new Resolution(3);
  assert.equal(resolution.share, 0.5);
  for (let i = 0; i < 90; i++) resolution.frame(1 / 60);
  assert.equal(resolution.share, 0.5);
  for (let i = 0; i < 5000; i++) resolution.frame(1 / 15);
  assert.equal(resolution.pixels, 0.75);
});

test("a screen with few pixels is drawn in full", () => {
  assert.equal(new Resolution(1).share, 1);
});
