// A remote control for the running pult, not a second mixer: it shows what the hub says and asks
// it for changes. Everything comes through the same interface other clients use (docs/CONTROL.md).
//
// Text from the mixer (device names, labels, messages) only ever goes into `textContent`. Nothing
// is shown as done before the hub said so: the next state brings the change.

const API = "/api/pult";
const TOKEN_KEY = "pult.session";
// The stream says something at least every 15 s; three silences mean it is dead.
const IDLE_MS = 45_000;
const MAX_BUFFER = 1024 * 1024;
// A hub that went away usually comes back within seconds (pult restarted, a profile reloaded), so the
// first retry is quick. A hub that stays away gets asked less and less often, but never rarer than every
// 30 s, so a page left open finds a pult that was started later within about that time. Up to a fifth is
// added at random, so tabs of one browser do not ask in step.
const RETRY_MIN_MS = 1000;
const RETRY_MAX_MS = 30_000;
const RETRY_SPREAD = 0.2;
const GAIN_MIN = -96;
const GAIN_MAX = 24;
const METER_FLOOR = -60;
// The hub answers an operation within 2 s, if only to say that the route did not. Nothing after this
// long means that the way to it is gone.
const OP_TIMEOUT_MS = 5000;
// A fader under a finger sends at most five values a second, and the mixer glides from one to the next.
// Each fader has its own pace: the hub takes 300 operations in 10 s, from all clients together
// (`ops_max` of appkit-hub), and two fingers send 100.
const LIVE_MS = 200;
// A finger that moves less than this has not decided between the fader and the page.
const SLOP_PX = 8;

// Numbers in the notation of the browser's language, always with one decimal so a changing level keeps
// its width (the level and the status line use tabular digits). A rounded -0.0 loses its sign.
const tenths = new Intl.NumberFormat(undefined, {
  minimumFractionDigits: 1,
  maximumFractionDigits: 1,
  signDisplay: "negative",
});
const decibels = (value) => `${tenths.format(value)} dB`;

const element = (id) => document.getElementById(id);

// The pairing code leaves the address before anything else happens.
function takePairingCode() {
  const hash = location.hash;
  if (hash === "") {
    return null;
  }
  history.replaceState(null, "", location.pathname + location.search);
  const match = /^#pair=([0-9a-f]{32,128})$/.exec(hash);
  return match ? match[1] : null;
}
const pairingCode = takePairingCode();

// Only in the storage of this tab; a browser that refuses it just asks to pair again on reload.
function storedToken() {
  try {
    return sessionStorage.getItem(TOKEN_KEY);
  } catch {
    return null;
  }
}

function storeToken(value) {
  try {
    if (value === null) {
      sessionStorage.removeItem(TOKEN_KEY);
    } else {
      sessionStorage.setItem(TOKEN_KEY, value);
    }
  } catch {
    // It holds for this page then.
  }
}

let token = storedToken();

function notice(text, problem = false) {
  const box = element("notice");
  box.textContent = text;
  box.classList.toggle("problem", problem);
}

function needsPairing(why) {
  token = null;
  storeToken(null);
  nowDisconnected();
  document.body.classList.remove("offline");
  element("mixer").hidden = true;
  notice(why, true);
  // The command is not a word of the page's language: a translator leaves it alone.
  const command = make("span", null, "pult open");
  command.translate = false;
  element("notice").append(' Run "', command, '" to get a new link to this page.');
}

function authorized(extra = {}) {
  return { Authorization: `Bearer ${token}`, ...extra };
}

async function exchange(code) {
  const reply = await fetch("/auth/exchange", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ code }),
  });
  if (!reply.ok) {
    return false;
  }
  const answer = await reply.json();
  if (typeof answer.token !== "string") {
    return false;
  }
  token = answer.token;
  storeToken(token);
  return true;
}

// The colour of the browser's own bar (a phone's address bar) is the page's background, in the scheme
// the system is in. The tokens hold it as light-dark(), which a meta tag cannot read, so the resolved
// colour of the body is copied; the meta tag is made here, since its content cannot name a token.
function followThemeColor() {
  const meta = document.querySelector('meta[name="theme-color"]') ?? make("meta");
  meta.name = "theme-color";
  const copy = () => {
    meta.content = getComputedStyle(document.body).backgroundColor;
  };
  copy();
  document.head.append(meta);
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", copy);
}
followThemeColor();

// ── the connection ───────────────────────────────────────────────────────────────────────────

// Connected is what the stream last showed, not what is hoped. Each loss starts a new `connection`:
// whatever a finger holds or a queue keeps from the one before is void and never sent later.
let connected = false;
let connection = 0;
let openStream = null;
let lastState = null;
// What the notice of a lost connection adds when a change was on its way.
let doubt = "";

function nowConnected() {
  if (connected) {
    return;
  }
  connected = true;
  doubt = "";
  document.body.classList.remove("offline");
  if (element("notice").textContent.startsWith("Not connected")) {
    notice("");
  }
  keepAwake();
}

function nowDisconnected() {
  if (!connected) {
    return;
  }
  connected = false;
  connection += 1;
  letSleep();
  if (token !== null && lastState !== null) {
    show(lastState); // A fader in the hand goes back to what the mixer last said.
  }
}

// A phone used as a deck does not go dark while the deck is live. The browser lets the lock go when the
// page is hidden; the next connection, made when it is seen again, takes a new one. A browser without
// it, or one that refuses (a low battery), changes nothing else.
const byFinger = matchMedia("(pointer: coarse)");
let wakeLock = null;

async function keepAwake() {
  if (!byFinger.matches || !("wakeLock" in navigator)) {
    return;
  }
  const asked = connection;
  try {
    const lock = await navigator.wakeLock.request("screen");
    if (!connected || asked !== connection) {
      await lock.release();
      return;
    }
    wakeLock = lock;
  } catch {
    // The screen goes dark as it always does.
  }
}

function letSleep() {
  wakeLock?.release().catch(() => {});
  wakeLock = null;
}

// ── asking ───────────────────────────────────────────────────────────────────────────────────

let writing = Promise.resolve();

// One operation at a time, in the order they were asked for. Without a connection nothing is sent, and
// nothing waits for one: a change made minutes later would surprise. `quiet`: no word when it went well.
function ask(op, quiet = false) {
  const asked = connection;
  writing = writing.then(() => {
    if (connected && asked === connection) {
      return send(op, quiet);
    }
    if (token !== null) {
      notice("Not connected: nothing was changed.", true);
    }
    return undefined;
  });
  return writing;
}

async function send(op, quiet) {
  let reply;
  try {
    reply = await fetch(`${API}/ops`, {
      method: "POST",
      headers: authorized({ "Content-Type": "application/json" }),
      body: JSON.stringify(op),
      signal: AbortSignal.timeout(OP_TIMEOUT_MS),
    });
  } catch {
    // The stream may look alive for a while longer (a phone that lost its network): it is asked again.
    doubt = "The last change may not have happened. ";
    notice("pult did not answer; the change may not have happened.", true);
    nowDisconnected();
    openStream?.abort();
    return;
  }
  if (reply.status === 401) {
    needsPairing("This page has lost its session.");
    return;
  }
  const answer = await reply.json().catch(() => ({}));
  if (reply.ok) {
    if (!quiet) {
      notice((answer.lines ?? []).join("; "));
    }
  } else {
    notice(answer.error?.message ?? `pult answered ${reply.status}.`, true);
  }
}

// ── showing ──────────────────────────────────────────────────────────────────────────────────

function make(tag, className, text) {
  const node = document.createElement(tag);
  if (className) {
    node.className = className;
  }
  if (text !== undefined) {
    node.textContent = text;
  }
  return node;
}

// Sends what `slider` is let go at. The result says whether a new state has to leave it alone: while
// it is in the hand, and until the last answer is there. A browser fires no `change` when the slider
// is let go where it started, so letting go is an event of its own; and every drag counts by itself,
// so an old answer does not take a new drag out of the hand.
function holdSlider(slider, send) {
  let inHand = false;
  let waiting = 0;
  const letGo = () => {
    inHand = false;
  };
  slider.addEventListener("pointerdown", () => {
    inHand = true;
    window.addEventListener("pointerup", letGo, { once: true });
    window.addEventListener("pointercancel", letGo, { once: true });
  });
  slider.addEventListener("input", () => {
    inHand = true;
  });
  slider.addEventListener("keyup", letGo);
  slider.addEventListener("blur", letGo);
  slider.addEventListener("change", () => {
    inHand = false;
    waiting += 1;
    send(Number(slider.value)).finally(() => {
      waiting -= 1;
    });
  });
  return () => inHand || waiting > 0;
}

// A finger on `slider`. The browser's own slider jumps to where it is tapped, and a finger that only
// wants to scroll taps it: up to 24 dB in one touch. So on a touch screen the slider itself takes no
// finger (style.css), and this does: a tap changes nothing, a drag moves the value from where it stands,
// by as much as the finger goes, once it clearly goes sideways; up and down stays the page's. The slider
// below stays the browser's, for the keyboard and a screen reader. `send` gets the value while it moves,
// the newest at most every LIVE_MS, and always the last. A lost connection takes the fader out of the hand.
function makeFader(slider, send) {
  const node = make("div", "fader");
  node.append(slider);
  let grip = null;
  let next = null;
  let sending = null;

  const pump = async () => {
    const mine = connection;
    sending = mine;
    while (next !== null && mine === connection) {
      const value = next;
      next = null;
      const pause = new Promise((done) => setTimeout(done, LIVE_MS));
      await send(value);
      if (next !== null || grip !== null) {
        await pause;
      }
    }
    if (sending === mine) {
      sending = null;
    }
  };

  const held = () =>
    (grip !== null && grip.connection === connection) || sending === connection;

  node.addEventListener("pointerdown", (event) => {
    // The slider itself was hit: a mouse, which the browser serves.
    if (event.target === slider || event.button !== 0 || !connected) {
      return;
    }
    if (grip === null || grip.connection !== connection) {
      grip = { id: event.pointerId, x: event.clientX, y: event.clientY, from: 0, moving: false, connection };
      // A finger stays with what it touched; a mouse beside it does so only when told, and let go
      // elsewhere it would hold the fader for ever.
      node.setPointerCapture(event.pointerId);
    }
  });
  node.addEventListener("pointermove", (event) => {
    if (grip?.id !== event.pointerId || grip.connection !== connection) {
      return;
    }
    if (!grip.moving) {
      const across = Math.abs(event.clientX - grip.x);
      if (across < SLOP_PX || across <= Math.abs(event.clientY - grip.y)) {
        return;
      }
      grip.moving = true;
      grip.x = event.clientX; // The way to the decision is not a change yet.
      grip.from = Number(slider.value);
    }
    const range = Number(slider.max) - Number(slider.min);
    const before = slider.value;
    slider.value = grip.from + ((event.clientX - grip.x) / node.clientWidth) * range;
    if (slider.value !== before) {
      slider.dispatchEvent(new CustomEvent("moved"));
      next = Number(slider.value);
      if (sending !== connection) {
        pump();
      }
    }
  });
  node.addEventListener("pointerup", (event) => {
    // What has not gone out yet is in `next`, and the pump sends it.
    if (grip?.id === event.pointerId) {
      grip = null;
    }
  });
  node.addEventListener("pointercancel", (event) => {
    // Not let go but taken away (the page scrolls, a system gesture): nothing more is sent.
    if (grip?.id === event.pointerId) {
      grip = null;
      next = null;
    }
  });
  return { node, held };
}

// The one knob of a gate or a compressor, 0 (off) to 10.
const KNOB = { min: 0, max: 10, step: 0.5, says: (amount) => (amount > 0 ? tenths.format(amount) : "off") };

const decibelScale = (min, max) => ({ min, max, step: 0.5, says: decibels });
const milliseconds = (value) => (value < 10 ? `${tenths.format(value)} ms` : `${Math.round(value)} ms`);
// By octaves, as times and ratios are heard: the slider goes from 0 to 1.
const octaves = (low, high, says) => ({
  min: 0,
  max: 1,
  step: 0.01,
  says,
  value: (position) => Number((low * (high / low) ** position).toPrecision(3)),
  position: (value) => Math.log(value / low) / Math.log(high / low),
});

// The single values beside the knobs: part and key in the state, address, word, scale.
const SINGLE = [
  ["gate", "threshold_db", "threshold", "Gate threshold", decibelScale(-80, 0)],
  ["gate", "range_db", "range", "Gate range", decibelScale(-80, 0)],
  ["gate", "attack_ms", "attack", "Gate attack", octaves(0.1, 100, milliseconds)],
  ["gate", "hold_ms", "hold", "Gate hold", { min: 0, max: 2000, step: 10, says: milliseconds }],
  ["gate", "release_ms", "release", "Gate release", octaves(5, 4000, milliseconds)],
  ["comp", "threshold_db", "threshold", "Comp threshold", decibelScale(-60, 0)],
  ["comp", "ratio", "ratio", "Comp ratio", octaves(1, 20, (value) => `${tenths.format(value)}:1`)],
  ["comp", "attack_ms", "attack", "Comp attack", octaves(0.1, 200, milliseconds)],
  ["comp", "release_ms", "release", "Comp release", octaves(5, 4000, milliseconds)],
  ["comp", "makeup_db", "makeup", "Comp make-up", decibelScale(0, 24)],
];

// Opens to those values. Its sliders are made when it first opens: most strips never need them.
function makeSingles(address) {
  const node = make("details", "singles");
  const summary = make("summary", "", "Single values");
  // A knob that stands at 0 already can not be turned there: this gives both back to their knobs.
  const back = make("button", "", "Back to the knobs");
  back.type = "button";
  back.addEventListener("click", () => {
    summary.focus(); // The button goes, the focus stays.
    for (const part of ["gate", "comp"]) {
      if (last?.state.own?.[part]) {
        ask({ op: "set", address: `${address}/${part}`, value: last.state[part] });
      }
    }
  });
  node.append(summary);
  let knobs = null;
  let last = null;
  const fill = () => {
    if (!node.open || last === null) {
      return;
    }
    if (knobs === null) {
      knobs = SINGLE.map(([part, , name, word, scale]) =>
        makeKnob(`${address}/${part}/${name}`, word, word, scale),
      );
      node.append(...knobs.map((knob) => knob.node));
    }
    knobs.forEach((knob, index) => {
      const [part, key] = SINGLE[index];
      knob.update(last.state.dynamics[part][key], last.called);
    });
  };
  node.addEventListener("toggle", fill);
  return {
    node,
    // A pult older than these sends none.
    update(state, called) {
      node.hidden = !state.dynamics;
      last = state.dynamics ? { state, called } : null;
      if (!state.own?.gate && !state.own?.comp) {
        back.remove();
      } else if (!back.isConnected) {
        summary.after(back);
      }
      back.setAttribute("aria-label", `Back to the knobs: ${called}`);
      summary.setAttribute("aria-label", `Single values of ${called}`);
      fill();
    },
  };
}

// A small slider for a number of a strip, on its `scale`. Its `update` leaves it alone while it is in
// the hand; with `own` single values stand beside this knob, and its number says nothing.
function makeKnob(address, word, what, scale = KNOB) {
  const toValue = scale.value ?? Number;
  const toPosition = scale.position ?? Number;
  const label = make("div", "knob");
  const name = make("span", "level", word);
  const slider = make("input");
  slider.type = "range";
  slider.min = scale.min;
  slider.max = scale.max;
  slider.step = scale.step;
  const value = make("span", "level");
  const fader = makeFader(slider, (set) => ask({ op: "set", address, value: toValue(set) }, true));
  label.append(name, fader.node, value);
  const say = (text) => {
    value.textContent = text;
    slider.setAttribute("aria-valuetext", text);
  };

  const tell = () => {
    say(scale.says(toValue(Number(slider.value))));
  };
  slider.addEventListener("input", tell);
  slider.addEventListener("moved", tell);
  const held = holdSlider(slider, (set) => ask({ op: "set", address, value: toValue(set) }));

  return {
    node: label,
    update(amount, called, own = false) {
      slider.setAttribute("aria-label", `${what} of ${called}`);
      if (!held() && !fader.held()) {
        slider.value = toPosition(amount);
        say(own ? "own" : scale.says(amount));
      }
    },
  };
}

// The recording of a bus while there is one, and the button that ends it: it is started at the PC only.
function makeRecording(address) {
  const node = make("div", "recording");
  const text = make("span");
  const stop = make("button", null, "Stop");
  stop.type = "button";
  stop.addEventListener("click", () => ask({ op: "set", address: `${address}/rec`, value: false }));
  node.append(text, stop);
  return {
    // In the strip only while there is a recording, before `next`.
    update(recording, called, next) {
      if (!recording) {
        node.remove();
        return;
      }
      if (!node.isConnected) {
        next.before(node);
      }
      text.textContent = `Recording ${clock(recording.seconds)}`;
      text.title = recording.file;
      stop.setAttribute("aria-label", `Stop recording ${called}`);
    },
  };
}

// A strip of an input, a bus or a VCA (`kind`); `update` fills it from each new state, so focus and a
// slider in the hand survive.
function makeStrip(address, title, kind) {
  const isInput = kind === "input";
  const isVca = kind === "vca";
  const li = make("li", "strip");
  const name = make("span", "name");
  // Names are the mixer's, not words to translate.
  name.translate = false;
  const mute = make("button");
  mute.type = "button";
  mute.textContent = "Mute";
  const detail = make("span", "detail");
  detail.translate = false;
  const meter = make("meter");
  meter.min = METER_FLOOR;
  meter.max = 0;
  const level = make("span", "level");
  const slider = make("input");
  slider.type = "range";
  slider.min = GAIN_MIN;
  slider.max = GAIN_MAX;
  slider.step = 0.5;
  const gain = make("span", "level gain");
  const fader = makeFader(slider, (value) =>
    ask({ op: "set", address: `${address}/gain`, value, ramp_ms: LIVE_MS }, true),
  );
  // On a touch screen a strip is its fader and its mute; the rest opens with this button (style.css).
  const more = make("button", "more", "More");
  more.type = "button";
  more.setAttribute("aria-expanded", "false");
  more.addEventListener("click", () => {
    more.setAttribute("aria-expanded", String(li.classList.toggle("open")));
  });
  const buttons = make("span", "buttons");
  buttons.append(mute, more);
  const extra = make("div", "extra");
  li.append(name, buttons, detail);
  if (!isVca) {
    li.append(meter, level); // No sound runs through a VCA.
  }
  li.append(fader.node, gain, extra);

  // What an input has before its fader, and a bus behind its sum.
  const gate = isInput ? makeKnob(`${address}/gate`, "Gate", "Gate") : null;
  const comp = isInput ? makeKnob(`${address}/comp`, "Comp", "Compressor") : null;
  const singles = isInput ? makeSingles(address) : null;
  const eq = kind === "bus" ? make("button") : null;
  const limit = kind === "bus" ? make("button") : null;
  const mono = kind === "bus" ? make("button") : null;
  const recording = kind === "bus" ? makeRecording(address) : null;
  // Which strips are in view is this page's own business: the hub is not asked.
  const spill = isVca ? make("button", "spill", "Spill") : null;
  if (isVca) {
    spill.type = "button";
    spill.addEventListener("click", () => {
      spilled = spilled === shown.name ? null : shown.name;
      show(lastState);
    });
    buttons.insertBefore(spill, more);
  } else if (isInput) {
    extra.append(gate.node, comp.node, singles.node);
  } else {
    eq.type = "button";
    eq.className = "eq";
    eq.textContent = "EQ";
    limit.type = "button";
    limit.className = "limit";
    limit.textContent = "LIM";
    mono.type = "button";
    mono.className = "mono";
    mono.textContent = "Mono";
    extra.append(eq, limit, mono);
    // The other mixes are set at the PC; from one of them the button goes to mono too.
    mono.addEventListener("click", () => {
      ask({ op: "set", address: `${address}/mix`, value: shown.mix === "mono" ? "stereo" : "mono" });
    });
    eq.addEventListener("click", () => {
      ask({ op: "set", address: `${address}/eq`, value: !shown.eq_on });
    });
    limit.addEventListener("click", () => {
      ask({ op: "set", address: `${address}/limit`, value: !shown.limit_on });
    });
  }

  // Scenes leave alone what is recall safe.
  const safe = make("button", "safe", "Safe");
  safe.type = "button";
  safe.addEventListener("click", () => {
    ask({ op: "set", address: `${address}/safe`, value: !shown.recall_safe });
  });
  extra.append(safe);

  let shown = { muted: false, gain_db: 0, eq_on: false, limit_on: false };
  mute.addEventListener("click", () => {
    ask({ op: "set", address: `${address}/mute`, value: !shown.muted });
  });
  const tell = () => {
    gain.textContent = decibels(Number(slider.value));
  };
  slider.addEventListener("input", tell);
  slider.addEventListener("moved", tell);
  const held = holdSlider(slider, (value) =>
    ask({ op: "set", address: `${address}/gain`, value }),
  );

  return {
    node: li,
    update(state) {
      shown = state;
      const called = title(state);
      name.textContent = called;
      // Silent without its own mute: which VCA does it takes the line of the device, so no fader moves.
      const by = state.muted_by ?? [];
      const mutedBy = by.length > 0 ? `Muted by VCA ${by.join(", ")}` : "";
      // That a bus plays on its backup is said either way, for as long as it does.
      const backup = state.backup_for ? ` (backup for ${state.backup_for})` : "";
      detail.textContent = `${mutedBy || state.detail}${backup}`;
      // At the button too: on hover, and as its description for a screen reader.
      mute.title = mutedBy;
      safe.setAttribute("aria-pressed", String(Boolean(state.recall_safe)));
      safe.setAttribute("aria-label", `Safe from scenes: ${called}`);
      mute.setAttribute("aria-pressed", String(state.muted));
      mute.setAttribute("aria-label", `Mute ${called}`);
      meter.setAttribute("aria-label", `Level of ${called}`);
      slider.setAttribute("aria-label", `Gain of ${called}`);
      more.setAttribute("aria-label", `More of ${called}`);
      if (isVca) {
        spill.setAttribute("aria-pressed", String(spilled === state.name));
        spill.setAttribute("aria-label", `Spill ${called}`);
      } else if (isInput) {
        // A pult older than these says nothing of them: they read as off.
        gate.update(state.gate ?? 0, called, Boolean(state.own?.gate));
        comp.update(state.comp ?? 0, called, Boolean(state.own?.comp));
        singles.update(state, called);
      } else {
        eq.setAttribute("aria-pressed", String(Boolean(state.eq_on)));
        eq.setAttribute("aria-label", `EQ of ${called}`);
        limit.setAttribute("aria-pressed", String(Boolean(state.limit_on)));
        limit.setAttribute("aria-label", `LIM of ${called}`);
        mono.setAttribute("aria-pressed", String(state.mix === "mono"));
        mono.setAttribute("aria-label", `Mono of ${called}`);
        // Not in `extra`: that is folded away on a phone.
        recording.update(state.recording, called, extra);
      }
      meter.value = state.peak_db === null ? METER_FLOOR : state.peak_db;
      level.textContent = state.peak_db === null ? "silence" : decibels(state.peak_db);
      if (!held() && !fader.held()) {
        slider.value = state.gain_db;
        gain.textContent = decibels(state.gain_db);
      }
    },
  };
}

// Keeps one strip per key: a new key is a new strip, a key that went takes its strip along.
function showStrips(list, strips, wanted) {
  const empty = element(`${list.id}-empty`);
  if (empty !== null) {
    empty.hidden = wanted.length > 0;
  }
  const keys = wanted.map((entry) => entry.key);
  const same = strips.size === keys.length && keys.every((key) => strips.has(key));
  if (!same) {
    strips.clear();
    list.replaceChildren();
    for (const entry of wanted) {
      const strip = makeStrip(entry.address, (state) => state.title, entry.kind);
      strips.set(entry.key, strip);
      list.append(strip.node);
    }
  }
  for (const entry of wanted) {
    const strip = strips.get(entry.key);
    strip.update(entry.state);
    strip.node.hidden = entry.away === true;
  }
  // A spilled VCA without a member here leaves no heading over nothing.
  element(`${list.id}-section`).hidden = wanted.length > 0 && wanted.every((entry) => entry.away);
}

// The name of the VCA whose members alone are in view, in this page only.
let spilled = null;
const vcaStrips = new Map();

// `named`: what the strips of the inputs and buses are called, by number and by name.
function showVcas(vcas, named) {
  if (!vcas.some((vca) => vca.name === spilled)) {
    spilled = null; // It went with its profile.
  }
  showStrips(
    element("vcas"),
    vcaStrips,
    vcas.map((vca) => ({
      key: vca.name,
      address: `vca/${vca.name}`,
      kind: "vca",
      state: {
        ...vca,
        title: vca.name,
        detail: [...vca.inputs, ...vca.buses].map((key) => named.get(key) ?? key).join(", "),
        peak_db: null,
      },
    })),
  );
  element("vcas-section").hidden = vcas.length === 0;
  return vcas.find((vca) => vca.name === spilled);
}

const inputStrips = new Map();
const busStrips = new Map();
let shownScenes = null;

function showScenes(scenes) {
  const text = JSON.stringify(scenes);
  if (text === shownScenes) {
    return;
  }
  shownScenes = text;
  element("scenes-section").hidden = scenes.length === 0;
  const row = element("scenes");
  row.replaceChildren();
  for (const name of scenes) {
    const button = make("button", null, name);
    button.type = "button";
    button.translate = false;
    button.addEventListener("click", () => {
      ask({ op: "scene", name });
    });
    row.append(button);
  }
}

// Intl.DurationFormat is not in every browser yet: without it the same h:mm:ss is put together by hand.
const durations =
  typeof Intl.DurationFormat === "function"
    ? new Intl.DurationFormat(undefined, { style: "digital", hoursDisplay: "always" })
    : null;

function clock(seconds) {
  const whole = Math.floor(seconds);
  const parts = {
    hours: Math.floor(whole / 3600),
    minutes: Math.floor(whole / 60) % 60,
    seconds: whole % 60,
  };
  if (durations !== null) {
    return durations.format(parts);
  }
  const part = (value) => String(value).padStart(2, "0");
  return `${parts.hours}:${part(parts.minutes)}:${part(parts.seconds)}`;
}

function show(state) {
  lastState = state;
  element("mixer").hidden = false;
  const route = element("route");
  if (state.profile === null || state.profile === undefined) {
    route.textContent = "Profile: none (from the command line)";
  } else {
    const profile = make("span", null, state.profile);
    profile.translate = false;
    route.replaceChildren("Profile: ", profile);
  }
  element("health").textContent =
    `Running for ${clock(state.elapsed_s)}, ` +
    `${tenths.format(state.dropouts_per_hour)} dropouts per hour, ${state.glitches} glitches`;
  showScenes(state.scenes ?? []);
  const named = new Map([
    ...state.inputs.map((input) => [input.number, input.label ?? input.name]),
    ...state.buses.map((bus) => [bus.name, bus.label ?? bus.name]),
  ]);
  // A device in another format waits for an answer at the PC; this page only says so.
  const waits = new Map(
    (state.rate_questions ?? []).map((asked) => [
      asked.target,
      `${asked.declined ? "stays away" : "waits"} at ${asked.now.rate} Hz`,
    ]),
  );
  const spill = showVcas(state.vcas ?? [], named); // A pult older than VCAs says nothing of them.
  showStrips(
    element("inputs"),
    inputStrips,
    state.inputs.map((input) => ({
      key: `${input.number}/${input.name}`,
      address: `input/${input.number}`,
      kind: "input",
      away: spill !== undefined && !spill.inputs.includes(input.number),
      state: {
        ...input,
        title: input.label ?? input.name,
        detail:
          `${input.label === null ? "" : `${input.name} `}` +
          `to ${input.buses.join(", ")}${input.present ? "" : ` (${waits.get(`input/${input.number}`) ?? "gone"})`}`,
      },
    })),
  );
  showStrips(
    element("buses"),
    busStrips,
    state.buses.map((bus) => ({
      key: bus.name,
      address: `bus/${bus.name}`,
      kind: "bus",
      away: spill !== undefined && !spill.buses.includes(bus.name),
      state: {
        ...bus,
        title: bus.label ?? bus.name,
        // On its backup the bus plays, and it is its own device that waits.
        backup_for:
          bus.backup_for && waits.has(`bus/${bus.name}`)
            ? `${bus.backup_for}, which ${waits.get(`bus/${bus.name}`)}`
            : bus.backup_for,
        detail: `${bus.device}${bus.present ? "" : ` (${waits.get(`bus/${bus.name}`) ?? "gone"})`}`,
      },
    })),
  );
}

// ── following ────────────────────────────────────────────────────────────────────────────────

let wakeUp = null;

// Waits `ms` (for ever when it is not finite), or until the page is shown or hidden.
function nap(ms) {
  return new Promise((done) => {
    const timer = Number.isFinite(ms) ? setTimeout(finish, ms) : null;
    function finish() {
      clearTimeout(timer);
      wakeUp = null;
      done();
    }
    wakeUp = finish;
  });
}

function retryDelay(failures) {
  const base = Math.min(RETRY_MAX_MS, RETRY_MIN_MS * 2 ** Math.min(failures, 16));
  return base * (1 + RETRY_SPREAD * Math.random());
}

// A page nobody sees needs no state: its stream (one of the four a session has, docs/CONTROL.md) is
// closed, and a new one is opened at once when the page is seen again. The levels come with the stream,
// so they stop with it.
document.addEventListener("visibilitychange", () => {
  if (document.hidden) {
    openStream?.abort();
  }
  wakeUp?.();
});

// Reads server-sent events until the stream ends, with limits a dead or endless stream cannot pass.
// `fetch`, since an EventSource can send no header. The result says whether it showed a state.
async function followStream() {
  const stop = new AbortController();
  openStream = stop;
  let delivered = false;
  let idle = setTimeout(() => stop.abort(), IDLE_MS);
  try {
    const reply = await fetch(`${API}/stream`, { headers: authorized(), signal: stop.signal });
    if (reply.status === 401) {
      needsPairing("This page has no session (any more).");
      return false;
    }
    if (!reply.ok || !reply.body) {
      throw new Error(`stream: ${reply.status}`);
    }
    const reader = reply.body.pipeThrough(new TextDecoderStream()).getReader();
    let buffer = "";
    for (;;) {
      const { value, done } = await reader.read();
      if (done) {
        return delivered;
      }
      clearTimeout(idle);
      idle = setTimeout(() => stop.abort(), IDLE_MS);
      buffer += value;
      if (buffer.length > MAX_BUFFER) {
        throw new Error("stream: a message without an end");
      }
      for (let end = buffer.indexOf("\n\n"); end >= 0; end = buffer.indexOf("\n\n")) {
        const message = buffer.slice(0, end);
        buffer = buffer.slice(end + 2);
        const data = message
          .split("\n")
          .filter((line) => line.startsWith("data:"))
          .map((line) => line.slice(5).trimStart())
          .join("\n");
        if (data !== "") {
          show(JSON.parse(data));
          delivered = true;
          nowConnected();
        }
      }
    }
  } catch (error) {
    // Whatever was shown before the end counts for the pace of the retries.
    error.delivered = delivered;
    throw error;
  } finally {
    clearTimeout(idle);
    stop.abort();
    openStream = null;
    nowDisconnected();
  }
}

let following = false;

// Follows the mixer while there is a session; only one of these runs at a time.
async function follow() {
  if (following) {
    return;
  }
  following = true;
  let failures = 0;
  while (token !== null) {
    if (document.hidden) {
      await nap(Infinity);
      failures = 0;
      continue;
    }
    let delivered = false;
    try {
      delivered = await followStream();
    } catch (error) {
      // Told below, and tried again.
      delivered = error?.delivered === true;
    }
    if (document.hidden) {
      continue; // Closed on purpose, not a route that ended.
    }
    if (token !== null) {
      document.body.classList.add("offline");
      notice(
        `Not connected. ${doubt}pult does not answer: the route has ended, or is about to start.`,
        true,
      );
      // A stream that showed something and then ended starts the pace again; one that failed slows it.
      const wait = retryDelay(delivered ? 0 : failures);
      failures = delivered ? 1 : failures + 1;
      await nap(wait);
    }
  }
  following = false;
}

async function start(code) {
  if (code !== null) {
    let paired = false;
    try {
      paired = await exchange(code);
    } catch {
      paired = false;
    }
    // A used or old link does not take away a session that still lives.
    if (!paired && token === null) {
      needsPairing("This link is no longer valid.");
      return;
    }
    if (paired) {
      notice("");
    }
  }
  if (token === null) {
    needsPairing("This page has no session yet.");
    return;
  }
  await follow();
}

// A link opened in the tab that shows this page only changes the fragment, and loads nothing.
window.addEventListener("hashchange", () => {
  const code = takePairingCode();
  if (code !== null) {
    start(code);
  }
});

start(pairingCode);
