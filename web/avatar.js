// Turns a look into a short code and back, e.g. "K7Q2X-M9PD4".

// How many bits each choice gets, in the order of `Look` in
// `crates/face/src/look.rs`. There is room for more options, and changing any
// of these makes existing codes useless.
const BITS = [3, 3, 3, 4, 3, 3, 4, 4, 3, 4, 4, 3, 4, 4];
// Crockford's alphabet: no letters that look like digits, and no U.
const ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const LENGTH = 10;
const SPARE = BigInt(LENGTH * 5 - BITS.reduce((a, b) => a + b));

// The bit that is left over catches some of the typos.
const parity = (value) => BigInt(value.toString(2).replaceAll("0", "").length % 2);

export function toCode(look) {
  let value = 0n;
  BITS.forEach((bits, i) => (value = (value << BigInt(bits)) | BigInt(look[i])));
  value = (value << SPARE) | parity(value);
  let text = "";
  for (let i = 0; i < LENGTH; i++, value >>= 5n) text = ALPHABET[Number(value & 31n)] + text;
  return `${text.slice(0, 5)}-${text.slice(5)}`;
}

/** The look for a code, or null. `counts` says how many options there are. */
export function fromCode(text, counts) {
  const clean = text.toUpperCase().replace(/[\s-]/g, "").replaceAll("O", "0").replace(/[IL]/g, "1");
  if (clean.length !== LENGTH) return null;
  let value = 0n;
  for (const letter of clean) {
    const digit = ALPHABET.indexOf(letter);
    if (digit < 0) return null;
    value = (value << 5n) | BigInt(digit);
  }
  const check = value & ((1n << SPARE) - 1n);
  value >>= SPARE;
  if (check !== parity(value)) return null;
  const look = new Uint8Array(BITS.length);
  for (let i = BITS.length - 1; i >= 0; i--) {
    look[i] = Number(value & ((1n << BigInt(BITS[i])) - 1n));
    value >>= BigInt(BITS[i]);
  }
  return look.every((option, i) => option < counts[i]) ? look : null;
}
