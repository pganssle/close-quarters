// The medic's side of the camera: vital signs, the state of the link, captions
// for sounds, and what the lens and the signal do to the picture.

/** The name of the file with a spoken line, as in assets/source/speech.py. */
export function slug(line) {
  return line.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
}

/** What each map is in the story, and when the camera's clock starts there. */
const PLACES = {
  Warehouse: {
    name: "Third Company Armoury",
    line: "Someone has opened the gun cages. The loading bay is under fire.",
    clock: [5, 41],
  },
  Garden: {
    name: "Saint Orra's Garden",
    line: "The last stretcher crew is still in the garden.",
    clock: [6, 15],
  },
  Rooftops: {
    name: "Laundry Row",
    line: "The hospital line is down. There's a working phone on the roof.",
    clock: [7, 10],
  },
  Laundry: {
    name: "Municipal Laundry",
    line: "The hospital sent its linen here in the siege, and its paperwork with it.",
    clock: [8, 30],
  },
  "River gates": {
    name: "River Gates",
    line: "The bridge is the only one left. Saye is on his way to it.",
    clock: [10, 55],
  },
  Exchange: {
    name: "Saint Orra's Exchange",
    line: "The city takes over the gates at noon. Venn needs her switchboard.",
    clock: [11, 48],
  },
};

const CAPTIONS = {
  pistol: "Gunshot",
  shotgun: "Gunshot",
  rifle: "Gunshot",
  whizz: "Bullet snaps past",
  "step-concrete": "Boots on concrete",
  "step-grass": "Footsteps in grass",
  "step-metal": "Boots on metal",
  "step-water": "Splashing footsteps",
  reload: "Reloading",
  click: "Dry click",
  hurt: "Cry of pain",
  yelp: "Cry of pain",
  fall: "Body hits ground",
  pickup: "Item collected",
  inject: "Injector",
  jump: "Jump",
  land: "Landing",
  gate: "Door opens",
  shutter: "Shutter rattles",
  taps: "Two taps",
  ring: "Telephone rings",
  bell: "Warning bell",
  engine: "Truck engine",
  clatter: "Rifle hits the road",
  switch: "Switches thrown",
  tram: "Tram bell",
  heart: "Heartbeat",
  press: "Presses running",
  static: "Static",
  lift: "Someone picks up",
  wheels: "Wheels on paving",
  distant: "Distant explosion",
};
/** Sounds that come over the radio. */
const RADIO = ["taps", "static"];
/** Sounds without a direction, unless they are given one. */
const EVERYWHERE = ["tram", "heart"];
/** The player's own sounds that are worth a caption; they made the others. */
const OWN = ["reload", "click", "hurt", "inject"];
const CAPTION_TIME = 2200;
const CONNECT_TIME = 2600;

/** The side a sound is on, given how far to the left and ahead it is. */
export function side(left, ahead) {
  if (Math.abs(left) > Math.abs(ahead)) return left > 0 ? "Left" : "Right";
  return ahead > 0 ? "Ahead" : "Behind";
}

/** The caption for a sound, or null if it does not need one. */
export function caption(name, left, ahead) {
  const text = CAPTIONS[name];
  if (!text) return null;
  if (name === "whizz") return text;
  if (RADIO.includes(name)) return `Radio · ${text}`;
  if (EVERYWHERE.includes(name) && left === 0 && ahead === 0) return text;
  if (Math.hypot(left, ahead) >= 0.6) return `${side(left, ahead)} · ${text}`;
  return OWN.includes(name) ? `You · ${text}` : null;
}

/** A number for a patient that stays the same for a name. */
export function casualty(name) {
  let sum = 7;
  for (const letter of name) sum = (sum * 31 + letter.codePointAt(0)) % 9000;
  return String(sum + 1000);
}

/** One heartbeat as a doctor would see it; `t` runs from 0 to 1. */
export function trace(t) {
  const bump = (at, width, height) => height * Math.exp(-(((t - at) / width) ** 2));
  return bump(0.18, 0.035, 0.13) + bump(0.285, 0.011, -0.14) + bump(0.31, 0.012, 1) +
    bump(0.337, 0.013, -0.28) + bump(0.56, 0.055, 0.24);
}

export class Feed {
  #find;
  #settings;
  #name = "";
  #map = null;
  #since = 0;
  #alive = false;
  #health = 100;
  #breath = 1;
  #beat = 0;
  #rate = 74;
  #line = [];
  #static = 0;
  #last = 0;
  #speech = null;

  /** `settings` tells whether "captions" and "interference" are on. */
  constructor(find, settings) {
    this.#find = find;
    this.#settings = settings;
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 128;
    const c = canvas.getContext("2d");
    const grain = c.createImageData(128, 128);
    for (let i = 0; i < grain.data.length; i += 4) {
      grain.data.fill(Math.random() * 255, i, i + 3);
      grain.data[i + 3] = 255;
    }
    c.putImageData(grain, 0, 0);
    find("grain").style.backgroundImage = `url(${canvas.toDataURL()})`;
    requestAnimationFrame((now) => this.#draw(now));
  }

  #text(id, value) {
    const element = this.#find(id);
    if (element.textContent !== String(value)) element.textContent = value;
  }

  /** Shows a message over the picture until the link is (back) up. */
  #status(title, line, state) {
    this.#text("link-title", title);
    this.#text("link-line", line);
    this.#find("link").dataset.state = state;
  }

  /** Forgets the last match, so that the next one starts by connecting. */
  reset() {
    this.#map = null;
    this.#alive = false;
    this.#static = 0;
    this.#find("captions").replaceChildren();
    this.#find("link").dataset.state = "";
    this.hush();
  }

  /** Shows a line of dialogue under the face. */
  say(speaker, text, seconds) {
    this.#text("speaker", speaker);
    this.#text("line", text);
    this.#find("speech").hidden = false;
    clearTimeout(this.#speech);
    this.#speech = setTimeout(() => this.hush(), seconds * 1000);
  }

  hush() {
    clearTimeout(this.#speech);
    this.#find("speech").hidden = true;
  }

  update(state, name) {
    const now = performance.now();
    this.#health = state.health;
    this.#breath = state.sprint;
    if (name !== this.#name) {
      this.#name = name;
      this.#text("patient", name);
      this.#text("casualty", `Casualty ${casualty(name)} · Third Company`);
    }
    const alive = state.respawn === null;
    if (state.map !== this.#map) {
      this.#map = state.map;
      this.#since = now;
      const place = PLACES[state.map];
      this.#text("place", place?.name ?? "");
      this.#find("camera").hidden = !place;
      if (place) this.#status(state.mission ?? place.name, place.line, "connecting");
      this.disturb(1);
    } else if (alive !== this.#alive) {
      this.disturb(1);
      if (alive) this.#status("Patient connected", "", "up");
    }
    if (!alive) {
      if (state.failure) this.hush();
      const why = state.failure ? `${state.failure}. ` : "";
      // Whoever dies on a mission has to start over.
      const next = state.mission && !state.failure ? "Restarting mission…" : "Restoring link…";
      this.#status("Link lost", `${why}${next} ${Math.ceil(state.respawn)}`, "lost");
    } else if (this.#find("link").dataset.state === "connecting" && now - this.#since > CONNECT_TIME) {
      this.#status("Patient connected", "", "up");
    }
    this.#alive = alive;
    this.#find("hud").classList.toggle("lost", !alive);
    const [hours, minutes] = PLACES[state.map]?.clock ?? [0, 0];
    const seconds = Math.floor((now - this.#since) / 1000) + minutes * 60 + hours * 3600;
    const two = (value) => String(Math.floor(value)).padStart(2, "0");
    this.#text("stamp", `${two(seconds / 3600)}:${two((seconds / 60) % 60)}:${two(seconds % 60)}`);
    const critical = alive && state.health < 35;
    this.#text("condition", !alive ? "No signal" : critical ? "Patient critical" : "Stable");
    this.#text("rate", alive ? Math.round(this.#rate) : "--");
  }

  /** Disturbs the picture, 0..1. */
  disturb(amount) {
    if (this.#settings("interference")) this.#static = Math.max(this.#static, amount);
  }

  heard(name, left, ahead) {
    if (name === "hurt") this.disturb(0.75);
    if (name === "distant") this.disturb(0.12);
    if (!this.#settings("captions")) return;
    const text = caption(name, left, ahead);
    if (!text) return;
    const list = this.#find("captions");
    let item = [...list.children].find((other) => other.textContent === text);
    if (!item) {
      item = document.createElement("li");
      item.textContent = text;
      list.append(item);
      while (list.children.length > 3) list.firstChild.remove();
    }
    clearTimeout(item.timer);
    item.timer = setTimeout(() => item.remove(), CAPTION_TIME);
  }

  #draw(now) {
    requestAnimationFrame((next) => this.#draw(next));
    const dt = Math.min(0.1, (now - this.#last) / 1000);
    this.#last = now;
    if (this.#find("hud").hidden) return;

    // Exertion and blood loss both speed up the heart.
    const wanted = 74 + (1 - this.#breath) * 55 + (100 - this.#health) * 0.6;
    this.#rate += (wanted - this.#rate) * (1 - Math.exp(-dt / 1.5));
    const canvas = this.#find("ecg");
    const { width, height } = canvas;
    // The spikes are shorter than a frame can be.
    const parts = Math.max(1, Math.ceil(dt / 0.006));
    for (let i = 0; i < parts; i++) {
      this.#beat = (this.#beat + ((dt / parts) * this.#rate) / 60) % 1;
      this.#line.push([(dt / parts) * 150, this.#alive ? trace(this.#beat) : 0]);
    }
    let length = this.#line.reduce((sum, [step]) => sum + step, 0);
    while (length > width) length -= this.#line.shift()[0];
    const c = canvas.getContext("2d");
    c.clearRect(0, 0, width, height);
    c.beginPath();
    let x = width - length;
    for (const [step, value] of this.#line) c.lineTo((x += step), height * (0.74 - value * 0.6));
    c.strokeStyle = getComputedStyle(canvas).color;
    c.lineWidth = 2.5;
    c.stroke();

    // Noise in bands, like a signal that tears.
    this.#static *= Math.exp(-dt / 0.22);
    const lost = !this.#alive && this.#map !== null && this.#settings("interference") ? 0.2 : 0;
    const amount = Math.max(this.#static, lost);
    const snow = this.#find("static");
    snow.hidden = amount < 0.02;
    this.#find("stage").style.transform =
      this.#static > 0.05 ? `translate(${(Math.random() - 0.5) * this.#static * 22}px, 0)` : "";
    if (snow.hidden) return;
    const s = snow.getContext("2d");
    const picture = s.createImageData(snow.width, snow.height);
    let band = 0;
    for (let y = 0; y < snow.height; y++) {
      if (Math.random() < 0.12) band = Math.random() < amount ? Math.random() : 0.12;
      for (let px = 0; px < snow.width; px++) {
        const i = (y * snow.width + px) * 4;
        const value = Math.random() * 255;
        picture.data[i] = value * 0.86;
        picture.data[i + 1] = value * 0.96;
        picture.data[i + 2] = value;
        picture.data[i + 3] = 255 * amount * (0.15 + band * 0.75);
      }
    }
    s.putImageData(picture, 0, 0);
  }
}
