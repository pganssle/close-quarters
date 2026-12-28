// Direct connections between browsers, set up by passing two links by hand:
// the host's invite, and the reply of whoever opens it. An invite is good for
// one player. As soon as it is used, the host gets a new one for the next.

import { decode, describe, encode, summarize, withDerivedCredentials } from "./link.js";

const GATHER_MS = 2500;
const CONNECT_MS = 25_000;
/** Bytes to queue for a player who has stopped listening. */
const BACKLOG = 1 << 20;

const makePeer = (certificate) => new RTCPeerConnection({ certificates: [certificate] });
// The key type is named explicitly because some browsers default to RSA.
const makeCertificate = () =>
  RTCPeerConnection.generateCertificate({ name: "ECDSA", namedCurve: "P-256" });

/** Applies a local description and waits until the browser's addresses are in it. */
async function settle(peer, description) {
  await peer.setLocalDescription(withDerivedCredentials(description));
  await new Promise((resolve) => {
    const check = () => peer.iceGatheringState === "complete" && resolve();
    peer.addEventListener("icegatheringstatechange", check);
    setTimeout(resolve, GATHER_MS);
    check();
  });
  return summarize(peer.localDescription.sdp);
}

/** Reports on a channel. `closed` is called once, whatever the cause. */
function watch(peer, channel, { opened, message, closed }) {
  let over = false;
  const close = () => {
    if (over) return;
    over = true;
    peer.close();
    closed();
  };
  channel.binaryType = "arraybuffer";
  channel.onmessage = (event) => over || message(new Uint8Array(event.data));
  channel.onclose = close;
  peer.addEventListener("connectionstatechange", () => {
    if (peer.connectionState === "failed" && channel.readyState !== "connecting") close();
  });
  if (channel.readyState === "open") opened();
  else channel.onopen = opened;
  return close;
}

/** What gets lost on the way is not sent again, and holds nothing up. */
const FAST = { ordered: false, maxRetransmits: 0 };
/** Bytes that may wait to go out before newer ones are pointless. */
const FAST_BACKLOG = 1 << 14;

/** Takes messages from the channel for those that may get lost. */
function listen(channel, message) {
  channel.binaryType = "arraybuffer";
  channel.onmessage = (event) => message(new Uint8Array(event.data));
}

/** Sends over the first channel, or the fast one if the message isn't vital. */
function transmit(channel, fast, bytes, vital) {
  if (!vital && fast?.readyState === "open") {
    if (fast.bufferedAmount < FAST_BACKLOG) fast.send(bytes);
    return;
  }
  if (channel?.readyState !== "open") return;
  if (channel.bufferedAmount > BACKLOG) channel.close();
  else channel.send(bytes);
}

export class Hosting {
  #events;
  #nextId = 1;
  /** The seat the current invite is for: {peer, channel, fast, own}. */
  #open = null;
  #taken = new Map();
  #stopped = false;

  /** @param events `invite(text)`, `opened(id)`, `message(id, bytes)`, `closed(id)` */
  constructor(events) {
    this.#events = events;
  }

  /** Prepares a seat and announces its invite. */
  async invite() {
    const peer = makePeer(await makeCertificate());
    const channel = peer.createDataChannel("game");
    const fast = peer.createDataChannel("fast", FAST);
    const own = await settle(peer, await peer.createOffer());
    if (this.#stopped) return peer.close();
    if (own.routes.length === 0) throw new Error("This computer is not on a network.");
    this.#open = { peer, channel, fast, own };
    this.#events.invite(encode(own));
  }

  /** Resolves once whoever made this reply is connected. */
  async accept(text) {
    const reply = decode(text);
    if (!reply.reply) throw new Error("That is an invite, not a reply.");
    if (!this.#open || !reply.answers(this.#open.own)) {
      throw new Error("That reply is for an earlier invite. Send them the current one.");
    }
    const { peer, channel, fast } = this.#open;
    this.#open = null;
    const id = this.#nextId++;
    const connected = new Promise((resolve, reject) => {
      let open = false;
      const close = watch(peer, channel, {
        opened: () => {
          open = true;
          this.#taken.set(id, { peer, channel, fast });
          listen(fast, (bytes) => this.#taken.has(id) && this.#events.message(id, bytes));
          this.#events.opened(id);
          resolve();
        },
        message: (bytes) => this.#events.message(id, bytes),
        closed: () => {
          if (this.#taken.delete(id)) this.#events.closed(id);
          else reject(new Error("Could not reach that player. Are you both on the same network?"));
        },
      });
      setTimeout(() => open || close(), CONNECT_MS);
    });
    await peer.setRemoteDescription(describe("answer", reply));
    this.invite();
    return connected;
  }

  send(id, bytes, vital) {
    const { channel, fast } = this.#taken.get(id) ?? {};
    transmit(channel, fast, bytes, vital);
  }

  stop() {
    this.#stopped = true;
    this.#open?.peer.close();
    for (const { peer } of this.#taken.values()) peer.close();
    this.#taken.clear();
  }
}

export class Joining {
  #events;
  #peer = null;
  #channel = null;
  #fast = null;
  #stopped = false;

  /** @param events `opened()`, `message(bytes)`, `closed()` */
  constructor(events) {
    this.#events = events;
  }

  /** Answers an invite. Returns the reply to send to the host. */
  async start(text) {
    const invite = decode(text);
    if (invite.reply) throw new Error("That is a reply, not an invite.");
    const own = await this.#attempt(invite, await makeCertificate());
    return encode(own, invite);
  }

  async #attempt(invite, certificate) {
    const peer = makePeer(certificate);
    this.#peer = peer;
    peer.ondatachannel = ({ channel }) => {
      if (channel.label === "fast") {
        this.#fast = channel;
        listen(channel, (bytes) => this.#stopped || this.#events.message(bytes));
        return;
      }
      this.#channel = channel;
      watch(peer, channel, this.#events);
    };
    peer.addEventListener("iceconnectionstatechange", () => {
      // Firefox gives up after a few seconds, long before a person has passed
      // the reply on. The reply stays valid for a new attempt, because the
      // certificate, and so the credentials, are the same.
      if (peer.iceConnectionState === "failed" && !this.#channel && !this.#stopped) {
        peer.close();
        this.#attempt(invite, certificate);
      }
    });
    await peer.setRemoteDescription(describe("offer", invite));
    return settle(peer, await peer.createAnswer());
  }

  send(bytes, vital) {
    transmit(this.#channel, this.#fast, bytes, vital);
  }

  stop() {
    this.#stopped = true;
    this.#peer?.close();
  }
}
