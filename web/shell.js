// Everything around the 3D view: menu, HUD, input, sound and connections.
// crates/client/src/shell.rs lists what the game calls on `window.shell`.

import { fromCode, toCode } from "./avatar.js";
import { Feed } from "./feed.js";
import { decode } from "./link.js";
import { Hosting, Joining } from "./peers.js";

/** Set once the game has loaded: runs a match. See crates/client/src/host.rs. */
let Host = null;
let game = null;
/** The invite this page was opened with, if any. */
let invited = null;

window.shell = (() => {
  const $ = (id) => document.getElementById(id);
  const query = new URLSearchParams(location.search);
  // Read on every frame, so that scripts can change them without a reload.
  const debug = (key) => new URLSearchParams(location.search).get(key);
  const saved = {
    get: (key, fallback) => localStorage.getItem(`sps.${key}`) ?? fallback,
    set: (key, value) => localStorage.setItem(`sps.${key}`, value),
  };
  const clamp = (value, low, high) => Math.min(high, Math.max(low, value));

  // --- Menu -------------------------------------------------------------

  const randomSeed = () => crypto.getRandomValues(new Uint32Array(1))[0];
  /** One byte per choice in the designer. A first byte of 255 means random. */
  const seededLook = (seed) => {
    const bytes = new Uint8Array(14);
    bytes[0] = 255;
    new DataView(bytes.buffer).setUint32(1, seed, true);
    return bytes;
  };
  let look = seededLook(randomSeed());
  try {
    const kept = JSON.parse(saved.get("avatar", "null"));
    if (kept?.length === look.length) look = Uint8Array.from(kept);
  } catch {
    // Whatever is stored there is not ours.
  }
  const keepLook = () => saved.set("avatar", JSON.stringify([...look]));
  keepLook();
  // Any two of these fit into the 16 characters that a name can have.
  const randomName = () => {
    const pick = (words) => words[randomSeed() % words.length];
    const first = pick([
      "Anxious", "Bashful", "Bitter", "Clammy", "Gloomy", "Grumpy", "Haunted", "Jumpy",
      "Nervous", "Puzzled", "Queasy", "Shifty", "Sleepy", "Smug", "Startled", "Sweaty",
    ]);
    const second = pick([
      "Beard", "Cheek", "Dentist", "Earlobe", "Eyelid", "Fringe", "Molar", "Mole",
      "Nostril", "Pore", "Stubble", "Temple", "Tonsil", "Tooth", "Whisker", "Wrinkle",
    ]);
    return `${first} ${second}`;
  };
  $("name").value = query.get("name") || saved.get("name", "") || randomName();
  $("sensitivity").value = saved.get("sensitivity", 1);
  $("sensitivity").addEventListener("input", (e) => saved.set("sensitivity", e.target.value));
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  for (const [key, standard] of [["captions", true], ["interference", !calm]]) {
    const box = $(`${key}-on`);
    box.checked = saved.get(key, String(standard)) === "true";
    box.addEventListener("change", () => saved.set(key, String(box.checked)));
  }
  const camera = new Feed($, (key) => $(`${key}-on`).checked);
  for (const button of document.querySelectorAll(".open-settings")) {
    button.addEventListener("click", () => $("settings").showModal());
  }

  // The game says what there is to choose from, one choice per byte.
  const designer = (() => {
    /** Per choice, a function that shows the option that is currently chosen. */
    let rows = [];
    let choices = [];
    const code = $("avatar-code");
    const say = (message) => ($("code-status").textContent = message);
    function refresh() {
      rows.forEach((show, i) => show(look[i]));
      code.value = toCode(look);
      say("");
      listSaved();
    }
    function wear(text) {
      const wanted = fromCode(text, choices.map((choice) => choice.options.length));
      if (!wanted) return false;
      look = wanted;
      keepLook();
      refresh();
      return true;
    }
    const savedCodes = () => JSON.parse(saved.get("avatars", "[]"));
    function listSaved() {
      $("saved-looks").replaceChildren(...savedCodes().map((text) => {
        const kept = fromCode(text, choices.map((choice) => choice.options.length));
        const row = document.createElement("div");
        const use = document.createElement("button");
        use.type = "button";
        use.className = "use";
        use.setAttribute("aria-pressed", text === code.value);
        // Skin, hair and clothes, to tell them apart.
        choices.forEach(({ options }, i) => {
          if (!kept || !String(options[0]).startsWith("#")) return;
          const dot = document.createElement("i");
          dot.style.background = options[kept[i]];
          use.append(dot);
        });
        use.append(text);
        use.addEventListener("click", () => wear(text) || say("That avatar is from another version."));
        const forget = document.createElement("button");
        forget.type = "button";
        forget.textContent = "×";
        forget.setAttribute("aria-label", `Delete ${text}`);
        forget.addEventListener("click", () => {
          saved.set("avatars", JSON.stringify(savedCodes().filter((other) => other !== text)));
          listSaved();
        });
        row.append(use, forget);
        return row;
      }));
    }
    code.addEventListener("focus", () => code.select());
    code.addEventListener("input", () => {
      const complete = code.value.replace(/[\s-]/g, "").length >= 10;
      if (!wear(code.value)) say(complete ? "That is not an avatar code." : "");
    });
    code.addEventListener("blur", refresh);
    // Enter would start a game.
    code.addEventListener("keydown", (event) => event.key === "Enter" && event.preventDefault());
    $("copy-code").addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(code.value);
        say("Copied.");
      } catch {
        code.focus();
      }
    });
    $("save-look").addEventListener("click", () => {
      saved.set("avatars", JSON.stringify([...new Set([...savedCodes(), code.value])]));
      listSaved();
      say("Saved.");
    });
    function choose(i, option) {
      look = look.slice();
      look[i] = option;
      keepLook();
      refresh();
    }
    function swatches(row, i, { name, options }) {
      const buttons = options.map((color, option) => {
        const button = document.createElement("button");
        button.type = "button";
        button.style.background = color;
        button.setAttribute("aria-label", `${name} ${option + 1}`);
        button.addEventListener("click", () => choose(i, option));
        return button;
      });
      const list = document.createElement("div");
      list.className = "swatches";
      list.append(...buttons);
      row.append(list);
      return (chosen) => buttons.forEach((b, at) => b.setAttribute("aria-pressed", at === chosen));
    }
    function stepper(row, i, { name, options }) {
      const value = document.createElement("output");
      const step = (by, label, sign) => {
        const button = document.createElement("button");
        button.type = "button";
        button.textContent = sign;
        button.setAttribute("aria-label", `${label} ${name.toLowerCase()}`);
        button.addEventListener("click", () =>
          choose(i, (look[i] + by + options.length) % options.length));
        return button;
      };
      const box = document.createElement("div");
      box.className = "stepper";
      box.append(step(-1, "Previous", "‹"), value, step(1, "Next", "›"));
      row.append(box);
      return (chosen) => (value.textContent = options[chosen]);
    }
    function build() {
      let group = null;
      choices = game.wardrobe();
      rows = choices.map((choice, i) => {
        if (choice.group !== group) {
          group = choice.group;
          const title = document.createElement("h3");
          title.textContent = group;
          $("choices").append(title);
        }
        const row = document.createElement("div");
        row.className = "choice";
        const label = document.createElement("span");
        label.textContent = choice.name;
        row.append(label);
        $("choices").append(row);
        const isColor = String(choice.options[0]).startsWith("#");
        return (isColor ? swatches : stepper)(row, i, choice);
      });
      // Until now this may have been the seed of a random look.
      if (look[0] === 255) look = game.randomLook(new DataView(look.buffer).getUint32(1, true));
      keepLook();
      refresh();
      $("design").disabled = false;
    }
    function show(open) {
      $("designer").hidden = !open;
      $("menu-main").hidden = open;
    }
    $("design").addEventListener("click", () => show(true));
    $("design-done").addEventListener("click", () => show(false));
    $("reroll").addEventListener("click", () => {
      look = game.randomLook(randomSeed());
      keepLook();
      refresh();
    });
    return { build, open: () => playing() ? false : !$("designer").hidden };
  })();
  $("menu").addEventListener("submit", (event) => {
    event.preventDefault();
    if ($("join").disabled) return;
    saved.set("name", $("name").value);
    sound.unlock();
    $("problem").textContent = "";
    if (invited) {
      copy($("reply-link"));
      $("join").textContent = "Copied. Copy again";
      $("intro").textContent = "Send your reply to whoever invited you. " +
        "The game starts here as soon as they open it.";
    } else {
      net.host({
        map: Number($("map-choice").value),
        players: Number($("players").value),
        minutes: Number(query.get("minutes") ?? $("minutes").value),
      });
      capture();
    }
  });

  $("wake").addEventListener("click", () => {
    sound.unlock();
    $("problem").textContent = "";
    net.host("tutorial");
    capture();
  });

  /** The end of the tutorial or of a mission. */
  function finished() {
    const played = net.running();
    if (played?.mission !== undefined && played.mission + 1 < Host.missions().length) {
      saved.set("mission", Math.max(reached(), played.mission + 1));
    }
    $("dark").classList.add("shut");
    setTimeout(() => {
      $("dark").classList.remove("shut");
      if (played === null || net.running() !== played) return;
      if (played.mission + 1 < Host.missions().length) playMission(played.mission + 1);
      else showMenu("");
    }, 3000);
  }

  // --- Campaign ---------------------------------------------------------

  /** The number of the last mission that the player has got to, from 0. */
  function reached() {
    const mission = Number(saved.get("mission", 0));
    return Number.isInteger(mission) ? clamp(mission, 0, Host.missions().length - 1) : 0;
  }
  function playMission(mission) {
    net.stop();
    net.host({ mission });
  }
  function listMissions() {
    const titles = Host.missions().slice(0, reached() + 1);
    $("mission-choice").replaceChildren(...titles.map((title, i) => new Option(`${i + 1}. ${title}`, i)));
    $("mission-choice").value = titles.length - 1;
    $("mission-choice").parentElement.hidden = titles.length < 2;
    $("campaign").textContent = titles.length < 2 ? "Campaign" : "Continue campaign";
  }
  $("campaign").addEventListener("click", () => {
    sound.unlock();
    $("problem").textContent = "";
    playMission(Number($("mission-choice").value));
    capture();
  });
  $("leave").addEventListener("click", () => showMenu(""));

  function showMenu(problem) {
    net.stop();
    if (document.pointerLockElement) document.exitPointerLock();
    // An invite works once, so what is left is to start a game of one's own.
    invited = null;
    history.replaceState(null, "", location.pathname + location.search);
    prepareMenu();
    $("menu").hidden = false;
    for (const id of ["hud", "scores", "invite"]) $(id).hidden = true;
    $("problem").textContent = problem;
  }

  function prepareMenu() {
    $("match-options").hidden = invited !== null;
    $("paste-invite").hidden = invited !== null;
    $("wake").hidden = invited !== null;
    $("wake").disabled = Host === null;
    $("campaign-options").hidden = invited !== null;
    $("campaign").disabled = Host === null;
    if (Host !== null) listMissions();
    $("reply-link").hidden = true;
    $("join").disabled = Host === null || invited !== null;
    $("join").textContent = Host === null ? "Loading…" : "Start a game";
    if (invited === null) {
      $("intro").textContent = "Watch their eyes. You control the trigger.";
      return;
    }
    $("intro").textContent = "You've been invited to join the fight in Veyra.";
    if (Host === null) return;
    $("join").textContent = "Preparing…";
    net.join(invited).then((reply) => {
      $("reply-link").value = linkTo(reply);
      $("reply-link").hidden = false;
      $("join").disabled = false;
      $("join").textContent = fromDisk ? "Copy your reply code" : "Copy your reply link";
    }, (error) => showMenu(error.message));
  }

  // --- Links ------------------------------------------------------------
  // The part after # never leaves the browser, so whatever serves this page
  // does not learn who plays with whom.

  // A page opened from disk has no address that works on another computer, so
  // there the players pass on just the text, and paste it.
  const fromDisk = location.protocol === "file:";
  const linkTo = (text) => (fromDisk ? "" : location.origin + location.pathname + "#") + text;
  if (fromDisk) {
    for (const element of document.querySelectorAll(".link-word")) element.textContent = "code";
    $("reply-how").textContent = "Paste the code they send back";
  }
  const textOf = (link) => link.trim().split("#").at(-1);

  function copy(field) {
    field.select();
    // The clipboard API only exists on https and localhost.
    if (navigator.clipboard) navigator.clipboard.writeText(field.value).catch(() => {});
    else document.execCommand("copy");
  }
  $("use-invite").addEventListener("click", () => {
    const text = textOf($("invite-code").value);
    try {
      if (decode(text).reply) throw new Error("That is a reply. Paste it into the game it is for.");
    } catch (error) {
      $("problem").textContent = error.message;
      return;
    }
    invited = text;
    $("invite-code").value = "";
    $("problem").textContent = "";
    prepareMenu();
  });
  $("copy-invite").addEventListener("click", () => {
    copy($("invite-link"));
    $("invite-status").textContent = "Copied.";
  });
  $("invite").addEventListener("submit", (event) => {
    event.preventDefault();
    net.accept(textOf($("reply").value)).catch(() => {});
    $("reply").value = "";
  });

  // A reply that is opened as a link lands in a new tab, which hands it to
  // the tab that runs the match.
  const tabs = new BroadcastChannel("second-person-shooter");
  tabs.onmessage = async ({ data }) => {
    if (data.reply === undefined || !net.hosting()) return;
    const answer = (status, text) => tabs.postMessage({ about: data.reply, status, text });
    try {
      const done = net.accept(data.reply);
      answer("trying", "Connecting…");
      await done;
      answer("done", "They are in. You can close this tab.");
    } catch (error) {
      answer("failed", error.message);
    }
  };
  function passOn(reply) {
    $("menu").hidden = true;
    $("returned").hidden = false;
    const say = (text) => ($("returned-status").textContent = text);
    say("Looking for your game…");
    const lost = setTimeout(() => {
      say("Your game is not open in this browser. If it is open in another one, paste this link there.");
    }, 1500);
    tabs.onmessage = ({ data }) => {
      if (data.about !== reply) return;
      clearTimeout(lost);
      say(data.text);
      if (data.status === "done") window.close(); // Only works in some browsers.
    };
    tabs.postMessage({ reply });
  }

  // --- Input ------------------------------------------------------------

  const canvas = $("game");
  const held = new Set();
  const FORWARD = ["KeyW", "ArrowUp"];
  /** Milliseconds between two taps that count as one gesture. */
  const DOUBLE_TAP = 300;
  let turned = 0;
  let firing = false;
  let clicked = false;
  let reload = false;
  let jump = false;
  let heal = false;
  let running = false;
  let lastForward = -Infinity;
  let select = -1;
  let heldWeapon = 1;
  let owned = [];
  let lastTake = performance.now();

  /** Whether the player has let go of the mouse. */
  let paused = false;

  const playing = () => $("menu").hidden;
  function capture() {
    // Rejected when asked too soon after Esc. The next click tries again.
    canvas.requestPointerLock()?.catch?.(() => {});
  }
  document.addEventListener("pointerlockchange", () => {
    const locked = document.pointerLockElement === canvas;
    if (!locked) firing = false;
    paused = !locked;
    showControls();
  });
  /** Offers what the player can do while the mouse is free. */
  function showControls() {
    const free = playing() && document.pointerLockElement !== canvas;
    $("unlocked").hidden = !free;
    $("invite").hidden = !free || !net.hosting();
    $("leave").hidden = net.running()?.mission === undefined;
  }
  document.addEventListener("mousemove", (event) => {
    if (document.pointerLockElement === canvas) {
      turned -= event.movementX * 0.0022 * Number($("sensitivity").value);
    }
  });
  document.addEventListener("mousedown", (event) => {
    if (!playing() || event.target.closest(".panel, button")) return;
    if (document.pointerLockElement !== canvas) return capture();
    if (event.button === 0) firing = clicked = true;
  });
  document.addEventListener("mouseup", (event) => {
    if (event.button === 0) firing = false;
  });
  document.addEventListener("contextmenu", (event) => {
    if (playing() && !event.target.closest(".panel")) event.preventDefault();
  });
  document.addEventListener("wheel", (event) => {
    if (!playing() || event.deltaY === 0) return;
    const step = event.deltaY > 0 ? 1 : 3;
    for (let i = 1, at = heldWeapon; i < 4; i++) {
      at = (at + step) % 4;
      if (owned[at]) {
        select = heldWeapon = at;
        break;
      }
    }
  });
  document.addEventListener("keydown", (event) => {
    if (!playing() || event.ctrlKey || event.metaKey || event.altKey) return;
    if (event.target.closest(".panel")) return;
    if (/^(Tab|Space|Arrow)/.test(event.code)) event.preventDefault();
    if (event.repeat) return;
    held.add(event.code);
    if (event.code === "Space") jump = true;
    if (event.code === "KeyR") reload = true;
    if (event.code === "KeyH") heal = true;
    if (FORWARD.includes(event.code)) {
      running = event.timeStamp - lastForward < DOUBLE_TAP;
      lastForward = event.timeStamp;
    }
    if (/^Digit[1-4]$/.test(event.code)) select = Number(event.code.at(-1)) - 1;
    if (event.code === "Tab") showScores();
  });
  document.addEventListener("keyup", (event) => {
    held.delete(event.code);
    if (event.code === "Tab") showScores();
  });
  window.addEventListener("blur", () => {
    held.clear();
    firing = false;
    showScores();
  });

  function takeControls() {
    const now = performance.now();
    const seconds = Math.min(0.1, (now - lastTake) / 1000);
    lastTake = now;
    const axis = (plus, minus) =>
      plus.some((k) => held.has(k)) - minus.some((k) => held.has(k));
    const controls = {
      x: axis(["KeyD"], ["KeyA"]),
      y: axis(FORWARD, ["KeyS", "ArrowDown"]),
      turn: turned + axis(["ArrowLeft"], ["ArrowRight"]) * seconds * 2.2,
      sprint: running && FORWARD.some((key) => held.has(key)),
      duck: held.has("ShiftLeft") || held.has("ShiftRight"),
      fire: firing || clicked,
      reload,
      jump: jump || held.has("Space"),
      heal,
      select,
    };
    turned = 0;
    clicked = reload = jump = heal = false;
    select = -1;
    return controls;
  }

  // --- Network ----------------------------------------------------------

  const net = (() => {
    const SNAPSHOT_TAG = 3; // Position of `Snapshot` in the ServerMsg enum.
    /** The connection number of the player whose browser runs the match. */
    const SELF = 0;
    let inbox = [];
    let joinPending = false;
    /** How to reach the match, wherever it runs: {send, stop}. */
    let link = null;
    let hosting = null;
    let running = null;

    function deliver(bytes) {
      inbox.push(bytes);
      // Nobody reads while the tab is in the background. Old snapshots are
      // worthless, but everything else still matters.
      if (inbox.length > 60) {
        inbox = inbox.filter((b, i) => b[0] !== SNAPSHOT_TAG || i > 55);
      }
    }
    function begin() {
      inbox = [];
      joinPending = true;
      camera.reset();
      $("menu").hidden = true;
      showControls();
    }

    function invitePlayers(match) {
      hosting = new Hosting({
        invite: (text) => ($("invite-link").value = linkTo(text)),
        opened() {},
        message: (id, bytes) => match.receive(id, bytes),
        closed: (id) => match.disconnect(id),
      });
      hosting.invite().catch((error) => ($("invite-status").textContent = error.message));
    }

    /** Runs a match in this tab: "tutorial", a mission, or one that others can join. */
    function host(kind) {
      running = kind;
      const campaign = kind.mission !== undefined;
      const match = kind === "tutorial" ? Host.tutorial(randomSeed())
        : campaign ? Host.mission(kind.mission, randomSeed())
        : new Host(kind.map, kind.players, kind.minutes, randomSeed());
      if (kind !== "tutorial" && !campaign) invitePlayers(match);
      paused = false;

      // Browsers slow down timers of tabs in the background, but not those of
      // workers. The match must not stop while the host sends out invites.
      const source = "setInterval(() => postMessage(0), 1000 / 60)";
      const metronome = new Worker(URL.createObjectURL(new Blob([source])));
      let last = performance.now();
      metronome.onmessage = () => {
        const now = performance.now();
        // The story waits for the player. Other players would not.
        if (campaign && (paused || $("settings").open)) {
          last = now;
          return;
        }
        for (const [to, bytes] of match.advance((now - last) / 1000)) {
          if (to === SELF) deliver(bytes);
          else hosting?.send(to, bytes);
        }
        last = now;
      };
      link = {
        // Copied, because the bytes are a view into the same memory that the
        // match is about to allocate from.
        send: (bytes) => match.receive(SELF, bytes.slice()),
        stop() {
          metronome.terminate();
          hosting?.stop();
          hosting = null;
        },
      };
      begin();
    }

    /** Answers an invite. Resolves to the reply that the host has to open. */
    function join(invite) {
      const joining = new Joining({
        opened: begin,
        message: deliver,
        closed: () => link === joining && showMenu("Host disconnected. Match ended."),
      });
      link = joining;
      return joining.start(invite);
    }

    async function accept(reply) {
      const say = (text) => ($("invite-status").textContent = text);
      say("Connecting…");
      try {
        await hosting.accept(reply);
        say("They are in. The invite above is now for the next player.");
      } catch (error) {
        say(error.message);
        throw error;
      }
    }

    return {
      host,
      join,
      accept,
      hosting: () => hosting !== null,
      running: () => running,
      stop() {
        const old = link;
        link = null;
        running = null;
        old?.stop();
      },
      send: (bytes) => link?.send(bytes),
      receive: () => inbox.shift(),
      takeJoin() {
        if (!joinPending) return undefined;
        joinPending = false;
        return $("name").value;
      },
    };
  })();
  window.addEventListener("pagehide", () => net.stop());

  // --- HUD --------------------------------------------------------------

  let latest = null;
  const scale = (id, amount) => ($(id).style.transform = `scaleX(${clamp(amount, 0, 1)})`);
  const text = (id, value) => {
    if ($(id).textContent !== String(value)) $(id).textContent = value;
  };

  function hud(state) {
    if (!playing()) return;
    latest = state;
    owned = state.weapons.map((w) => w.owned);
    heldWeapon = state.weapons.findIndex((w) => w.held);
    $("hud").hidden = false;
    camera.update(state, state.mission === null ? $("name").value : "Ren Vale");
    if ($("objective").textContent !== state.objective) {
      text("objective", state.objective);
      $("objective").classList.remove("new");
      void $("objective").offsetWidth; // Restarts the animation.
      $("objective").classList.add("new");
    }
    if (!state.radio) note("Radio lost", true);
    else if ($("note").textContent === "Radio lost") note("");
    sound.place(state.map);
    $("hud").classList.toggle("tutorial", state.tutorial);
    $("hud").classList.toggle("campaign", state.mission !== null);
    $("hud").classList.toggle("low", state.health < 35);
    const seconds = Math.max(0, Math.ceil(state.timeLeft));
    text("time", `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`);
    text("map", state.intermission ? "until the next match" : "");
    text("health", Math.ceil(state.health));
    scale("health-bar", state.health / 100);
    scale("sprint-bar", state.sprint);
    const armed = state.control === null && !state.lowered;
    text("weapon", state.control ?? (armed ? state.weapon : ""));
    $("arms").classList.toggle("control", !armed);
    const usesAmmo = state.magazine > 0;
    text("loaded", usesAmmo ? state.loaded : "–");
    $("loaded").classList.toggle("empty", usesAmmo && state.loaded === 0);
    text("reserve", usesAmmo ? `/ ${state.reserve}` : "");
    scale("reload-bar", state.healing ?? state.reloading ?? 0);
    if ($("rounds").children.length !== state.magazine) {
      $("rounds").replaceChildren(...Array.from({ length: state.magazine }, () => document.createElement("i")));
    }
    [...$("rounds").children].forEach((round, i) => round.classList.toggle("spent", i >= state.loaded));
    text("packs", `H Med pack × ${state.medpacks}`);
    $("packs").classList.toggle("none", state.medpacks === 0);
    if ($("slots").children.length !== state.weapons.length) {
      $("slots").replaceChildren(...state.weapons.map((w, i) => {
        const item = document.createElement("li");
        item.textContent = `${i + 1} ${w.name}`;
        return item;
      }));
    }
    state.weapons.forEach((w, i) => {
      $("slots").children[i].className = `${w.owned ? "owned" : ""} ${w.held ? "held" : ""}`;
    });
    sound.heartbeat(state.respawn === null && !state.intermission ? state.health : 100);
    showScores();
  }

  /** Shows a word under the objective, for a moment or until it is replaced. */
  let noteTimer = null;
  function note(words, stay = false) {
    text("note", words);
    clearTimeout(noteTimer);
    if (words && !stay) noteTimer = setTimeout(() => text("note", ""), 2500);
  }

  // The radar turns with the player: ahead is always up.
  const radar = (() => {
    const TILE = 16; // Pixels.
    const canvas2d = $("radar").getContext("2d");
    const walls = document.createElement("canvas");
    function map(columns, tiles) {
      walls.width = columns * TILE;
      walls.height = (tiles.length / columns) * TILE;
      const c = walls.getContext("2d");
      const colors = ["#45575c", "#0d1417", "#8a7a4c"]; // Floor, wall, crate.
      tiles.forEach((tile, i) => {
        c.fillStyle = colors[tile];
        c.fillRect((i % columns) * TILE, Math.floor(i / columns) * TILE, TILE, TILE);
      });
    }
    function draw(x, z, yaw, blips) {
      const size = $("radar").width;
      const c = canvas2d;
      c.setTransform(1, 0, 0, 1, 0, 0);
      c.fillStyle = "#0d1417";
      c.fillRect(0, 0, size, size);
      c.translate(size / 2, size / 2);
      c.rotate(yaw);
      c.drawImage(walls, -x * TILE, -z * TILE);
      for (let i = 0; i < blips.length; i += 4) {
        let [dx, dz] = [(blips[i] - x) * TILE, (blips[i + 1] - z) * TILE];
        // Those out of range stay visible at the rim.
        const fit = Math.min(1, (size / 2 - 12) / Math.max(1, Math.hypot(dx, dz)));
        c.globalAlpha = blips[i + 2];
        const kind = blips[i + 3]; // 0 enemy, 1 friend, 2 goal.
        c.fillStyle = c.strokeStyle = ["#ff4a3a", "#6fe0c0", "#ffb347"][kind];
        c.lineWidth = 4;
        c.beginPath();
        c.arc(dx * fit, dz * fit, kind === 2 ? 11 : 8, 0, 7);
        if (kind === 2) c.stroke();
        else c.fill();
      }
      c.globalAlpha = 1;
      c.rotate(-yaw);
      c.fillStyle = "#fff";
      c.beginPath();
      c.moveTo(0, -11);
      c.lineTo(8, 9);
      c.lineTo(0, 4);
      c.lineTo(-8, 9);
      c.fill();
    }
    return { map, draw };
  })();

  function showScores() {
    const over = latest?.intermission ?? false;
    const show = playing() && latest !== null && (over || (held.has("Tab") && !latest.tutorial && latest.mission === null));
    $("scores").hidden = !show;
    if (!show) return;
    const winner = latest.players[0];
    text("scores-title", over ? (winner.me ? "Victory" : `Defeat · ${winner.name} won`) : "Scores");
    $("score-rows").replaceChildren(...latest.players.map((p) => {
      const row = document.createElement("tr");
      row.className = `${p.me ? "me" : ""} ${p.bot ? "bot" : ""}`;
      row.append(...[p.name, p.kills, p.deaths].map((value) => {
        const cell = document.createElement("td");
        cell.textContent = value;
        return cell;
      }));
      return row;
    }));
  }

  function announce(message, stay = false) {
    const element = $("announcement");
    element.textContent = message;
    element.classList.remove("show", "stay");
    void element.offsetWidth; // Restarts the animation.
    element.classList.add(stay ? "stay" : "show");
  }

  function feed(killer, weapon, victim, mine) {
    const item = document.createElement("li");
    item.textContent = `${killer} · ${weapon} · ${victim}`;
    item.classList.toggle("mine", mine);
    item.addEventListener("animationend", () => item.remove());
    $("feed").append(item);
    while ($("feed").children.length > 5) $("feed").firstChild.remove();
  }

  // --- Sound ------------------------------------------------------------
  // All synthesised, so there are no files to load.

  const sound = (() => {
    let context = null;
    let output = null;
    let noise = null;
    let nextBeat = 0;
    let echo = null;
    let room = null;
    let air = [];

    /** Changes the echo and the background noise to those of a map. */
    function place(map) {
      if (room === map || context?.state !== "running") return;
      room = map;
      const indoor = !["Garden", "Rooftops", "River gates"].includes(map);
      const seconds = indoor ? 1.5 : 0.9;
      const tail = context.createBuffer(2, context.sampleRate * seconds, context.sampleRate);
      for (let side = 0; side < 2; side++) {
        const samples = tail.getChannelData(side);
        let smooth = 0;
        for (let i = 0; i < samples.length; i++) {
          const t = i / samples.length;
          // High notes die first, and outdoors little comes back at all.
          smooth += (Math.random() * 2 - 1 - smooth) * (0.7 - 0.6 * t);
          samples[i] = smooth * (1 - t) ** 3 * (indoor ? 1 : 0.45);
        }
      }
      echo.buffer = tail;
      for (const node of air) node.stop();
      const wind = new AudioBufferSourceNode(context, { buffer: noise, loop: true, playbackRate: 0.5 });
      const filter = new BiquadFilterNode(context, { type: "lowpass", frequency: indoor ? 140 : 420, Q: 0.6 });
      const gusts = new OscillatorNode(context, { frequency: 0.11 });
      const loudness = new GainNode(context, { gain: indoor ? 0.09 : 0.05 });
      gusts.connect(new GainNode(context, { gain: indoor ? 0.01 : 0.03 })).connect(loudness.gain);
      wind.connect(filter).connect(loudness).connect(output);
      air = [wind, gusts];
      if (indoor) {
        // Lamps on a tired generator.
        const hum = new OscillatorNode(context, { type: "triangle", frequency: 50 });
        hum.connect(new GainNode(context, { gain: 0.012 })).connect(output);
        air.push(hum);
      }
      for (const node of air) node.start();
    }

    function unlock() {
      if (context) return void context.resume();
      context = new AudioContext();
      output = new GainNode(context);
      const press = new DynamicsCompressorNode(context, { threshold: -14, ratio: 6 });
      output.connect(press);
      echo = new ConvolverNode(context);
      output.connect(new GainNode(context, { gain: 0.5 })).connect(echo).connect(press);
      press.connect(new GainNode(context, { gain: 0.7 })).connect(context.destination);
      noise = context.createBuffer(1, context.sampleRate, context.sampleRate);
      const samples = noise.getChannelData(0);
      for (let i = 0; i < samples.length; i++) samples[i] = Math.random() * 2 - 1;
    }

    // Volume envelope: jumps to `peak`, dies away over `length` seconds.
    function envelope(to, at, peak, length, attack = 0.002) {
      const gain = new GainNode(context, { gain: 0 });
      gain.gain.setValueAtTime(0.0001, at);
      gain.gain.exponentialRampToValueAtTime(peak, at + attack);
      gain.gain.exponentialRampToValueAtTime(0.0001, at + attack + length);
      gain.connect(to);
      return gain;
    }
    function hiss(to, delay, peak, length, type, from, until = from, q = 0.8) {
      const at = context.currentTime + delay;
      const source = new AudioBufferSourceNode(context, { buffer: noise, loop: true });
      const filter = new BiquadFilterNode(context, { type, frequency: from, Q: q });
      filter.frequency.setValueAtTime(from, at);
      filter.frequency.exponentialRampToValueAtTime(until, at + length);
      source.connect(filter).connect(envelope(to, at, peak, length));
      source.start(at, Math.random() * 0.9);
      source.stop(at + length + 0.05);
    }
    function tone(to, delay, peak, length, type, from, until = from, attack = 0.004) {
      const at = context.currentTime + delay;
      const source = new OscillatorNode(context, { type, frequency: from });
      source.frequency.setValueAtTime(from, at);
      source.frequency.exponentialRampToValueAtTime(until, at + length);
      source.connect(envelope(to, at, peak, length, attack));
      source.start(at);
      source.stop(at + length + attack + 0.05);
    }
    // A voice: a buzz shaped by two resonances of the mouth.
    function voice(to, delay, peak, length, from, until, formants) {
      for (const frequency of formants) {
        const mouth = new BiquadFilterNode(context, { type: "bandpass", frequency, Q: 5 });
        mouth.connect(to);
        tone(mouth, delay, peak * 2.2, length, "sawtooth", from, until, 0.02);
      }
    }

    const vary = (value) => value * (0.93 + Math.random() * 0.14);
    const effects = {
      pistol(to) {
        hiss(to, 0, 1.1, 0.16, "lowpass", vary(5200), 500);
        tone(to, 0, 0.9, 0.12, "triangle", vary(210), 50);
      },
      shotgun(to) {
        hiss(to, 0, 1.6, 0.42, "lowpass", vary(3600), 160);
        tone(to, 0, 1.3, 0.25, "triangle", vary(130), 32);
        hiss(to, 0.42, 0.25, 0.05, "bandpass", 1900);
        hiss(to, 0.55, 0.3, 0.05, "bandpass", 1300);
      },
      rifle(to) {
        hiss(to, 0, 1.0, 0.11, "lowpass", vary(7000), 900);
        tone(to, 0, 0.8, 0.07, "square", vary(170), 60);
      },
      distant(to) {
        hiss(to, 0.5, 3.2, 1.8, "lowpass", vary(150), 45);
        tone(to, 0.5, 2.2, 0.9, "sine", vary(48), 24);
      },
      swing: (to) => hiss(to, 0, 0.45, 0.2, "bandpass", vary(700), 2300, 2),
      impact: (to) => hiss(to, 0.02, 0.5, 0.07, "bandpass", vary(2600), 900, 1.5),
      whizz: (to) => hiss(to, 0, 0.7, 0.16, "bandpass", 5200, 1500, 6),
      click: (to) => hiss(to, 0, 0.5, 0.025, "bandpass", 3200, 3200, 3),
      reload(to) {
        hiss(to, 0.1, 0.4, 0.04, "bandpass", 1500, 1500, 3);
        hiss(to, 0.7, 0.45, 0.05, "bandpass", 1100, 1100, 3);
        hiss(to, 1.05, 0.5, 0.04, "bandpass", 2400, 2400, 3);
      },
      hurt: (to) => voice(to, 0, 0.9, 0.3, vary(190), 115, [650, 1150]),
      yelp: (to) => voice(to, 0, 0.9, 0.2, vary(280), 180, [750, 1400]),
      fall(to) {
        voice(to, 0, 0.8, 0.6, vary(170), 70, [550, 950]);
        tone(to, 0.55, 1.0, 0.16, "sine", 90, 40);
        hiss(to, 0.55, 0.4, 0.14, "lowpass", 700, 200);
      },
      chuckle(to) {
        for (let i = 0; i < 3; i++) {
          voice(to, 0.25 + i * 0.13, 0.45, 0.09, vary(165 - i * 12), 120, [600, 1000]);
        }
      },
      gate(to) {
        hiss(to, 0, 0.8, 0.9, "lowpass", 240, 120);
        for (const [i, note] of [294, 440, 587].entries()) {
          tone(to, 0.25 + i * 0.16, 0.5, 1.4, "sine", note, note, 0.02);
        }
      },
      shutter(to) {
        for (let i = 0; i < 9; i++) hiss(to, i * 0.07, 0.5, 0.06, "bandpass", vary(1500 - i * 60), 700, 2);
        tone(to, 0.68, 0.9, 0.16, "sine", 95, 45);
        hiss(to, 0.68, 0.6, 0.12, "lowpass", 1400, 300);
      },
      ring(to) {
        for (const at of [0, 0.5]) {
          for (let i = 0; i < 8; i++) tone(to, at + i * 0.045, 0.28, 0.07, "triangle", i % 2 ? 1180 : 1420);
        }
      },
      bell(to) {
        for (let i = 0; i < 14; i++) tone(to, i * 0.1, 0.4, 0.09, "square", i % 2 ? 880 : 905);
      },
      press(to) {
        tone(to, 0, 1.6, 0.3, "sine", 72, 38);
        hiss(to, 0, 1.0, 0.22, "lowpass", 900, 180);
        hiss(to, 0.35, 0.9, 0.6, "highpass", 2600, 4200);
      },
      engine(to) {
        for (let i = 0; i < 6; i++) tone(to, i * 0.17, 0.5, 0.15, "sawtooth", vary(46), 40, 0.03);
        hiss(to, 0, 0.35, 1.0, "lowpass", 240, 200);
      },
      clatter(to) {
        for (const [at, note] of [[0, 900], [0.11, 640], [0.19, 1150], [0.33, 700]]) {
          hiss(to, at, 0.7, 0.05, "bandpass", vary(note * 2), note, 4);
          tone(to, at, 0.25, 0.09, "triangle", vary(note), note * 0.8);
        }
      },
      switch(to) {
        for (let i = 0; i < 7; i++) hiss(to, i * 0.09, 0.6, 0.03, "bandpass", vary(1900), 1500, 3);
      },
      tram(to) {
        for (const at of [0, 0.42]) {
          tone(to, at, 0.45, 1.3, "sine", 1046, 1040);
          tone(to, at, 0.2, 0.8, "sine", 2637, 2630);
        }
      },
      heart(to) {
        tone(to, 0, 0.9, 0.12, "sine", 62, 42);
        tone(to, 0.19, 0.7, 0.12, "sine", 55, 40);
      },
      static(to) {
        hiss(to, 0, 0.6, 0.9, "bandpass", 2600, 900, 0.5);
        hiss(to, 0.35, 0.5, 0.25, "highpass", 3800, 5200);
      },
      lift: (to) => {
        hiss(to, 0, 0.5, 0.03, "bandpass", 2100, 2100, 3);
        hiss(to, 0.12, 0.12, 1.2, "bandpass", 1500, 1300, 0.6);
      },
      wheels(to) {
        for (const at of [0, 0.11, 0.31, 0.42]) {
          hiss(to, at, 0.5, 0.05, "bandpass", vary(950), 600, 3);
          tone(to, at, 0.18, 0.12, "triangle", vary(410), 380);
        }
      },
      taps(to) {
        for (const at of [0, 0.19]) {
          hiss(to, at, 0.7, 0.03, "bandpass", 1700, 1300, 3);
          tone(to, at, 0.5, 0.05, "sine", 210, 140);
        }
      },
      hum(to) {
        tone(to, 0, 0.55, 0.9, "sine", 294, 294, 0.5);
        tone(to, 0, 0.3, 0.9, "sine", 441, 441, 0.5);
      },
      pickup(to) {
        tone(to, 0, 0.25, 0.09, "square", 520);
        tone(to, 0.08, 0.25, 0.14, "square", 780);
      },
      bump(to) {
        tone(to, 0, 1.0, 0.12, "sine", vary(120), 45);
        voice(to, 0.05, 0.4, 0.12, 150, 110, [450, 800]);
      },
      inject(to) {
        tone(to, 0, 0.05, 0.14, "square", 900, 500);
        hiss(to, 0.06, 0.5, 0.35, "highpass", 3200, 5200);
      },
      sigh: (to) => hiss(to, 0, 0.9, 0.3, "bandpass", 900, 420),
      jump: (to) => voice(to, 0, 0.3, 0.1, vary(150), 210, [500, 1000]),
      land(to) {
        tone(to, 0, 0.8, 0.1, "sine", vary(100), 45);
        hiss(to, 0, 0.4, 0.09, "lowpass", vary(900), 250);
      },
      "step-concrete": (to) => hiss(to, 0, 0.4, 0.06, "lowpass", vary(1100), 300),
      "step-grass"(to) {
        hiss(to, 0, 0.22, 0.13, "highpass", vary(2800), 4200);
      },
      "step-metal"(to) {
        hiss(to, 0, 0.3, 0.04, "bandpass", vary(1800));
        tone(to, 0, 0.16, 0.3, "triangle", vary(620));
        tone(to, 0, 0.1, 0.24, "sine", vary(1430));
      },
      "step-water": (to) => hiss(to, 0, 0.6, 0.24, "bandpass", vary(450), 1600, 1.2),
    };

    return {
      unlock,
      place,
      play(name, left, ahead, volume) {
        if (context?.state !== "running") return;
        const gain = new GainNode(context, { gain: volume });
        // The default listener looks along -z with +x to the right.
        const panner = new PannerNode(context, {
          panningModel: "HRTF",
          distanceModel: "inverse",
          refDistance: 2.5,
          rolloffFactor: 1.1,
          positionX: -left,
          positionZ: -ahead,
        });
        // Something exactly at the ears has no direction to pan to.
        gain.connect(Math.hypot(left, ahead) < 0.2 ? output : panner);
        panner.connect(output);
        effects[name](gain);
      },
      heartbeat(health) {
        if (context?.state !== "running" || health >= 35 || context.currentTime < nextBeat) return;
        nextBeat = context.currentTime + 0.55 + health * 0.012;
        tone(output, 0, 0.7, 0.1, "sine", 62, 42);
        tone(output, 0.17, 0.5, 0.1, "sine", 55, 40);
      },
    };
  })();

  return {
    takeControls,
    takeJoin: net.takeJoin,
    look: () => (debug("look") === null ? look : seededLook(Number(debug("look")) >>> 0)),
    designing: designer.open,
    send: net.send,
    receive: net.receive,
    refused: showMenu,
    finished,
    hud,
    feed,
    announce,
    say: (speaker, line, seconds) => camera.say(speaker, line, seconds),
    checkpoint: () => note("Checkpoint"),
    radarMap: radar.map,
    radar: radar.draw,
    sound(name, left, ahead, volume) {
      sound.play(name, left, ahead, volume);
      camera.heard(name, left, ahead);
    },
    pose: () => debug("pose") ?? undefined,
    ready() {
      Host = game.Host;
      designer.build();
      prepareMenu();
      document.body.dataset.ready = "true";
    },
    failed(error) {
      console.error(error);
      $("join").textContent = "Cannot start";
      $("problem").textContent = `The game could not start: ${error}`;
    },
    passOn,
    prepareMenu,
  };
})();

// --- Start --------------------------------------------------------------

function loadScript(source) {
  return new Promise((resolve, reject) => {
    const script = document.createElement("script");
    script.src = source;
    script.onload = resolve;
    script.onerror = () => reject(new Error(`${source} is missing`));
    document.head.append(script);
  });
}

/** Loads the game. build.sh explains why it does not come as a .wasm file. */
async function loadGame() {
  await Promise.all([loadScript("client.js"), loadScript("client.wasm.js")]);
  const packed = Uint8Array.from(atob(window.clientWasm), (c) => c.charCodeAt(0));
  delete window.clientWasm;
  const unpacked = new Blob([packed]).stream().pipeThrough(new DecompressionStream("gzip"));
  const module_or_path = await new Response(unpacked).arrayBuffer();
  game = wasm_bindgen; // Defined by client.js.
  await game({ module_or_path });
}

(function start() {
  const text = location.hash.slice(1);
  let reply = false;
  try {
    if (text) ({ reply } = decode(text));
    if (text && !reply) invited = text;
  } catch (error) {
    document.getElementById("problem").textContent = error.message;
  }
  if (reply) return window.shell.passOn(text);
  window.shell.prepareMenu();
  loadGame().catch((error) => {
    // Winit leaves main() by throwing; that one is not a failure.
    if (!String(error).includes("Using exceptions for control flow")) window.shell.failed(error);
  });
})();
// Opening another link in this tab only changes the part after #.
window.addEventListener("hashchange", () => location.reload());
