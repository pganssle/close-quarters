// Everything around the 3D view: menu, HUD, input, sound and connections.
// crates/client/src/shell.rs lists what the game calls on `window.shell`.

import { fromCode, toCode } from "./avatar.js";
import { Feed, slug } from "./feed.js";
import { decode } from "./link.js";
import { Hosting, Joining } from "./peers.js";
import { Resolution, Touch } from "./touch.js";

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
  $("rename").addEventListener("click", () => {
    const old = $("name").value;
    while ($("name").value === old) $("name").value = randomName();
  });
  $("sensitivity").value = saved.get("sensitivity", 1);
  $("sensitivity").addEventListener("input", (e) => saved.set("sensitivity", e.target.value));
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  for (const [key, standard] of [["captions", true], ["headphones", true], ["interference", !calm], ["connection", false]]) {
    const box = $(`${key}-on`);
    box.checked = saved.get(key, String(standard)) === "true";
    box.addEventListener("change", () => saved.set(key, String(box.checked)));
  }
  const camera = new Feed($, (key) => $(`${key}-on`).checked);
  for (const button of document.querySelectorAll(".open-settings")) {
    button.addEventListener("click", () => $("settings").showModal());
  }
  $("open-credits").addEventListener("click", () => $("credits").showModal());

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
    // Enter in the name field submits even what is hidden.
    if ($("join").disabled || $("lobby").hidden) return;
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
    sound.hush();
    if (document.pointerLockElement) document.exitPointerLock();
    letGo();
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    // An invite works once, so what is left is to start a game of one's own.
    invited = null;
    history.replaceState(null, "", location.pathname + location.search);
    prepareMenu();
    $("menu").hidden = false;
    for (const id of ["hud", "scores", "invite"]) $(id).hidden = true;
    $("problem").textContent = problem;
  }

  /** Switches between the kinds of game and what multiplayer offers. */
  function showLobby(open) {
    $("lobby").hidden = !open;
    $("modes").hidden = open;
  }
  $("multiplayer").addEventListener("click", () => {
    $("problem").textContent = "";
    showLobby(true);
  });
  // Going back from an invite declines it.
  $("lobby-back").addEventListener("click", () => showMenu(""));

  function prepareMenu() {
    showLobby(invited !== null);
    $("match-options").hidden = invited !== null;
    $("paste-invite").hidden = invited !== null;
    $("wake").disabled = Host === null;
    $("multiplayer").disabled = Host === null;
    $("campaign").disabled = Host === null;
    if (Host !== null) listMissions();
    $("reply-link").hidden = true;
    $("join").disabled = Host === null || invited !== null;
    $("join").textContent = Host === null ? "Loading…" : "Start a game";
    if (invited === null) {
      $("intro").textContent = "Get our wounded soldiers home.";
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
  /** Whether the player uses a touch screen. Follows what they do. */
  let touching = false;
  /** Whether the thumbs are in control, on a screen without a mouse. */
  let thumbs = false;
  const inControl = () => thumbs || document.pointerLockElement === canvas;
  function capture() {
    if (touching) return takeOver();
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
    const free = playing() && !inControl();
    $("touch").hidden = !playing() || !thumbs;
    $("unlocked").hidden = !free;
    $("invite").hidden = !free || !net.hosting();
    const match = net.running() === null ? "Leave match" : "End match";
    const story = net.running() === "tutorial" || net.running()?.mission !== undefined;
    $("leave").textContent = story ? "Main menu" : match;
  }

  // Phones and tablets
  let ducking = false;
  let scoring = false;
  const touch = new Touch({
    stick: $("stick"),
    look: $("look"),
    fire: $("touch-fire"),
    buttons: document.querySelectorAll("#touch [data-press]"),
    turn: (pixels) => (turned -= pixels * 0.0065 * Number($("sensitivity").value)),
    press(name) {
      if (name === "fire") clicked = true;
      if (name === "reload") reload = true;
      if (name === "jump") jump = true;
      if (name === "heal") heal = true;
      if (name === "duck") duck(!ducking);
      if (name === "weapon") changeWeapon(1);
      if (name === "menu") letGo();
      // Standing up is part of jumping and running.
      if (name === "jump") duck(false);
    },
  });
  function duck(down) {
    ducking = down;
    $("touch-duck").setAttribute("aria-pressed", down);
  }
  const upright = matchMedia("(orientation: portrait)");
  let awake = null;
  function takeOver() {
    sound.unlock();
    thumbs = true;
    paused = upright.matches;
    showControls();
    // Not every phone can do these, and the game works without them.
    const whole = document.documentElement.requestFullscreen?.({ navigationUI: "hide" });
    whole?.then(() => screen.orientation.lock("landscape")).catch(() => {});
    navigator.wakeLock?.request("screen").then((lock) => (awake = lock), () => {});
  }
  function letGo() {
    if (!touching) return;
    thumbs = false;
    paused = true;
    scoring = false;
    duck(false);
    touch.release();
    awake?.release().catch(() => {});
    awake = null;
    showControls();
  }
  function showHelp(which) {
    for (const kind of ["keys", "touch"]) {
      const shown = kind === which;
      $(`${kind}-help`).hidden = !shown;
      $(`${kind}-tab`).setAttribute("aria-selected", shown);
      $(`${kind}-tab`).tabIndex = shown ? 0 : -1;
    }
  }
  for (const [kind, other] of [["keys", "touch"], ["touch", "keys"]]) {
    $(`${kind}-tab`).addEventListener("click", () => showHelp(kind));
    $(`${kind}-tab`).addEventListener("keydown", (event) => {
      if (!/^Arrow(Left|Right)$/.test(event.code)) return;
      showHelp(other);
      $(`${other}-tab`).focus();
    });
  }
  function useTouch(on) {
    touching = on;
    document.documentElement.classList.toggle("touching", on);
    $("take").textContent = on ? "Tap to take control" : "Click to take control";
    showHelp(on ? "touch" : "keys");
  }
  useTouch(matchMedia("(pointer: coarse)").matches);
  // Some phones claim to have a mouse, and some laptops have both.
  document.addEventListener("pointerdown", (event) => {
    const on = event.pointerType === "touch";
    if (on !== touching && !inControl()) useTouch(on);
  }, { capture: true });
  upright.addEventListener("change", () => {
    touch.release();
    if (thumbs) paused = upright.matches;
  });
  document.addEventListener("visibilitychange", () => {
    if (!touching || !document.hidden) return;
    if (playing()) letGo();
    sound.suspend();
  });
  $("clock").addEventListener("click", () => {
    scoring = !scoring;
    showScores();
  });
  /** Known once the game has settled on the size of its picture. */
  let resolution = null;
  let drawn = 0;
  function applyResolution() {
    // The canvas gets fewer pixels, and the browser stretches them.
    const { share } = resolution;
    $("picture").style.width = $("picture").style.height = `${share * 100}%`;
    $("picture").style.transform = `scale(${1 / share})`;
  }
  function adjustResolution(seconds) {
    if (resolution === null) {
      if (++drawn < 20) return;
      resolution = new Resolution(canvas.width / canvas.clientWidth);
      applyResolution();
    } else if (thumbs && resolution.frame(seconds)) applyResolution();
  }

  document.addEventListener("mousemove", (event) => {
    if (document.pointerLockElement === canvas) {
      turned -= event.movementX * 0.0022 * Number($("sensitivity").value);
    }
  });
  document.addEventListener("mousedown", (event) => {
    if (!playing() || event.target.closest(".panel, button")) return;
    if (!inControl()) return capture();
    // Browsers imitate a mouse after a tap.
    if (touching) return;
    if (event.button === 0) firing = clicked = true;
  });
  document.addEventListener("mouseup", (event) => {
    if (event.button === 0) firing = false;
  });
  document.addEventListener("contextmenu", (event) => {
    if (playing() && !event.target.closest(".panel")) event.preventDefault();
  });
  document.addEventListener("wheel", (event) => {
    if (playing() && event.deltaY !== 0) changeWeapon(event.deltaY > 0 ? 1 : 3);
  });
  function changeWeapon(step) {
    for (let i = 1, at = heldWeapon; i < 4; i++) {
      at = (at + step) % 4;
      if (owned[at]) {
        select = heldWeapon = at;
        break;
      }
    }
  }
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
    if (touching) adjustResolution((now - lastTake) / 1000);
    lastTake = now;
    const axis = (plus, minus) =>
      plus.some((k) => held.has(k)) - minus.some((k) => held.has(k));
    const controls = {
      x: axis(["KeyD"], ["KeyA"]) + touch.walk.x,
      y: axis(FORWARD, ["KeyS", "ArrowDown"]) + touch.walk.y,
      turn: turned + axis(["ArrowLeft"], ["ArrowRight"]) * seconds * 2.2,
      sprint: touch.walk.sprint || (running && FORWARD.some((key) => held.has(key))),
      duck: ducking || held.has("ShiftLeft") || held.has("ShiftRight"),
      fire: firing || clicked || touch.firing,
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
        for (const [to, bytes, vital] of match.advance((now - last) / 1000)) {
          if (to === SELF) deliver(bytes);
          else hosting?.send(to, bytes, vital);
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
      send: (bytes, vital) => link?.send(bytes, vital),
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
    if (state.respawn !== null) sound.hush();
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
    text("touch-heal", `Heal × ${state.medpacks}`);
    $("touch-heal").disabled = state.medpacks === 0;
    text("touch-fire", armed ? "Fire" : "Use");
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
    showConnection(state);
    sound.heartbeat(state.respawn === null && !state.intermission ? state.health : 100);
    showScores();
  }

  /** For how many updates in a row the game has been slow. */
  let [slowLink, slowPicture] = [0, 0];
  /** Tells a slow connection from a slow computer. */
  function showConnection({ delay, frameTime, tutorial, mission }) {
    const LONG = 60; // Updates, about three seconds.
    const away = !net.hosting() && !tutorial && mission === null;
    slowLink = away && delay > 0.15 ? slowLink + 1 : 0;
    slowPicture = frameTime > 1 / 24 ? slowPicture + 1 : 0;
    const parts = [];
    if (slowLink > LONG) parts.push("Slow connection");
    if (slowPicture > LONG) parts.push("Slow graphics");
    if (parts.length > 0 || $("connection-on").checked) {
      if (away && delay !== null) parts.push(`${Math.round(delay * 1000)} ms`);
      parts.push(`${Math.round(1 / frameTime)} fps`);
    }
    text("connection", tutorial ? "" : parts.join(" · "));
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
        const kind = blips[i + 3]; // 0 enemy, 1 friend, 2 goal, 3 ammunition.
        c.fillStyle = c.strokeStyle = ["#ff4a3a", "#6fe0c0", "#ffb347", "#f1ead0"][kind];
        c.lineWidth = 4;
        c.beginPath();
        if (kind === 3) c.rect(dx * fit - 4, dz * fit - 4, 8, 8);
        else c.arc(dx * fit, dz * fit, kind === 2 ? 11 : 8, 0, 7);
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
    const show = playing() && latest !== null && (over || ((scoring || held.has("Tab")) && !latest.tutorial && latest.mission === null));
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
  // Mostly recordings, which build.sh puts in sounds.js. Tones and small noises
  // are synthesised.

  const sound = (() => {
    let context = null;
    let output = null;
    let noise = null;
    let direct = null;
    let clips = null;
    /** The campaign's lines by slug, decoded when they are spoken. */
    let speech = null;
    let speaking = null;
    /** Which take of each recording was played last. */
    const takes = new Map();
    let nextBeat = 0;
    let echo = null;
    let wet = null;
    let room = null;
    let air = [];

    /** Changes the echo and the background noise to those of a map. */
    function place(map) {
      if (room === map || !clips || context?.state !== "running") return;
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
      const [buffer] = clips[indoor ? "room-loop" : "wind-loop"];
      // The recording has a quarter of a second to spare on both sides.
      const loop = { loop: true, loopStart: 0.25, loopEnd: buffer.duration - 0.25 };
      const bed = new AudioBufferSourceNode(context, { buffer, ...loop });
      const gusts = new OscillatorNode(context, { frequency: 0.11 });
      const loudness = new GainNode(context, { gain: indoor ? 0.12 : 0.16 });
      gusts.connect(new GainNode(context, { gain: indoor ? 0.01 : 0.07 })).connect(loudness.gain);
      bed.connect(loudness).connect(direct);
      wet.gain.value = indoor ? 0.35 : 0.12;
      air = [bed, gusts];
      for (const node of air) node.start();
    }

    function suspend() {
      context?.suspend();
    }
    function unlock() {
      if (context) return void context.resume();
      context = new AudioContext();
      output = new GainNode(context);
      // Only there to catch peaks when a lot happens at once.
      const limit = { threshold: -3, knee: 2, ratio: 20, attack: 0.002, release: 0.12 };
      const press = new DynamicsCompressorNode(context, limit);
      direct = new GainNode(context);
      direct.connect(press);
      output.connect(direct);
      echo = new ConvolverNode(context);
      wet = new GainNode(context, { gain: 0 });
      output.connect(echo).connect(wet).connect(press);
      press.connect(new GainNode(context, { gain: 0.8 })).connect(context.destination);
      load();
      noise = context.createBuffer(1, context.sampleRate, context.sampleRate);
      const samples = noise.getChannelData(0);
      for (let i = 0; i < samples.length; i++) samples[i] = Math.random() * 2 - 1;
    }

    function decodeClip(text) {
      return context.decodeAudioData(Uint8Array.from(atob(text), (c) => c.charCodeAt(0)).buffer);
    }

    async function load() {
      await Promise.all([loadScript("sounds.js"), loadScript("speech.js")]);
      speech = window.speech;
      delete window.speech;
      const decoded = {};
      await Promise.all(
        Object.entries(window.sounds).map(async ([name, takes]) => {
          decoded[name] = await Promise.all(takes.map(decodeClip));
        }),
      );
      delete window.sounds;
      clips = decoded;
    }

    /** Plays any take of a recording but the last one. */
    function clip(to, name, volume = 1, { delay = 0, speed = 1, below = 0 } = {}) {
      const all = clips[name];
      let take = Math.floor(Math.random() * all.length);
      if (take === takes.get(name)) take = (take + 1) % all.length;
      takes.set(name, take);
      const playbackRate = speed * (0.96 + Math.random() * 0.08);
      const source = new AudioBufferSourceNode(context, { buffer: all[take], playbackRate });
      const gain = new GainNode(context, { gain: volume });
      source.connect(gain);
      if (below) {
        gain.connect(new BiquadFilterNode(context, { type: "lowpass", frequency: below })).connect(to);
      } else {
        gain.connect(to);
      }
      source.start(context.currentTime + delay);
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
    const vary = (value) => value * (0.93 + Math.random() * 0.14);
    const effects = {
      pistol: (to) => clip(to, "pistol", 0.9),
      rifle: (to) => clip(to, "rifle", 0.95),
      shotgun(to) {
        clip(to, "shotgun", 1.1);
        clip(to, "pump", 0.22, { delay: 0.45 });
      },
      distant: (to) => clip(to, "thunder", 0.99, { delay: 0.5, below: 420 }),
      swing: (to) => hiss(to, 0, 0.45, 0.2, "bandpass", vary(700), 2300, 2),
      impact: (to) => clip(to, "impact", 0.31),
      whizz: (to) => hiss(to, 0, 0.7, 0.16, "bandpass", 5200, 1500, 6),
      click: (to) => clip(to, "click", 0.25),
      reload: (to) => clip(to, "reload", 0.31),
      hurt: (to, who) => clip(to, `hurt-${who}`, 0.5),
      yelp: (to, who) => clip(to, `yelp-${who}`, 0.5),
      fall(to, who) {
        clip(to, `fall-${who}`, 0.5);
        clip(to, "body", 0.56, { delay: 0.6, speed: 0.8 });
        clip(to, "gear", 0.19, { delay: 0.68 });
      },
      chuckle: (to, who) => clip(to, `chuckle-${who}`, 0.25, { delay: 0.35 }),
      gate(to) {
        clip(to, "slam", 0.62, { speed: 0.7 });
        clip(to, "gate", 0.43, { delay: 0.05 });
      },
      shutter(to) {
        for (let i = 0; i < 5; i++) clip(to, "clank", 0.12, { delay: i * 0.13, speed: 1.3 });
        clip(to, "slam", 0.62, { delay: 0.68 });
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
        clip(to, "slam", 0.62, { speed: 0.6 });
        clip(to, "steam", 0.19, { delay: 0.35 });
      },
      engine(to) {
        for (let i = 0; i < 6; i++) tone(to, i * 0.17, 0.5, 0.15, "sawtooth", vary(46), 40, 0.03);
        hiss(to, 0, 0.35, 1.0, "lowpass", 240, 200);
      },
      clatter(to) {
        for (const at of [0, 0.14, 0.33]) clip(to, "metal", 0.37, { delay: at, speed: 1.2 });
      },
      switch: (to) => clip(to, "click", 0.43, { speed: 0.8 }),
      tram(to) {
        for (const at of [0, 0.42]) {
          tone(to, at, 0.2, 1.3, "sine", 1046, 1040);
          tone(to, at, 0.08, 0.8, "sine", 2637, 2630);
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
      lift: (to) => clip(to, "handset", 0.31),
      wheels(to) {
        for (const at of [0, 0.11, 0.31, 0.42]) clip(to, "clank", 0.15, { delay: at, speed: 1.4 });
      },
      taps(to) {
        for (const at of [0, 0.19]) {
          hiss(to, at, 0.7, 0.03, "bandpass", 1700, 1300, 3);
          tone(to, at, 0.5, 0.05, "sine", 210, 140);
        }
      },
      hum(to) {
        tone(to, 0, 0.2, 0.9, "sine", 294, 294, 0.5);
        tone(to, 0, 0.1, 0.9, "sine", 441, 441, 0.5);
      },
      pickup(to) {
        clip(to, "gear", 0.37);
        clip(to, "click", 0.19, { delay: 0.12 });
      },
      bump(to, who) {
        clip(to, "body", 0.37);
        clip(to, `jump-${who}`, 0.15, { delay: 0.04 });
      },
      inject(to) {
        clip(to, "click", 0.25);
        clip(to, "air", 0.22, { delay: 0.08 });
      },
      sigh: (to) => clip(to, "sigh", 0.31),
      jump: (to, who) => clip(to, `jump-${who}`, 0.19),
      land(to) {
        clip(to, "body", 0.31, { speed: 0.8 });
        clip(to, "step-concrete", 0.31);
      },
      "step-concrete": (to) => clip(to, "step-concrete", 0.28),
      "step-grass": (to) => clip(to, "step-grass", 0.25),
      "step-metal": (to) => clip(to, "step-metal", 0.31),
      "step-water": (to) => clip(to, "step-water", 0.25),
    };

    /** Where to connect something that is heard from a place. */
    function from(left, ahead, rolloffFactor) {
      // Something exactly at the ears has no direction to pan to.
      if (Math.hypot(left, ahead) < 0.2) return output;
      // The default listener looks along -z with +x to the right.
      const panner = new PannerNode(context, {
        // Made for headphones: speakers turn it into a hollow sound.
        panningModel: $("headphones-on").checked ? "HRTF" : "equalpower",
        distanceModel: "inverse",
        refDistance: 2.5,
        rolloffFactor,
        positionX: -left,
        positionZ: -ahead,
      });
      panner.connect(output);
      return panner;
    }

    return {
      unlock, suspend,
      place,
      /** `who` is "man" or "woman", for the sounds that people make. */
      play(name, left, ahead, volume, who = "man") {
        if (!clips || context?.state !== "running") return;
        const gain = new GainNode(context, { gain: volume });
        gain.connect(from(left, ahead, 1.1));
        effects[name](gain, who);
      },
      /** Speaks a line, over the radio if it comes from nowhere in particular. */
      async speak(text, who, left, ahead) {
        this.hush();
        if (!speech || context?.state !== "running") return;
        const line = slug(text);
        const file = speech[line] ?? speech[`${line}-${who}`];
        if (!file) return console.warn(`Nobody speaks "${text}"`);
        const mine = (speaking = { gain: new GainNode(context, { gain: 1.3 }) });
        const buffer = await decodeClip(file);
        if (speaking !== mine) return; // Someone else has started, or nobody may.
        mine.source = new AudioBufferSourceNode(context, { buffer });
        if (left === undefined) {
          const low = new BiquadFilterNode(context, { type: "highpass", frequency: 380, Q: 0.9 });
          const high = new BiquadFilterNode(context, { type: "lowpass", frequency: 3100, Q: 0.9 });
          const curve = Float32Array.from({ length: 257 }, (_, i) => Math.tanh((i / 128 - 1) * 2.5));
          mine.source.connect(low).connect(new WaveShaperNode(context, { curve })).connect(high);
          high.connect(mine.gain).connect(direct);
          mine.gain.gain.value = 0.55;
          clip(direct, "click", 0.12, { speed: 1.4 });
        } else {
          // People raise their voice to be understood further away.
          mine.source.connect(mine.gain).connect(from(left, ahead, 0.45));
        }
        // Everything else steps back a little for as long as it lasts.
        output.gain.setTargetAtTime(0.6, context.currentTime, 0.05);
        output.gain.setTargetAtTime(1, context.currentTime + buffer.duration, 0.3);
        mine.source.start();
      },
      hush() {
        speaking?.gain.gain.setTargetAtTime(0, context.currentTime, 0.02);
        speaking?.source?.stop(context.currentTime + 0.15);
        speaking = null;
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
    speak: (line, woman, left, ahead) => sound.speak(line, woman ? "woman" : "man", left, ahead),
    checkpoint: () => note("Checkpoint"),
    radarMap: radar.map,
    radar: radar.draw,
    sound(name, left, ahead, volume) {
      sound.play(name, left, ahead, volume);
      camera.heard(name, left, ahead);
    },
    /** A sound from someone's mouth. */
    voice(name, woman, left, ahead, volume) {
      sound.play(name, left, ahead, volume, woman ? "woman" : "man");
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
