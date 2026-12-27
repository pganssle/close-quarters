// Run with: node --test tests/
import assert from "node:assert/strict";
import { test } from "node:test";
import { decode, describe, encode, summarize, withDerivedCredentials } from "../web/link.js";

const fingerprint = Array.from({ length: 32 }, (_, i) => (i * 37 + 200) % 256);
const mdns = { address: "7090abb5-b9b4-44ec-821c-6d9ad2b5111b.local", port: 38708 };
const routes = {
  "one mDNS name": [mdns],
  "two mDNS names": [mdns, { address: "a5543e18-2dba-463d-b35d-d6035b246191.local", port: 1 }],
  "IPv4": [{ address: "192.168.1.20", port: 65535 }],
  "IPv6": [{ address: "fd00:0000:0000:0000:0000:0000:0000:0a01", port: 5000 }],
  "nothing": [],
};

for (const [name, list] of Object.entries(routes)) {
  test(`links with ${name} survive a round trip`, () => {
    const side = { fingerprint, routes: list };
    const invite = decode(encode(side));
    assert.deepEqual([invite.fingerprint, invite.routes, invite.reply], [fingerprint, list, false]);
    const reply = decode(encode(side, invite));
    assert.deepEqual([reply.fingerprint, reply.routes, reply.reply], [fingerprint, list, true]);
    assert.ok(reply.answers(invite));
    assert.ok(!reply.answers({ fingerprint: [...fingerprint].reverse() }));
  });
}

test("links stay short and use only characters that are safe in a URL", () => {
  const side = { fingerprint, routes: [mdns] };
  assert.equal(encode(side).length, 67);
  assert.equal(encode(side, side).length, 69);
  assert.match(encode(side), /^[\w-]+$/);
});

test("short forms of IPv6 are understood", () => {
  const side = { fingerprint, routes: [{ address: "fd00::a01", port: 5000 }] };
  assert.deepEqual(decode(encode(side)).routes, routes.IPv6);
});

test("damaged links are refused", () => {
  const text = encode({ fingerprint, routes: [mdns] });
  assert.throws(() => decode(text.slice(0, 50)), /incomplete/);
  assert.throws(() => decode(text.slice(0, 30)), /incomplete/);
  assert.throws(() => decode(`${text.slice(0, 40)}%20`), /damaged/);
  assert.throws(() => decode(`_${text.slice(1)}`), /another version/);
  assert.throws(() => decode(""), /incomplete/);
});

test("both sides derive the same credentials from a description", () => {
  const rebuilt = describe("offer", { fingerprint, routes: [mdns] });
  const local = { type: "offer", sdp: rebuilt.sdp.replace(/ice-(ufrag|pwd):.*/g, "ice-$1:own") };
  assert.deepEqual(withDerivedCredentials(local), rebuilt);
  assert.deepEqual(summarize(rebuilt.sdp), { fingerprint, routes: [mdns] });
});
