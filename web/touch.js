// Controls for screens without a mouse. The left thumb walks from wherever it
// lands, and the right one turns, also while it holds the trigger.

/** How far the thumb travels for walking at full speed, in CSS pixels. */
const REACH = 46;
/** Beyond this, relative to the reach, the avatar runs. */
const RUN = 1.5;
/** Smaller movements are a thumb that isn't quite still. */
const REST = 0.18;

/** What a thumb this far from where it landed means: {x, y, sprint}. */
export function steer(dx, dy) {
  const distance = Math.hypot(dx, dy) / REACH;
  if (distance < REST) return { x: 0, y: 0, sprint: false };
  const pace = Math.min(1, distance) / distance / REACH;
  const [x, y] = [dx * pace, -dy * pace];
  // Only forwards, or it would happen while backing off.
  return { x, y, sprint: distance > RUN && y > 0.8 };
}

/**
 * Listens to the elements of the touch layer.
 *
 * `turn` gets the pixels that a thumb moved sideways, `press` the name of a
 * button that was pushed.
 */
export class Touch {
  #walk = { x: 0, y: 0, sprint: false };
  #firing = null;
  #turning = new Map();
  #release = () => {};

  constructor({ stick, look, fire, buttons, turn, press }) {
    const knob = stick.querySelector("i");
    const base = stick.querySelector("b");
    let walking = null;
    let origin = [0, 0];

    const stop = () => {
      walking = null;
      this.#walk = steer(0, 0);
      stick.classList.remove("held", "running");
      base.style.translate = knob.style.translate = "";
    };
    stick.addEventListener("pointerdown", (event) => {
      event.preventDefault();
      if (walking !== null) return;
      walking = event.pointerId;
      stick.setPointerCapture(walking);
      origin = [event.clientX, event.clientY];
      const box = stick.getBoundingClientRect();
      base.style.translate = `${origin[0] - box.left}px ${origin[1] - box.top}px`;
      knob.style.translate = "";
      stick.classList.add("held");
    });
    stick.addEventListener("pointermove", (event) => {
      if (event.pointerId !== walking) return;
      const [dx, dy] = [event.clientX - origin[0], event.clientY - origin[1]];
      this.#walk = steer(dx, dy);
      stick.classList.toggle("running", this.#walk.sprint);
      const most = Math.min(1, (REACH * RUN) / Math.max(1, Math.hypot(dx, dy)));
      knob.style.translate = `${dx * most}px ${dy * most}px`;
    });
    for (const end of ["pointerup", "pointercancel", "lostpointercapture"]) {
      stick.addEventListener(end, (event) => event.pointerId === walking && stop());
    }

    for (const element of [look, fire]) {
      element.addEventListener("pointerdown", (event) => {
        event.preventDefault();
        element.setPointerCapture(event.pointerId);
        this.#turning.set(event.pointerId, event.clientX);
        if (element === fire) {
          this.#firing = event.pointerId;
          press("fire");
        }
      });
      element.addEventListener("pointermove", (event) => {
        const before = this.#turning.get(event.pointerId);
        if (before === undefined) return;
        this.#turning.set(event.pointerId, event.clientX);
        turn(event.clientX - before);
      });
      for (const end of ["pointerup", "pointercancel", "lostpointercapture"]) {
        element.addEventListener(end, (event) => {
          this.#turning.delete(event.pointerId);
          if (event.pointerId === this.#firing) this.#firing = null;
        });
      }
    }
    for (const button of buttons) {
      button.addEventListener("pointerdown", (event) => {
        event.preventDefault();
        press(button.dataset.press);
      });
    }
    this.#release = () => {
      stop();
      this.#firing = null;
      this.#turning.clear();
    };
  }

  get walk() {
    return this.#walk;
  }
  get firing() {
    return this.#firing !== null;
  }
  /** Lets go of everything, for when the layer disappears under the thumbs. */
  release() {
    this.#release();
  }
}

/**
 * The share of the screen's pixels per side that the game draws.
 *
 * Phones have more pixels than their graphics chips can handle.
 */
export class Resolution {
  static #MOST = 1.5; // Pixels per CSS pixel.
  static #LEAST = 0.75;
  static #SLOW = 1 / 32; // Seconds per frame.
  static #PATIENCE = 90; // Frames.
  #density;
  #frames = 0;
  #wasSlow = false;
  #seconds = 0;

  constructor(density) {
    this.#density = density;
    this.pixels = Math.min(density, Resolution.#MOST);
  }

  get share() {
    return this.pixels / this.#density;
  }
  /** Takes the duration of a frame. Returns whether the resolution changed. */
  frame(seconds) {
    // Pauses say nothing about speed.
    if (seconds > 0.25) return false;
    this.#frames += 1;
    this.#seconds += seconds;
    if (this.#frames < Resolution.#PATIENCE) return false;
    const slow = this.#seconds / this.#frames > Resolution.#SLOW;
    this.#frames = this.#seconds = 0;
    // Loading something can take a moment, so once is not enough.
    const twice = slow && this.#wasSlow;
    this.#wasSlow = slow && !twice;
    if (!twice || this.pixels <= Resolution.#LEAST) return false;
    this.pixels = Math.max(Resolution.#LEAST, this.pixels * 0.8);
    return true;
  }
}
