// The remote control page in a real Chrome against the demo hub (crates/pult-hub/examples): pairing,
// the link out of the address, the live state, mute, gain, scenes, refusals, a hostile name, no
// violation of the policy, and axe in light and dark. pult itself has no Node dependency: Playwright
// and axe come at fixed versions from the folder tools/page-check, which nothing else reads.
//
//   pnpm --dir tools/page-check install --frozen-lockfile
//   cargo build -p pult-hub --example demo-hub --locked
//   node tools/page-check.mjs tools/page-check/node_modules target/debug/examples/demo-hub.exe
//
// usage: node tools/page-check.mjs <node_modules with @playwright/test and @axe-core/playwright> <demo-hub.exe>

import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [modules, hubProgram] = process.argv.slice(2);
if (!modules || !hubProgram) {
  console.error("usage: node tools/page-check.mjs <node_modules> <demo-hub.exe>");
  process.exit(2);
}
const require = createRequire(join(resolve(modules), "x.js"));
const { chromium } = require("@playwright/test");
const { AxeBuilder } = require("@axe-core/playwright");

// PULT_PAGE_SHOTS=<folder>: also a screenshot of each theme there, to look at the colours by hand.
async function shot(name, of = page) {
  if (process.env.PULT_PAGE_SHOTS) {
    await of.screenshot({ path: join(process.env.PULT_PAGE_SHOTS, `pult-${name}.png`), fullPage: true });
  }
}

const failed = [];
function check(what, ok, detail = "") {
  console.log(`${ok ? "ok    " : "FAILED"} ${what}${ok ? "" : ` ${detail}`}`);
  if (!ok) {
    failed.push(what);
  }
}

const config = mkdtempSync(join(tmpdir(), "pult-page-check-"));
const hub = spawn(hubProgram, [], {
  env: { ...process.env, PULT_CONFIG_DIR: config, PULT_PORT: "0" },
  stdio: ["pipe", "pipe", "inherit"],
});
const link = await new Promise((done, fail) => {
  let out = "";
  hub.stdout.on("data", (chunk) => {
    out += chunk;
    const line = out.split("\n").find((text) => text.startsWith("http"));
    if (line) {
      done(line.trim());
    }
  });
  hub.on("exit", (code) => fail(new Error(`the hub ended: ${code}`)));
});
const origin = new URL(link).origin;

// PULT_CHROME=<path>: a Chrome or Chromium binary of its own (a Linux box without the Chrome channel).
const browser = await chromium.launch(
  process.env.PULT_CHROME
    ? { executablePath: process.env.PULT_CHROME, headless: true, args: ["--no-sandbox"] }
    : { channel: "chrome", headless: true },
);
const context = await browser.newContext();
const page = await context.newPage();
const problems = [];
page.on("console", (message) => {
  if (message.type() === "error") {
    problems.push(message.text());
  }
});
page.on("pageerror", (error) => problems.push(String(error)));
const away = [];
page.on("request", (request) => {
  if (!request.url().startsWith(origin) && !request.url().startsWith("data:")) {
    away.push(request.url());
  }
});

try {
  // Without a link there is nothing but the way to one.
  await page.goto(`${origin}/`);
  await page.getByText('Run "pult open"').waitFor();
  check("without a link it says how to get one", await page.locator("#mixer").isHidden());
  check("the command is not for a translator",
    (await page.locator("#notice span").evaluate((node) => node.translate)) === false);
  problems.length = 0; // The refused stream is not looked for, but a browser may log it.

  await page.goto(link);
  await page.locator("#inputs .strip").first().waitFor();
  check("the code leaves the address", !page.url().includes("pair"), page.url());
  const stored = await page.evaluate(() => [
    sessionStorage.length,
    localStorage.length,
    document.cookie,
  ]);
  check("the token is in this tab only", stored[0] === 1 && stored[1] === 0 && stored[2] === "");
  check("three inputs, two buses", (await page.locator("#inputs .strip").count()) === 3 &&
    (await page.locator("#buses .strip").count()) === 2);
  const route = await page.locator("#route").textContent();
  check("the route is named", route.includes("pult.toml"), route);

  // Names of devices, profiles and scenes, the command and the mark are not for a translator.
  const untranslated = await page.evaluate(() => ({
    mark: document.querySelector("h1").translate,
    name: document.querySelector(".strip .name").translate,
    detail: document.querySelector(".strip .detail").translate,
    profile: document.querySelector("#route span").translate,
    scene: document.querySelector("#scenes button").translate,
    words: document.querySelector("#route").translate,
  }));
  check("names stay as they are for a translator",
    untranslated.mark === false && untranslated.name === false && untranslated.detail === false &&
    untranslated.profile === false && untranslated.scene === false && untranslated.words === true,
    JSON.stringify(untranslated));

  // The status line changes every second: its digits keep one width, and the headings wrap evenly.
  const looks = await page.evaluate(() => [
    getComputedStyle(document.getElementById("health")).fontVariantNumeric,
    getComputedStyle(document.querySelector("h2:not([hidden])")).textWrapStyle,
  ]);
  check("the status line has digits of one width", looks[0].includes("tabular-nums"), looks[0]);
  check("headings wrap evenly", looks[1] === "balance", looks[1]);

  // The bar of the browser takes the background of the page, in either scheme; a tap is not waited for.
  const bar = async () =>
    page.evaluate(() => [
      document.querySelector('meta[name="theme-color"]')?.content,
      getComputedStyle(document.body).backgroundColor,
      getComputedStyle(document.body).touchAction,
      getComputedStyle(document.body).webkitTapHighlightColor,
    ]);
  const seenBars = [];
  for (const colorScheme of ["light", "dark"]) {
    await page.emulateMedia({ colorScheme });
    // The page copies the colour in a listener of the media query, which runs after emulateMedia
    // returns: wait for the bar to catch up with the body instead of for a fixed time.
    await page.waitForFunction(() => {
      const meta = document.querySelector('meta[name="theme-color"]');
      return Boolean(meta?.content) && meta.content === getComputedStyle(document.body).backgroundColor;
    }, null, { timeout: 5000 }).catch(() => {});
    const [content, background, touch, flash] = await bar();
    check(`${colorScheme}: the bar of the browser follows the page`,
      Boolean(content) && content === background, `${content} / ${background}`);
    check(`${colorScheme}: a tap is not waited for`, touch === "manipulation", touch);
    check(`${colorScheme}: the browser's flash is off`, flash === "rgba(0, 0, 0, 0)", flash);
    seenBars.push(content);
  }
  check("the two schemes have two bars", seenBars[0] !== seenBars[1], seenBars.join(" | "));
  await page.emulateMedia({ colorScheme: "light" });

  // With the flash gone, a press shows itself: the background of a button changes while it is down.
  const scene = page.getByRole("button", { name: "Laut", exact: true });
  const before = await scene.evaluate((node) => getComputedStyle(node).backgroundColor);
  const spot = await scene.boundingBox();
  await page.mouse.move(spot.x + spot.width / 2, spot.y + spot.height / 2);
  await page.mouse.down();
  const during = await scene.evaluate((node) => getComputedStyle(node).backgroundColor);
  await page.mouse.up();
  await page.mouse.move(0, 0);
  check("a press shows itself", before !== during, `${before} / ${during}`);

  // What the mixer calls things stays text.
  const hostile = page.locator("#inputs .strip").nth(2).locator(".name");
  check("a hostile name is text", (await hostile.textContent()).startsWith("<img"));
  check("and nothing of it ran", (await page.locator("img").count()) === 0 &&
    (await page.title()) === "pult");

  // Live: the meters of the demo keep moving.
  const level = page.locator("#inputs .strip").first().locator(".level").first();
  const seen = new Set();
  for (let i = 0; i < 10; i += 1) {
    seen.add(await level.textContent());
    await page.waitForTimeout(150);
  }
  check("the levels are live", seen.size > 2, [...seen].join(" | "));

  // A mute comes back through the state, not from the click.
  const mute = page.getByRole("button", { name: "Mute CABLE" });
  check("starts unmuted", (await mute.getAttribute("aria-pressed")) === "false");
  await mute.click();
  await page.waitForFunction(
    () => document.querySelector("#inputs .strip button").getAttribute("aria-pressed") === "true",
  );
  check("mute arrives", true);
  await mute.click();
  await page.waitForFunction(
    () => document.querySelector("#inputs .strip button").getAttribute("aria-pressed") === "false",
  );

  // Gain, through the slider.
  const slider = page.getByRole("slider", { name: "Gain of A1" });
  await slider.fill("-12");
  await page.waitForFunction(() =>
    document.getElementById("notice").textContent.includes("-12.0 dB"),
  );
  check("gain arrives", true);

  // The VCA of the demo holds the inputs 1 and 3: its mute silences them and they say who does it.
  const musik = page.locator("#vcas .strip");
  check("a VCA has a strip without a meter", (await musik.count()) === 1 &&
    (await musik.locator("meter").count()) === 0 && (await musik.locator(".detail").textContent()) .startsWith("CABLE Output"));
  const inputDetail = (index) => page.locator("#inputs .strip .detail").nth(index);
  await page.getByRole("button", { name: "Mute Musik" }).click();
  await page.waitForFunction(() =>
    document.querySelector("#inputs .strip .detail").textContent === "Muted by VCA Musik");
  check("a member says which VCA mutes it", (await inputDetail(2).textContent()) === "Muted by VCA Musik" &&
    !(await inputDetail(1).textContent()).includes("Muted"));
  check("and its mute button says so",
    (await page.getByRole("button", { name: "Mute CABLE" }).getAttribute("title")) === "Muted by VCA Musik");
  check("and its own mute stays off",
    (await page.getByRole("button", { name: "Mute CABLE" }).getAttribute("aria-pressed")) === "false");
  await page.getByRole("button", { name: "Mute Musik" }).click();
  await page.waitForFunction(() =>
    !document.querySelector("#inputs .strip .detail").textContent.includes("Muted"));
  await page.getByRole("slider", { name: "Gain of Musik" }).fill("-6");
  await page.waitForFunction(() => document.getElementById("notice").textContent.includes("-6.0 dB"));
  check("the fader of a VCA arrives", true);
  await page.getByRole("slider", { name: "Gain of Musik" }).fill("0");

  // Spill shows its members only, and asks the hub nothing.
  const asks = [];
  const listen = (request) => {
    if (request.url().endsWith("/api/pult/ops")) {
      asks.push(request.postData());
    }
  };
  await page.waitForTimeout(300);
  page.on("request", listen);
  const inView = () => page.locator("#inputs .strip:visible .name").count();
  const spill = page.getByRole("button", { name: "Spill Musik" });
  await spill.click();
  check("spill leaves its members", (await inView()) === 2 && (await inputDetail(1).isHidden()) &&
    (await page.locator("#buses-section").isHidden()) && (await spill.getAttribute("aria-pressed")) === "true");
  await page.waitForTimeout(500);
  check("and stays with the next state", (await inView()) === 2);
  await shot("spill");
  await spill.click();
  check("spill off shows all again", (await inView()) === 3 && (await page.locator("#buses-section").isVisible()));
  check("spill asks the hub nothing", asks.length === 0, asks.join(" "));
  page.off("request", listen);

  // Recall safe: a scene leaves the input alone.
  const safe = page.getByRole("button", { name: "Safe from scenes: CABLE" });
  await safe.click();
  await page.waitForFunction(() =>
    document.querySelector("#inputs .strip .safe").getAttribute("aria-pressed") === "true");
  await page.getByRole("button", { name: "Abend", exact: true }).click();
  await page.waitForFunction(() => document.getElementById("notice").textContent.includes("Abend"));
  await page.waitForTimeout(300);
  check("a scene leaves a safe input alone",
    (await page.getByRole("slider", { name: "Gain of CABLE" }).inputValue()) === "0");
  await safe.click();
  await page.getByRole("button", { name: "Laut", exact: true }).click();
  await page.waitForTimeout(300);

  // A page nobody sees closes its stream and opens it again when seen: the levels stop and go on.
  const streams = [];
  const streamEnds = [];
  page.on("request", (request) => {
    if (request.url().endsWith("/api/pult/stream")) {
      streams.push(Date.now());
    }
  });
  page.on("requestfailed", (request) => {
    if (request.url().endsWith("/api/pult/stream")) {
      streamEnds.push(Date.now());
    }
  });
  const show = (hidden) =>
    page.evaluate((hidden) => {
      Object.defineProperty(document, "hidden", { configurable: true, get: () => hidden });
      document.dispatchEvent(new Event("visibilitychange"));
    }, hidden);
  const meter = page.locator("#inputs .strip").first().locator(".level").first();
  const opened = streams.length;
  await show(true);
  await page.waitForTimeout(300);
  check("a hidden page closes its stream", streamEnds.length === 1, String(streamEnds.length));
  const frozen = await meter.textContent();
  await page.waitForTimeout(3500); // Longer than the first two pauses of a retry.
  check("and does not ask again while hidden", streams.length === opened, `${streams.length - opened} new`);
  check("and the levels hold still", (await meter.textContent()) === frozen);
  check("and does not call a closed stream an error",
    !(await page.locator("#notice").textContent()).includes("does not answer"));
  await show(false);
  await page.waitForTimeout(600);
  check("a page seen again opens it at once", streams.length === opened + 1, String(streams.length - opened));
  const live = new Set();
  for (let i = 0; i < 10; i += 1) {
    live.add(await meter.textContent());
    await page.waitForTimeout(150);
  }
  check("and the levels move again", live.size > 2, [...live].join(" | "));

  // Asks past the page, like another client: what a slider then shows came through the state.
  const setOutside = (address, value) =>
    page.evaluate(
      async ({ address, value }) => {
        const token = sessionStorage.getItem("pult.session");
        const reply = await fetch("/api/pult/ops", {
          method: "POST",
          headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" },
          body: JSON.stringify({ op: "set", address, value }),
        });
        return reply.status;
      },
      { address, value },
    );
  const follows = async (slider, value) => {
    for (let tries = 0; tries < 50; tries += 1) {
      if ((await slider.inputValue()) === value) {
        return true;
      }
      await new Promise((done) => setTimeout(done, 100));
    }
    return false;
  };

  // The one knob of gate and compressor, each to its own address and back through the state.
  for (const [what, word, address] of [
    ["Gate", "gate", "input/1/gate"],
    ["Compressor", "comp", "input/1/comp"],
  ]) {
    const knob = page.getByRole("slider", { name: `${what} of CABLE` });
    check(`the ${word} starts off`, (await knob.inputValue()) === "0");
    await knob.fill("4");
    await page.waitForFunction(
      (text) => document.getElementById("notice").textContent.includes(text),
      `${word} 4.0`,
    );
    check(`the ${word} arrives`, true);
    const status = await setOutside(address, 7);
    check(`the ${word} follows another client`, status === 200 && (await follows(knob, "7")));
    await setOutside(address, 0);
    check(`the ${word} goes off again`, await follows(knob, "0"));
  }

  // Let go where it started: a browser fires no change then, and the slider follows all the same.
  const knob = page.getByRole("slider", { name: "Compressor of CABLE" });
  await knob.scrollIntoViewIfNeeded();
  const box = await knob.boundingBox();
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + 8, y);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2, y, { steps: 4 });
  await page.mouse.move(box.x + 8, y, { steps: 4 });
  await page.mouse.up();
  await setOutside("input/1/comp", 3);
  check("a slider let go where it started still follows", await follows(knob, "3"));
  await setOutside("input/1/comp", 0);
  await follows(knob, "0");

  // The single values open beside the knobs; the knob says so, and its next turn replaces them.
  const threshold = page.getByRole("slider", { name: "Gate threshold of CABLE" });
  check("the single values start closed", (await threshold.count()) === 0);
  // The summary by its element: which role it has differs between browsers.
  await page.locator("summary[aria-label^='Single values of CABLE']").click();
  await threshold.waitFor();
  const gateKnob = page.getByRole("slider", { name: "Gate of CABLE" });
  check("the knob says off", (await gateKnob.getAttribute("aria-valuetext")) === "off");
  await threshold.fill("-40");
  await page.waitForFunction(() =>
    document.getElementById("notice").textContent.includes("gate threshold"),
  );
  check("a single value arrives", true);
  const saysOwn = (own) =>
    page.waitForFunction(
      (want) =>
        (document.querySelector("[aria-label^='Gate of CABLE']").getAttribute("aria-valuetext") ===
          "own") ===
        want,
      own,
    );
  await saysOwn(true);
  check("the knob says own", true);
  const ratio = page.getByRole("slider", { name: "Comp ratio of CABLE" });
  await setOutside("input/1/comp/ratio", 20);
  check("a ratio follows another client", await follows(ratio, "1"));
  await gateKnob.fill("2");
  await page.waitForFunction(() =>
    document.getElementById("notice").textContent.includes("replaces its own values"),
  );
  await saysOwn(false);
  check("the turn of the knob replaces them and says so", true);
  check("the value goes where the knob has it", await follows(threshold, "-52"));
  // With the knob at 0 there is nothing to turn down: the button takes them away.
  await setOutside("input/1/gate", 0);
  await setOutside("input/1/gate/threshold", -40);
  await saysOwn(true);
  const back = page.locator("button[aria-label^='Back to the knobs: CABLE']");
  await back.click();
  await saysOwn(false);
  await back.waitFor({ state: "detached" });
  check("and leaves the focus where it was opened",
    await page.evaluate(() => document.activeElement.matches(".singles summary")));
  check("the button gives both back to their knobs",
    (await gateKnob.getAttribute("aria-valuetext")) === "off" &&
      (await page.getByRole("slider", { name: "Compressor of CABLE" }).getAttribute("aria-valuetext")) === "off");

  // The switch of a limiter comes back through the state too.
  const limit = page.getByRole("button", { name: "LIM of A1" });
  check("the limiter starts on", (await limit.getAttribute("aria-pressed")) === "true");
  await limit.click();
  await page.waitForFunction(
    () => document.querySelector("#buses .strip .limit").getAttribute("aria-pressed") === "false",
  );
  check("the limiter switches", true);
  await limit.click();
  await page.waitForFunction(
    () => document.querySelector("#buses .strip .limit").getAttribute("aria-pressed") === "true",
  );

  // So does mono, which the state leaves out while a bus is stereo.
  const mono = page.getByRole("button", { name: "Mono of A1" });
  const saysMono = (on) => page.waitForFunction(
    (wanted) => document.querySelector("#buses .strip .mono").getAttribute("aria-pressed") === wanted,
    String(on),
  );
  check("a bus starts in stereo", (await mono.getAttribute("aria-pressed")) === "false");
  await mono.click();
  await saysMono(true);
  await mono.click();
  await saysMono(false);
  check("the mono button switches there and back", true);

  // A recording is shown and can be ended here; nothing on the page starts one.
  const stopRecording = page.getByRole("button", { name: "Stop recording A2" });
  check("a recording is shown", (await page.locator("#buses .recording:visible").allTextContents())
    .join("|").startsWith("Recording 0"));
  check("a bus that is not recorded offers nothing", (await page.getByRole("button", { name: "recording" }).count()) === 1);
  await stopRecording.click();
  await stopRecording.waitFor({ state: "hidden" });
  check("the recording ends from here", true);

  // The switch of an equalizer comes back through the state too.
  const eq = page.getByRole("button", { name: "EQ of A1" });
  check("the equalizer starts on", (await eq.getAttribute("aria-pressed")) === "true");
  await eq.click();
  await page.waitForFunction(
    () => document.querySelector("#buses .strip .eq").getAttribute("aria-pressed") === "false",
  );
  check("the equalizer switches", true);
  await eq.click();
  await page.waitForFunction(
    () => document.querySelector("#buses .strip .eq").getAttribute("aria-pressed") === "true",
  );

  // A scene.
  await page.getByRole("button", { name: "Abend", exact: true }).click();
  await page.waitForFunction(() =>
    document.getElementById("notice").textContent.includes("scene Abend"),
  );
  await page.waitForFunction(
    () => document.querySelector("#inputs .strip input").value === "-12",
  );
  check("a scene arrives and moves the fader", true);

  // A refusal is shown as the mixer said it: taking an input off its only bus.
  const refused = await page.evaluate(async () => {
    const token = sessionStorage.getItem("pult.session");
    const reply = await fetch("/api/pult/ops", {
      method: "POST",
      headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" },
      body: JSON.stringify({ op: "set", address: "matrix/1/A1", value: false }),
    });
    return reply.status;
  });
  check("a refusal is a refusal", refused === 422, String(refused));

  // Another use of the link changes nothing: the session stays.
  await page.goto(link);
  await page.locator("#inputs .strip").first().waitFor();
  check("a used link leaves a living session", (await page.locator("#mixer").isVisible()));
  problems.length = 0; // The refused exchange of that link.

  // A reload keeps the session, and the policy holds.
  await page.reload();
  await page.locator("#inputs .strip").first().waitFor();
  const policy = (await page.request.get(`${origin}/`)).headers()["content-security-policy"];
  check("the page has the strict policy", policy.includes("script-src 'self'") &&
    policy.includes("require-trusted-types-for 'script'"), policy);
  const blocked = await page.evaluate(() => {
    try {
      document.body.insertAdjacentHTML("beforeend", "<b>x</b>");
      return false;
    } catch {
      return true;
    }
  });
  check("a string as markup is refused", blocked);
  problems.length = 0; // The refusal just provoked.

  // A state of the stub below: the stream answered with what the test says, in a narrow window.
  const longName = "x".repeat(90);
  const stub = async (state) => {
    await page.route("**/api/pult/stream", (route) =>
      route.fulfill({
        status: 200,
        contentType: "text/event-stream",
        body: `event: state\ndata: ${JSON.stringify(state)}\n\n`,
      }),
    );
    await page.reload();
  };
  const bare = { elapsed_s: 3725, dropouts_per_hour: 0, glitches: 0, scenes: [], inputs: [], buses: [] };
  await page.setViewportSize({ width: 320, height: 640 });
  await stub({ ...bare, profile: `${longName}.toml`, scenes: [longName] });
  await page.locator("#route").waitFor();
  await page.waitForFunction(() => !document.getElementById("mixer").hidden);
  check("no inputs say so", await page.locator("#inputs-empty").isVisible());
  check("no buses say so", await page.locator("#buses-empty").isVisible());
  check("long names of a profile and a scene wrap", await page.evaluate(
    () => document.documentElement.scrollWidth <= document.documentElement.clientWidth));
  await page.unroute("**/api/pult/stream");
  await stub({
    ...bare,
    rate_questions: [
      { target: "input/2", label: "[2] Mic", was: { rate: 48000, channels: 2 }, now: { rate: 44100, channels: 2 } },
      { target: "bus/A4", label: "A4 Desk", was: { rate: 48000, channels: 2 }, now: { rate: 96000, channels: 2 },
        declined: true },
      { target: "bus/A5", label: "A5 Head", was: { rate: 48000, channels: 2 }, now: { rate: 44100, channels: 2 } },
    ],
    inputs: [{ number: 1, name: longName, label: null, present: true, buses: [longName], peak_db: null,
      gain_db: 0, muted: false },
    { number: 2, name: "Mic", label: null, present: false, buses: ["A1"], peak_db: null, gain_db: 0, muted: false }],
    buses: [{ name: "A1", label: longName, device: longName, backup_for: longName, present: true, peak_db: null,
      gain_db: 0, muted: false, eq_on: false, limit_on: false },
    { name: "A2", label: null, device: "Realtek", backup_for: "Focusrite", present: true, peak_db: null, gain_db: 0,
      muted: false, muted_by: ["Band"], eq_on: false, limit_on: false },
    { name: "A3", label: null, device: "Own", present: true, peak_db: null, gain_db: 0, muted: false, eq_on: false,
      limit_on: false },
    { name: "A4", label: null, device: "Desk", present: false, peak_db: null, gain_db: 0, muted: false, eq_on: false,
      limit_on: false },
    { name: "A5", label: null, device: "Realtek", backup_for: "Head", present: true, peak_db: null, gain_db: 0,
      muted: false, eq_on: false, limit_on: false }],
  });
  await page.locator("#inputs .strip").first().waitFor();
  check("a pult without VCAs shows no section for them", await page.locator("#vcas-section").isHidden());
  check("a strip with nothing to say hides the empty text", await page.locator("#inputs-empty").isHidden());
  const details = await page.locator("#buses .strip .detail").allTextContents();
  check("a bus on its backup says so and names its own device",
    details[0] === `${longName} (backup for ${longName})`, details[0]);
  check("also while a VCA mutes it, and the mute button names only the VCA",
    details[1] === "Muted by VCA Band (backup for Focusrite)" &&
    (await page.locator("#buses .strip").nth(1).locator('[title="Muted by VCA Band"]').count()) === 1, details[1]);
  check("a bus on its own device says nothing of a backup", details[2] === "Own", details[2]);
  check("a device in another format that got a no says so", details[3] === "Desk (stays away at 96000 Hz)", details[3]);
  check("a bus on its backup says that its own one waits",
    details[4] === "Realtek (backup for Head, which waits at 44100 Hz)", details[4]);
  const mic = await page.locator("#inputs .strip .detail").nth(1).textContent();
  check("and one that waits for an answer, which only the PC gives", mic === "to A1 (waits at 44100 Hz)", mic);
  check("long names of a device and a bus wrap", await page.evaluate(
    () => document.documentElement.scrollWidth <= document.documentElement.clientWidth));
  await page.unroute("**/api/pult/stream");
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.reload();
  await page.locator("#inputs .strip").first().waitFor();
  problems.length = 0;

  // Numbers and the clock in the notation of the browser: English and German, with and without
  // Intl.DurationFormat (the clock must read the same without it).
  const numbered = {
    elapsed_s: 3725.4, dropouts_per_hour: 1.25, glitches: 2, scenes: [], profile: null,
    inputs: [{ number: 1, name: "CABLE", label: null, present: true, buses: ["A1"], peak_db: -3.04,
      gain_db: -0.04, muted: false }],
    buses: [],
  };
  for (const [locale, withDuration, point] of [["en-US", true, "."], ["en-US", false, "."], ["de-DE", true, ","]]) {
    const own = await browser.newContext({ locale });
    await own.addInitScript((withDuration) => {
      sessionStorage.setItem("pult.session", "stubbed");
      if (!withDuration) {
        delete Intl.DurationFormat;
      }
    }, withDuration);
    const view = await own.newPage();
    await view.route("**/api/pult/stream", (route) =>
      route.fulfill({
        status: 200,
        contentType: "text/event-stream",
        body: `event: state\ndata: ${JSON.stringify(numbered)}\n\n`,
      }));
    await view.goto(`${origin}/`);
    await view.locator("#inputs .strip").first().waitFor();
    const health = await view.locator("#health").textContent();
    const level = await view.locator("#inputs .strip .level").first().textContent();
    const gain = await view.locator("#inputs .strip .level").nth(1).textContent();
    const what = `${locale}${withDuration ? "" : " without DurationFormat"}`;
    check(`${what}: the clock reads h:mm:ss`, health.includes("1:02:05,") || health.includes("1:02:05 "), health);
    check(`${what}: tenths in the notation of the language`,
      health.includes(`1${point}3 dropouts`) && new RegExp(`^[-\u2212]3\\${point}0 dB$`).test(level),
      `${health} | ${level}`);
    check(`${what}: a rounded zero has no sign`, gain === `0${point}0 dB`, gain);
    await own.close();
  }

  // What is hit is big enough: 24 px with a pointer, 44 px where a finger does it.
  const targets = () =>
    page.evaluate(() =>
      [...document.querySelectorAll("#mixer button:not(.more), #mixer input[type=range]")].map((node) => {
        const box = node.getBoundingClientRect();
        return [node.getAttribute("aria-label") ?? node.textContent, box.width, box.height];
      }),
    );
  check("with a pointer a strip shows everything and has nothing to open", await page.evaluate(() =>
    [...document.querySelectorAll(".more")].every((node) => node.offsetParent === null) &&
    document.querySelector(".extra input").offsetParent !== null));
  const small = (list, least) => list.filter(([, w, h]) => w < least || h < least).map(([n]) => n);
  check("buttons and sliders are 24 px or more", small(await targets(), 24).length === 0,
    small(await targets(), 24).join(", "));
  const touch = await browser.newContext({ hasTouch: true, isMobile: true, viewport: { width: 390, height: 800 } });
  await touch.addInitScript(() => sessionStorage.setItem("pult.session", "stubbed"));
  const fingers = await touch.newPage();
  await fingers.route("**/api/pult/stream", (route) =>
    route.fulfill({
      status: 200,
      contentType: "text/event-stream",
      body: `event: state\ndata: ${JSON.stringify({ ...numbered, scenes: ["Abend"],
        inputs: [{ ...numbered.inputs[0], gate: 0, comp: 0 }],
        buses: [{ name: "A1", label: null, device: "d", present: true, peak_db: null, gain_db: 0, muted: false,
          eq_on: false, limit_on: false, recording: { seconds: 5, file: "A1.wav" } }] })}\n\n`,
    }));
  await fingers.goto(`${origin}/`);
  await fingers.locator("#buses .strip").first().waitFor();
  check("a phone shows a recording without opening the strip",
    await fingers.getByRole("button", { name: "Stop recording A1" }).isVisible());
  check("a touch screen is asked as one", await fingers.evaluate(() => matchMedia("(pointer: coarse)").matches));
  check("there a strip shows its fader and its mute", await fingers.evaluate(() =>
    [...document.querySelectorAll(".extra")].every((node) => getComputedStyle(node).display === "none")));
  for (const more of await fingers.locator(".more").all()) {
    await more.tap();
    check("More opens the rest", (await more.getAttribute("aria-expanded")) === "true");
  }
  const reach = await fingers.evaluate(() =>
    [...document.querySelectorAll("#mixer button, #mixer input[type=range]")].map((node) => {
      const box = node.getBoundingClientRect();
      return [node.getAttribute("aria-label") ?? node.textContent, box.width, box.height];
    }));
  check("on a touch screen they are 44 px or more", small(reach, 43.5).length === 0, small(reach, 43.5).join(", "));
  await touch.close();

  // The deck under a finger, against the hub itself, with the touches a screen makes.
  const session = await page.evaluate(() => sessionStorage.getItem("pult.session"));
  const phone = await browser.newContext({ hasTouch: true, isMobile: true, viewport: { width: 390, height: 700 } });
  await phone.addInitScript((session) => {
    sessionStorage.setItem("pult.session", session);
    window.locks = { asked: 0, held: 0 };
    Object.defineProperty(navigator, "wakeLock", {
      value: {
        request: async () => {
          window.locks.asked += 1;
          if (window.refuseLock) {
            throw new DOMException("refused", "NotAllowedError");
          }
          window.locks.held += 1;
          return { release: async () => { window.locks.held -= 1; } };
        },
      },
    });
  }, session);
  const deck = await phone.newPage();
  deck.on("pageerror", (error) => problems.push(String(error)));
  const sent = [];
  deck.on("request", (request) => {
    if (request.url().endsWith("/api/pult/ops")) {
      sent.push(request.postDataJSON());
    }
  });
  await deck.goto(`${origin}/`);
  await deck.locator("#buses .strip").first().waitFor();
  const cdp = await phone.newCDPSession(deck);
  const finger = (type, x, y) =>
    cdp.send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x, y }] });
  const pause = (ms) => deck.waitForTimeout(ms);
  const fader = deck.getByRole("slider", { name: "Gain of CABLE" });
  const shownGain = async () => Number(await fader.inputValue());
  const place = async () => {
    const box = await fader.boundingBox();
    return { left: box.x, width: box.width, y: box.y + box.height / 2 };
  };
  await setOutside("input/1/gain", -20);
  await follows(fader, "-20");
  let at = await place();
  await shot("phone", deck);
  // The single values fit a phone too, and closing them puts everything back.
  await deck.locator("button.more[aria-label^='More of CABLE']").tap();
  const singles = deck.locator("summary[aria-label^='Single values of CABLE']");
  await singles.tap();
  await deck.getByRole("slider", { name: "Comp make-up of CABLE" }).waitFor();
  check("the open single values fit the phone",
    await deck.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await shot("phone-singles", deck);
  await singles.tap();
  await deck.locator("button.more[aria-label^='More of CABLE']").tap();
  await deck.evaluate(() => scrollTo(0, 0));
  at = await place();

  await deck.touchscreen.tap(at.left + at.width * 0.95, at.y);
  await pause(400);
  check("a tap on a fader changes nothing", sent.length === 0 && (await shownGain()) === -20, JSON.stringify(sent));

  await finger("touchStart", at.left + at.width * 0.8, at.y);
  for (let step = 1; step <= 12; step += 1) {
    await finger("touchMove", at.left + at.width * 0.8 + step, at.y - step * 15);
    await pause(16);
  }
  await finger("touchEnd");
  await pause(400);
  check("a finger that scrolls over a fader scrolls", (await deck.evaluate(() => scrollY)) > 50,
    String(await deck.evaluate(() => scrollY)));
  check("and changes nothing", sent.length === 0 && (await shownGain()) === -20, JSON.stringify(sent));
  await deck.evaluate(() => scrollTo(0, 0));
  await pause(200);

  // A slow drag to the right, away from the thumb: the value goes on from where it stood.
  at = await place();
  await finger("touchStart", at.left + 20, at.y);
  for (let step = 1; step <= 50; step += 1) {
    await finger("touchMove", at.left + 20 + step * 2, at.y);
    await pause(20);
  }
  const inHand = await shownGain();
  // 100 px, of which the first ones only tell the fader from the page.
  const wentBy = ((inHand + 20) / 120) * at.width;
  check("a drag moves the value by what the finger goes", wentBy > 80 && wentBy <= 100, `${wentBy} px`);
  check("a fader has the width of its strip", at.width > 300, `${at.width} px`);
  await finger("touchEnd");
  await pause(500);
  // The browser's own clock: the event of a request reaches Node late on a busy machine, by a different time each.
  const starts = await deck.evaluate(() => performance.getEntriesByType("resource")
    .filter((entry) => entry.name.endsWith("/api/pult/ops")).map((entry) => entry.startTime));
  const spaces = starts.slice(1).map((start, i) => Math.round(start - starts[i]));
  check("it is heard while it moves, at most five times a second",
    starts.length === sent.length && sent.length >= 3 && spaces.every((ms) => ms >= 180), spaces.join(" "));
  check("each step glides", sent.every((op) => op.ramp_ms === 200));
  check("the last value goes out", sent.at(-1)?.value === inHand && (await shownGain()) === inHand,
    `${sent.at(-1)?.value} / ${inHand}`);
  check("words at the edge move no fader", (await place()).y === at.y);

  // Two fingers on two faders, one of them of a VCA, for 15 s: the hub refuses none of it, and both end where they were let go.
  sent.length = 0;
  const refusals = [];
  const watch = (response) => {
    if (response.url().endsWith("/api/pult/ops") && response.status() !== 200) {
      refusals.push(response.status());
    }
  };
  deck.on("response", watch);
  const second = deck.getByRole("slider", { name: "Gain of Musik" });
  const secondBox = await second.boundingBox();
  const secondY = secondBox.y + secondBox.height / 2;
  const both = (type, x) =>
    cdp.send("Input.dispatchTouchEvent", {
      type,
      touchPoints: x === null ? [] : [{ x, y: at.y, id: 1 }, { x: at.left + at.width - x + at.left, y: secondY, id: 2 }],
    });
  await both("touchStart", at.left + 150);
  const began = Date.now();
  for (let step = 0; Date.now() - began < 15_000; step += 1) {
    await both("touchMove", at.left + 150 + Math.round(60 * Math.sin(step / 8)));
    await pause(30);
  }
  await both("touchMove", at.left + 170);
  await pause(60); // The browser hands moves on with its next frame.
  const ends = [await fader.inputValue(), await second.inputValue()];
  await both("touchEnd", null);
  await pause(1000);
  const perFader = ["input/1/gain", "vca/Musik/gain"].map((address) => sent.filter((op) => op.address === address));
  check("two fingers on two faders are heard for 15 s",
    perFader.every((ops) => ops.length > 45) && refusals.length === 0,
    `${perFader.map((ops) => ops.length).join(" + ")} sent, refused: ${refusals.join(" ")}`);
  check("and both end where they were let go",
    ends[0] !== ends[1] && perFader.every((ops, i) => String(ops.at(-1)?.value) === ends[i]) &&
    (await fader.inputValue()) === ends[0] && (await second.inputValue()) === ends[1],
    `let go ${ends}, sent ${perFader.map((ops) => ops.at(-1)?.value)}, shown ${[await fader.inputValue(), await second.inputValue()]}`);
  deck.off("response", watch);

  // Let go right after the last move, well inside the pause after the one before.
  sent.length = 0;
  await finger("touchStart", at.left + 200, at.y);
  await finger("touchMove", at.left + 185, at.y);
  await finger("touchMove", at.left + 180, at.y);
  await pause(40);
  await finger("touchMove", at.left + 100, at.y);
  await finger("touchEnd");
  const letGoAt = await shownGain();
  await pause(600);
  check("let go inside the pause the last value goes out all the same",
    sent.length === 2 && sent.at(-1).value === letGoAt && (await shownGain()) === letGoAt,
    `${JSON.stringify(sent)} / ${letGoAt}`);

  // The connection breaks with the fader in the hand.
  const before2 = letGoAt;
  await deck.route("**/api/pult/**", (route) => route.abort());
  await finger("touchStart", at.left + 60, at.y);
  await finger("touchMove", at.left + 75, at.y);
  await finger("touchMove", at.left + 140, at.y);
  await deck.waitForFunction(() => document.body.classList.contains("offline"));
  const words = await deck.locator("#notice").textContent();
  check("a lost connection says so", words.startsWith("Not connected") && words.includes("may not have happened"), words);
  check("in large type", await deck.evaluate(() => parseFloat(getComputedStyle(document.getElementById("notice")).fontSize) >= 18));
  check("the fader shows what the mixer last said", (await shownGain()) === before2, String(await shownGain()));
  check("the screen may go dark", (await deck.evaluate(() => window.locks.held)) === 0);
  await shot("phone-offline", deck);
  sent.length = 0;
  const muteOnDeck = deck.getByRole("button", { name: "Mute CABLE" });
  const wasMuted = await muteOnDeck.getAttribute("aria-pressed");
  await deck.evaluate(() => document.querySelector("#inputs .strip button").click());
  await finger("touchMove", at.left + 180, at.y);
  await pause(300);
  check("without a connection a mute stays as it is, and nothing is sent",
    (await muteOnDeck.getAttribute("aria-pressed")) === wasMuted && sent.length === 0, JSON.stringify(sent));
  await deck.unroute("**/api/pult/**");
  await deck.waitForFunction(() => !document.body.classList.contains("offline"), null, { timeout: 10_000 });
  check("back again the words go", (await deck.locator("#notice").textContent()) === "");
  await finger("touchMove", at.left + 220, at.y);
  await finger("touchMove", at.left + 260, at.y);
  await finger("touchEnd");
  await pause(500);
  check("the finger that was down all the time holds nothing any more",
    sent.length === 0 && (await shownGain()) === before2, JSON.stringify(sent));
  await finger("touchStart", at.left + 60, at.y);
  await finger("touchMove", at.left + 75, at.y);
  await finger("touchMove", at.left + 95, at.y);
  await finger("touchEnd");
  await pause(500);
  check("a new touch moves it again", sent.length >= 1 && (await shownGain()) > before2,
    `${JSON.stringify(sent)} ${before2} / ${await shownGain()}, y ${at.y} / ${(await place()).y}, ${await deck.locator("#notice").textContent()}`);

  // A mouse on the same screen, let go beside the fader before it moved it.
  at = await place();
  await deck.mouse.move(at.left + 60, at.y);
  await deck.mouse.down();
  await deck.mouse.move(at.left + 60, at.y + 60, { steps: 6 });
  await deck.mouse.up();
  await setOutside("input/1/gain", -9);
  check("a mouse let go beside the fader holds nothing", await follows(fader, "-9"));

  // The screen stays on while the deck is live and seen, and only then.
  const locks = () => deck.evaluate(() => window.locks);
  const seen1 = await locks();
  check("the screen is kept on", seen1.held === 1, JSON.stringify(seen1));
  const hide = (hidden) =>
    deck.evaluate((hidden) => {
      Object.defineProperty(document, "hidden", { configurable: true, get: () => hidden });
      document.dispatchEvent(new Event("visibilitychange"));
    }, hidden);
  await hide(true);
  await pause(300);
  check("not while the page is hidden", (await locks()).held === 0);
  await hide(false);
  await pause(800);
  const seen2 = await locks();
  check("seen again it is asked for anew", seen2.held === 1 && seen2.asked === seen1.asked + 1, JSON.stringify(seen2));
  await deck.evaluate(() => { window.refuseLock = true; });
  await hide(true);
  await pause(300);
  await hide(false);
  await pause(800);
  check("a browser that refuses changes nothing else", (await locks()).held === 0 &&
    (await deck.locator("#notice").textContent()) === "" && (await deck.locator("#mixer").isVisible()));
  await phone.close();
  await setOutside("input/1/gain", 0);

  // A hub that does not answer is asked less and less often: gaps of about 1, 2, 4 s.
  const asked = [];
  await page.route("**/api/pult/stream", (route) => {
    asked.push(Date.now());
    return route.fulfill({ status: 503, body: "" });
  });
  await page.reload();
  await page.waitForFunction(() => document.getElementById("notice").textContent.includes("does not answer"));
  while (asked.length < 4) {
    await page.waitForTimeout(250);
  }
  const gaps = asked.slice(1).map((time, i) => time - asked[i]);
  check("the first retry is quick", gaps[0] >= 900 && gaps[0] < 1800, gaps.join(" "));
  check("a hub that stays away is asked less often", gaps[1] >= gaps[0] * 1.6 && gaps[2] >= gaps[1] * 1.6,
    gaps.join(" "));
  await page.unroute("**/api/pult/stream");
  await page.reload();
  await page.locator("#inputs .strip").first().waitFor();
  problems.length = 0; // The refusals above.

  // axe in both themes: as the page is, with a button under the pointer, and with one focused from the keyboard
  // (the colours of pult come from palette.css, generated from its icon: the accent, the hover and the focus ring
  // are all its own).
  const axe = async (what) => {
    const { violations } = await new AxeBuilder({ page }).analyze();
    check(`axe, ${what}`, violations.length === 0,
      JSON.stringify(violations.map((v) => [v.id, v.nodes.map((n) => n.target)])));
  };
  for (const colorScheme of ["light", "dark"]) {
    await page.emulateMedia({ colorScheme });
    await page.getByRole("button", { name: "Laut", exact: true }).click();
    await page.waitForTimeout(200);
    await axe(colorScheme);
    await page.locator("#inputs .strip button").first().hover();
    await axe(`${colorScheme}, hover`);
    // Axe is content with a button that does not react, so the colours are compared here.
    await page.mouse.move(0, 0);
    const plain = page.getByRole("button", { name: "Laut", exact: true });
    const filled = page.getByRole("button", { name: "EQ of A1" });
    const look = (button, property) =>
      button.evaluate((node, name) => getComputedStyle(node)[name], property);
    const plainBorder = await look(plain, "borderTopColor");
    const filledFill = await look(filled, "backgroundColor");
    await plain.hover();
    check(`${colorScheme}: a button shows the pointer`,
      (await look(plain, "borderTopColor")) !== plainBorder);
    await filled.hover();
    check(`${colorScheme}: a pressed button shows the pointer`,
      (await look(filled, "backgroundColor")) !== filledFill);
    await axe(`${colorScheme}, hover on a pressed button`);
    await filled.focus();
    await axe(`${colorScheme}, hover and focus on a pressed button`);
    await page.mouse.move(0, 0);
    await page.locator("#inputs .strip button").first().focus();
    await page.keyboard.press("Shift+Tab");
    await page.keyboard.press("Tab");
    await axe(`${colorScheme}, focus`);
    await shot(colorScheme);
  }

  // The hub goes: the page says so.
  hub.stdin.end("\n");
  await page.getByText("pult does not answer").waitFor({ timeout: 10_000 });
  check("an ended route is told", true);
  problems.length = 0; // Connection errors of the retries are what ending looks like.
  for (const colorScheme of ["light", "dark"]) {
    await page.emulateMedia({ colorScheme });
    await axe(`${colorScheme}, problem notice`);
    await shot(`${colorScheme}-problem`);
  }
  problems.length = 0;

  check("no error in the page", problems.length === 0, problems.join(" | "));
  check("nothing leaves this origin", away.length === 0, away.join(" | "));
} catch (error) {
  check("the run", false, String(error));
} finally {
  await browser.close();
  hub.kill();
  rmSync(config, { recursive: true, force: true });
}
console.log(failed.length === 0 ? "all fine" : `${failed.length} failed`);
process.exit(failed.length === 0 ? 0 : 1);
