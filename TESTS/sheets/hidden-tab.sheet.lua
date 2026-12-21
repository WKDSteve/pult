-- A tab nobody sees: the remote control closes its stream and opens it again when it is seen, against the demo hub.
--   testing sheets step hidden-tab --headed
-- That the stream is really closed is asked of the hub, not of the page: a session has four streams (docs/CONTROL.md).
-- With the page seen a fourth one beside it is refused; once it is hidden there is room for it. A sheet has one tab,
-- so "hidden" is what the browser would say of it (`document.hidden` and its event), as in tools/page-check.mjs.

-- Test helpers in the page: `hold(n)` opens n streams of this session and gives their statuses, `release()` closes them,
-- `see(yes)` shows or hides the tab, `asked` counts the streams the page itself asks for (it only counts, the request
-- goes out unchanged).
local helpers = [[(() => {
  const real = window.fetch.bind(window);
  const t = { asked: 0, held: [] };
  window.fetch = (url, init) => {
    if (String(url).endsWith("/stream")) t.asked += 1;
    return real(url, init);
  };
  t.hold = async (n) => {
    const statuses = [];
    for (let i = 0; i < n; i += 1) {
      const stop = new AbortController();
      const headers = { Authorization: "Bearer " + sessionStorage.getItem("pult.session") };
      const reply = await real("/api/pult/stream", { headers, signal: stop.signal });
      if (reply.ok) t.held.push(stop); else stop.abort();
      statuses.push(reply.status);
    }
    return statuses.join(" ");
  };
  t.release = () => { t.held.splice(0).forEach((stop) => stop.abort()); return true; };
  t.see = (yes) => {
    Object.defineProperty(document, "hidden", { configurable: true, get: () => !yes });
    document.dispatchEvent(new Event("visibilitychange"));
    return true;
  };
  t.level = () => document.querySelector("#inputs .strip meter").value;
  window.__t = t;
  return true;
})()]]

-- How many different levels the first input shows within `ms`.
local function levels_within(ms)
  return ("(async () => { const seen = new Set(); const end = performance.now() + %d;"):format(ms)
    .. " while (performance.now() < end) { seen.add(__t.level()); await new Promise((r) => setTimeout(r, 50)); }"
    .. " return seen.size })()"
end

return {
  id = "pult.hidden-tab",
  feature = "pult.remote",
  task = "pult/abnahme-runde-pult-in-der-echten-app-im-browser-und-an",
  title = "pult: a hidden tab closes its stream, a tab seen again opens it at once",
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
    { measure = levels_within(1500), name = "levels while seen", min = 3, timeout = 5000, note = "the levels move" },
    {
      expect = "__t.hold(4).then((s) => s === '200 200 200 429')",
      note = "the page has one of the four streams: three more fit, the next is refused",
    },
    { expect = "__t.see(false)", note = "the tab is hidden" },
    {
      wait = "__t.hold(1).then((s) => s === '200')",
      timeout = 5000,
      note = "the hub has room for a fourth: the page has closed its own",
    },
    { expect = "__t.release()", note = "the sheet lets go of its streams" },
    { measure = levels_within(3500), name = "levels while hidden", max = 1, timeout = 8000, note = "they stand still" },
    { expect = "__t.asked === 0", note = "and nothing was asked for, longer than the first two retries take" },
    {
      expect = "!document.getElementById('notice').textContent.includes('does not answer')",
      note = "a stream closed on purpose is no error",
    },
    { expect = "__t.see(true)", note = "the tab is seen again" },
    { wait = "__t.asked === 1", timeout = 500, note = "the stream is asked for at once, not after a retry" },
    { measure = levels_within(1500), name = "levels seen again", min = 3, timeout = 5000, note = "the levels move" },
    { expect = "__t.asked === 1", note = "with that one stream" },
  },
}
