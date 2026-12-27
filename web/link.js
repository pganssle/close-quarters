// Packs what WebRTC needs to connect two browsers into as few characters as
// possible. A session description is about 500 bytes; this is 67 characters.
//
// Almost all of what is left is random, so compressing it would gain nothing.
// What helps is leaving things out:
//   - Fixed text is written back by `describe`.
//   - ICE credentials are derived from the fingerprint. They need not be
//     secret: DTLS proves that the other side holds the certificate.
//   - Six bits of a random UUID are always the same.
//   - The number of addresses follows from the length.
//
// Layout, in bits: 3 version, 1 kind, [12 tag of the invite, in replies],
// 256 fingerprint, then per address 2 type, 122/32/128 address, 16 port.
//
// Base64url carries 6 bits per character. Using all the punctuation a URL
// fragment allows would reach 6.3, but chat programs cut such links short.

const VERSION = 1;
const MDNS = 0, IPV4 = 1, IPV6 = 2;
const DIGITS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

class BitWriter {
  #bits = "";
  number(value, width) {
    this.#bits += value.toString(2).padStart(width, "0");
  }
  bytes(bytes) {
    for (const byte of bytes) this.number(byte, 8);
  }
  toString() {
    const padded = this.#bits.padEnd(Math.ceil(this.#bits.length / 6) * 6, "0");
    return padded.replace(/.{6}/g, (six) => DIGITS[parseInt(six, 2)]);
  }
}

class BitReader {
  #bits;
  constructor(text) {
    this.#bits = Array.from(text, (c) => {
      const digit = DIGITS.indexOf(c);
      if (digit < 0) throw new Error("That link is damaged.");
      return digit.toString(2).padStart(6, "0");
    }).join("");
  }
  get left() {
    return this.#bits.length;
  }
  number(width) {
    if (this.left < width) throw new Error("That link is incomplete.");
    const value = parseInt(this.#bits.slice(0, width), 2);
    this.#bits = this.#bits.slice(width);
    return value;
  }
  bytes(count) {
    return Array.from({ length: count }, () => this.number(8));
  }
}

const toHex = (bytes) => bytes.map((b) => b.toString(16).padStart(2, "0")).join("");
const fromHex = (hex) => hex.match(/../g).map((pair) => parseInt(pair, 16));

/** Links a reply to its invite, so that a stale one is noticed at once. */
const tagOf = (fingerprint) => fingerprint[0] * 16 + (fingerprint[1] >> 4);

function writeRoute(out, { address, port }) {
  const uuid = address.match(/^(.{8})-(.{4})-4(.{3})-([89ab])(.{3})-(.{12})\.local$/i);
  if (uuid) {
    out.number(MDNS, 2);
    const [, a, b, c, variant, d, e] = uuid;
    for (const digit of a + b + c + d + e) out.number(parseInt(digit, 16), 4);
    out.number(parseInt(variant, 16) & 3, 2);
  } else if (/^\d+(\.\d+){3}$/.test(address)) {
    out.number(IPV4, 2);
    out.bytes(address.split(".").map(Number));
  } else if (address.includes(":")) {
    out.number(IPV6, 2);
    // The URL parser checks the address and lowercases it.
    const [head, tail] = new URL(`http://[${address}]`).hostname.slice(1, -1).split("::");
    const groups = (part) => (part ? part.split(":") : []);
    const [left, right] = [groups(head), groups(tail)];
    const zeros = Array(8 - left.length - right.length).fill("0");
    for (const group of [...left, ...zeros, ...right]) out.number(parseInt(group, 16), 16);
  } else {
    throw new Error(`This browser reports an address of an unknown kind: ${address}`);
  }
  out.number(port, 16);
}

function readRoute(bits) {
  const type = bits.number(2);
  let address;
  if (type === MDNS) {
    const hex = Array.from({ length: 30 }, () => bits.number(4).toString(16)).join("");
    const variant = (8 + bits.number(2)).toString(16);
    address = `${hex.slice(0, 8)}-${hex.slice(8, 12)}-4${hex.slice(12, 15)}-${variant}` +
      `${hex.slice(15, 18)}-${hex.slice(18)}.local`;
  } else if (type === IPV4) {
    address = bits.bytes(4).join(".");
  } else if (type === IPV6) {
    address = toHex(bits.bytes(16)).match(/.{4}/g).join(":");
  } else {
    throw new Error("That link is damaged.");
  }
  return { address, port: bits.number(16) };
}

/**
 * @typedef {{fingerprint: number[], routes: {address: string, port: number}[]}} Side
 */

/** @param {Side} side @param {Side} [invite] what `side` replies to, if anything */
export function encode(side, invite) {
  const out = new BitWriter();
  out.number(VERSION, 3);
  out.number(invite ? 1 : 0, 1);
  if (invite) out.number(tagOf(invite.fingerprint), 12);
  out.bytes(side.fingerprint);
  for (const route of side.routes) writeRoute(out, route);
  return out.toString();
}

/** @returns {Side & {reply: boolean, answers: (invite: Side) => boolean}} */
export function decode(text) {
  const bits = new BitReader(text);
  if (bits.number(3) !== VERSION) {
    throw new Error("That link is from another version of the game.");
  }
  const reply = bits.number(1) === 1;
  const tag = reply ? bits.number(12) : null;
  const fingerprint = bits.bytes(32);
  const routes = [];
  // What remains after the last address is less than one character of padding.
  while (bits.left >= 6) routes.push(readRoute(bits));
  return { reply, fingerprint, routes, answers: (invite) => tag === tagOf(invite.fingerprint) };
}

function credentials(fingerprint) {
  const text = btoa(String.fromCharCode(...fingerprint));
  return { ufrag: text.slice(0, 4), pwd: text.slice(4, 28) };
}

/** Makes the browser use the credentials that the other side will expect. */
export function withDerivedCredentials({ type, sdp }) {
  const { ufrag, pwd } = credentials(readFingerprint(sdp));
  return {
    type,
    sdp: sdp.replace(/^a=ice-ufrag:.*$/m, `a=ice-ufrag:${ufrag}\r`)
      .replace(/^a=ice-pwd:.*$/m, `a=ice-pwd:${pwd}\r`)
      .replaceAll("\r\r", "\r"),
  };
}

function readFingerprint(sdp) {
  const found = sdp.match(/^a=fingerprint:sha-256 (\S+)/im);
  if (!found) throw new Error("This browser did not provide a SHA-256 fingerprint.");
  return fromHex(found[1].replaceAll(":", ""));
}

/** @returns {Side} the parts of a finished local description worth sending */
export function summarize(sdp) {
  const routes = [];
  for (const [, line] of sdp.matchAll(/^a=candidate:(.*?)\r?$/gm)) {
    const [, component, transport, , address, port, , type] = line.split(" ");
    if (component === "1" && transport.toLowerCase() === "udp" && type === "host") {
      routes.push({ address, port: Number(port) });
    }
  }
  return { fingerprint: readFingerprint(sdp), routes };
}

/** Rebuilds the description of the other side. @param {Side} side */
export function describe(type, side) {
  const { ufrag, pwd } = credentials(side.fingerprint);
  const digest = toHex(side.fingerprint).toUpperCase().match(/../g).join(":");
  const sdp = [
    "v=0",
    "o=- 1 1 IN IP4 127.0.0.1",
    "s=-",
    "t=0 0",
    "a=group:BUNDLE 0",
    "m=application 9 UDP/DTLS/SCTP webrtc-datachannel",
    "c=IN IP4 0.0.0.0",
    ...side.routes.map(({ address, port }, i) =>
      `a=candidate:${i + 1} 1 udp ${2113937151 - i} ${address} ${port} typ host`),
    `a=ice-ufrag:${ufrag}`,
    `a=ice-pwd:${pwd}`,
    `a=fingerprint:sha-256 ${digest}`,
    `a=setup:${type === "offer" ? "actpass" : "active"}`,
    "a=mid:0",
    "a=sctp-port:5000",
    "a=max-message-size:262144",
    "",
  ].join("\r\n");
  return { type, sdp };
}
