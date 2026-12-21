-- The remote control loses its stream and finds it again by itself, against the demo hub.
--   testing sheets step reconnect --headed
-- No stand-in answers here: the sheet takes all four streams a session has (docs/CONTROL.md) while the tab is hidden,
-- so the hub itself refuses the page (429) until the sheet lets go. The first round runs in real time. The second one
-- looks at the pace up to its limit of 30 s: the pauses are noted as the page asks for them and waited a hundred times
-- faster, else this sheet would take minutes.

-- Test helpers in the page: `block()` takes every stream while the tab is hidden and shows it again, `release()` lets go,
-- `asked` counts the streams the page asks for (the request goes out unchanged), `hurry()` notes and shortens the pauses
-- between the retries (a second up to under the 45 s after which a silent stream counts as dead).
local helpers = [[(() => {
  const real = window.fetch.bind(window);
  const later = window.setTimeout.bind(window);
  const t = { asked: 0, held: [], pauses: [] };
  window.fetch = (url, init) => {
    if (String(url).endsWith("/stream")) t.asked += 1;
    return real(url, init);
  };
  const see = (yes) => {
    Object.defineProperty(document, "hidden", { configurable: true, get: () => !yes });
    document.dispatchEvent(new Event("visibilitychange"));
  };
  t.block = async () => {
    see(false);
    const end = performance.now() + 4000;
    while (t.held.length < 4 && performance.now() < end) {
      const stop = new AbortController();
      const headers = { Authorization: "Bearer " + sessionStorage.getItem("pult.session") };
      const reply = await real("/api/pult/stream", { headers, signal: stop.signal });
      if (reply.ok) t.held.push(stop); else await new Promise((r) => later(r, 50));
    }
    t.asked = 0;
    see(true);
    return t.held.length === 4;
  };
  t.release = () => { t.held.splice(0).forEach((stop) => stop.abort()); return true; };
  t.hurry = () => {
    window.setTimeout = (run, ms, ...rest) => {
      if (ms < 1000 || ms >= 45000) return later(run, ms, ...rest);
      t.pauses.push(ms);
      return later(run, ms / 100, ...rest);
    };
    return true;
  };
  t.lost = () => document.getElementById("notice").textContent.startsWith("pult does not answer");
  window.__t = t;
  return true;
})()]]

-- Whether the levels of the first input take three values within two seconds.
local moving = "(async () => { const seen = new Set(); const end = performance.now() + 2000;"
  .. " while (seen.size < 3 && performance.now() < end) {"
  .. " seen.add(document.querySelector('#inputs .strip meter').value); await new Promise((r) => setTimeout(r, 50)); }"
  .. " return seen.size >= 3 })()"

return {
  id = "pult.reconnect",
  feature = "pult.remote",
  task = "pult/abnahme-runde-pult-in-der-echten-app-im-browser-und-an",
  title = "pult: a page that lost its stream asks again, ever more slowly up to 30 s, and comes back by itself",
  engine = "browser",
  app = "demo-hub",
  sizes = { { cols = 1000, rows = 800 } },
  steps = {
    { open = "${link}", note = "the link out of the terminal" },
    {
      wait = "document.querySelectorAll('#inputs .strip meter').length === 3",
      timeout = 10000,
      note = "paired: a meter per input",
    },
    { expect = helpers, note = "the helpers of this sheet" },
    { expect = "__t.block()", note = "every stream of the session is taken, the page is refused" },
    { wait = "__t.lost()", timeout = 2000, note = "the page says that pult does not answer" },
    { shot = "lost" },
    { wait = "__t.asked >= 3", timeout = 6000, note = "it asks again by itself, twice within about four seconds" },
    { expect = "__t.lost()", note = "still refused, still said" },
    { expect = "__t.release()", note = "there is room again" },
    { wait = "!__t.lost()", timeout = 8000, note = "the next retry gets through and the message goes" },
    { expect = moving, note = "the levels move again" },
    { click = "role=button[name=/^Mute CABLE/]", note = "and the controls work" },
    { wait = "document.querySelector('#inputs .strip button').getAttribute('aria-pressed') === 'true'" },
    { shot = "back" },
    { click = "role=button[name=/^Mute CABLE/]", note = "and off again: a muted input shows no level" },
    { wait = "document.querySelector('#inputs .strip button').getAttribute('aria-pressed') === 'false'" },
    { expect = "__t.hurry()", note = "from here the pauses are noted and shortened" },
    { expect = "__t.block()", note = "refused once more" },
    { wait = "__t.pauses.length >= 8", timeout = 10000, note = "eight pauses" },
    {
      expect = "[1, 2, 4, 8, 16, 30, 30, 30].every((s, i) =>"
        .. " __t.pauses[i] >= s * 1000 && __t.pauses[i] <= s * 1200)",
      note = "1, 2, 4, 8, 16 s, then every 30 s, each up to a fifth longer",
    },
    { expect = "__t.release()", note = "there is room again" },
    { wait = "!__t.lost()", timeout = 5000, note = "found again after a long absence too" },
    { expect = moving, note = "the levels move again" },
  },
}
