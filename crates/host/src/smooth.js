// What `import { … } from "smooth"` gives. Everything here runs with the script, so it is a convenience and no border: Smooth
// checks every line that arrives.
const native = globalThis.native;
const say = (o) => native.say(JSON.stringify(o));

// ---- The pieces of a view ----------------------------------------------------------------------------------------------

const isProps = (o) => o !== null && typeof o === "object" && !Array.isArray(o) && !(o instanceof Piece);
class Piece {}
const piece = (type, props, children) => {
  const p = Object.assign(new Piece(), props);
  p.type = type;
  if (children) p.children = children;
  return p;
};
const flat = (list, out = []) => {
  for (const c of list) {
    if (c === null || c === undefined || c === false || c === true || c === "") continue;
    if (Array.isArray(c)) flat(c, out);
    else out.push(c instanceof Piece ? c : piece("text", { text: String(c) }));
  }
  return out;
};
const box = (type) => (...args) => {
  const props = isProps(args[0]) ? args.shift() : {};
  return piece(type, props, flat(args));
};
const withText = (type) => (text, props) => piece(type, { ...props, text: text ?? "" });
const withClick = (type, first) => (value, props) => piece(type, { ...(typeof props === "function" ? { onClick: props } : props), [first]: value });

export const Column = box("column");
export const Row = box("row");
export const Grid = box("grid");
export const Card = box("card");
export const Scroll = box("scroll");
export const ListRow = box("list-row");
export const Text = withText("text");
export const Heading = withText("heading");
export const Badge = withText("badge");
export const Button = withClick("button", "text");
export const IconButton = withClick("icon-button", "icon");
export const Icon = (icon, props) => piece("icon", { ...props, icon });
export const AppIcon = (app, props) => piece("app-icon", { ...props, app });
export const Image = (src, props) => piece("image", { ...props, src });
export const Toggle = (props) => piece("toggle", props);
export const Slider = (props) => piece("slider", props);
export const Field = (props) => piece("field", props);
export const Segments = ({ items = [], chosen, ...props }) => piece("segments", { ...props, items: items.map((label, i) => ({ label: String(label), chosen: chosen === i || chosen === label })) });
export const Divider = (props) => piece("divider", props);
export const Spacer = (props) => piece("spacer", props);
export const Progress = (value, props) => piece("progress", { ...props, value });
export const Ring = (value, props) => piece("ring", { ...props, value });
export const Chart = (values, props) => piece("chart", { ...props, values });
export const WindowPicture = (window, props) => piece("window", { ...props, window });
export const Empty = (icon, text, sub) => piece("empty", { icon, text, sub });
export const Canvas = (width, height, draw, props) => {
  const strokes = [];
  const pen = {
    line: (x1, y1, x2, y2, color = "text", width = 1) => strokes.push({ op: "line", from: [x1, y1], to: [x2, y2], color, width }),
    rect: (x, y, w, h, color = "text", { radius = 0, width = 0 } = {}) => strokes.push({ op: "rect", at: [x, y, w, h], color, radius, width }),
    circle: (x, y, r, color = "text", { width = 0 } = {}) => strokes.push({ op: "circle", at: [x, y], r, color, width }),
    arc: (x, y, r, from, to, color = "text", width = 1) => strokes.push({ op: "arc", at: [x, y], r, from, to, color, width }),
    shape: (points, color = "text") => strokes.push({ op: "shape", points, color }),
    text: (x, y, text, color = "text", { size = 13, weight = "regular", align = "start" } = {}) => strokes.push({ op: "text", at: [x, y], text: String(text), color, size, weight, align }),
  };
  draw(pen);
  return piece("canvas", { ...props, width, height, strokes });
};

// ---- From what a script returns to what is sent ------------------------------------------------------------------------

const TEXTS = ["text", "sub", "label", "key", "placeholder", "src", "app"];
const HANDLERS = { onClick: "click", onChange: "change", onSubmit: "submit" };
const plain = (p, handlers) => {
  const o = {};
  for (const k in p) {
    const v = p[k];
    if (v === undefined || v === null) continue;
    if (k === "children") o.children = v.map((c) => plain(c, handlers));
    else if (k in HANDLERS) {
      if (typeof v !== "function") throw new TypeError(`${k} of ${p.type} has to be a function`);
      o[HANDLERS[k]] = handlers.push(v) - 1;
    } else if (TEXTS.includes(k)) o[k] = String(v);
    else o[k] = v;
  }
  return o;
};

const views = new Map();
const answers = new Map();
let seen = new Set();
let started = false;

const show = (view, make) => {
  if (typeof make !== "function") throw new TypeError("a view is made by a function");
  views.set(view, { make, line: "", from: 0, rev: 0, handlers: [] });
};
// A few older ones are kept, for a click on what was still there when the finger went down.
const KEPT = 4;
const draw = (view, v) => {
  const handlers = [];
  const made = v.make(view.startsWith("view:") ? live[view.slice(5)] : undefined);
  const [root = piece("column", {})] = flat([made]);
  const line = JSON.stringify(plain(root, handlers));
  // For a view in place of another: the data it shows, so that an old one is never taken for the answer to new ones.
  const from = view.startsWith("view:") ? (numbers[view.slice(5)] ?? 0) : 0;
  if (line !== v.line || from !== v.from) {
    Object.assign(v, { line, from, rev: v.rev + 1 });
    native.say(`{"say":"view","view":${JSON.stringify(view)},"rev":${v.rev},"after":${from},"root":${line}}`);
  }
  v.handlers[v.rev % KEPT] = { rev: v.rev, all: handlers };
};

/** An island in the bar, with the id it has in extension.toml. */
export const island = (id, make) => show(`island:${id}`, make);
/** What opens when the island of this name is clicked. */
export const panel = (id, make) => show(`panel:${id}`, make);
/** A view of Smooth that is drawn by the extension from now on. It gets the data of that view. */
export const replace = (view, make) => show(`view:${view}`, make);
let searching = null;
/** Results for the search in Start. Gets what was typed, without the prefix, and gives a list or a promise of one. */
export const search = (find) => void (searching = find);

// ---- Time --------------------------------------------------------------------------------------------------------------

let last = 0;
const timers = new Map();
const after = (f, ms, again, args) => {
  const every = Math.max(Number(ms) || 0, again ? 16 : 0);
  timers.set(++last, { f: () => f(...args), at: Date.now() + every, every: again ? every : 0, resting: false });
  return last;
};
globalThis.setTimeout = (f, ms, ...args) => after(f, ms, false, args);
globalThis.setInterval = (f, ms, ...args) => after(f, ms, true, args);
globalThis.clearTimeout = globalThis.clearInterval = (id) => void timers.delete(id);
/** Call this now and then again and again, but only while something of the extension can be seen, unless `always` is set. */
export const every = (ms, f, { always = false } = {}) => {
  timers.set(++last, { f, at: 0, every: Math.max(Number(ms) || 0, 16), resting: !always });
  return last;
};
const sleeps = (t) => t.resting && seen.size === 0;
const trouble = (e) => say({ say: "failed", text: e instanceof Error ? `${e.name}: ${e.message}\n${e.stack ?? ""}` : String(e) });
const attempt = (f, ...args) => {
  try {
    const r = f(...args);
    if (r instanceof Promise) r.catch(trouble);
    return r;
  } catch (e) {
    trouble(e);
  }
};

// ---- What a script may ask for -----------------------------------------------------------------------------------------

const ask = (want) =>
  new Promise((resolve, reject) => {
    answers.set(++last, { resolve, reject });
    say({ say: "ask", id: last, want });
  });
// The same where nobody waits for an answer: what went wrong is then in the log.
const please = (want) => void ask(want).catch(trouble);

class Headers {
  #all;
  constructor(all) {
    this.#all = all ?? {};
  }
  get(name) {
    return this.#all[String(name).toLowerCase()] ?? null;
  }
}
/** As in a browser, for texts. The places it may ask are in extension.toml. */
globalThis.fetch = async (url, { method = "GET", headers = {}, body } = {}) => {
  const names = Object.fromEntries(Object.entries(headers).map(([k, v]) => [k, String(v)]));
  const r = await ask({ do: "fetch", url: String(url), method: method.toUpperCase(), headers: names, body: body === undefined ? undefined : String(body) });
  return { status: r.status, ok: r.status >= 200 && r.status < 300, url: r.url, headers: new Headers(r.headers), text: async () => r.body, json: async () => JSON.parse(r.body) };
};
const words = (args) => args.map((a) => (typeof a === "string" ? a : a instanceof Error ? `${a}\n${a.stack ?? ""}` : (JSON.stringify(a) ?? String(a)))).join(" ");
const log = (level) => (...args) => say({ say: "log", level, text: words(args) });
globalThis.console = { log: log("info"), info: log("info"), debug: log("info"), warn: log("warn"), error: log("error") };

/** Open an address in the browser. Only right after a click. */
export const open = (url) => please({ do: "open", url: String(url) });
/** Put a text on the clipboard. Only right after a click. */
export const copy = (text) => please({ do: "copy", text: String(text) });
/** Close what is open. */
export const close = () => please({ do: "close" });
/** A value below HKEY_CURRENT_USER, as a text or a number; `null` if there is none. */
export const registry = (path, name = "") => ask({ do: "registry", path, name });

const kept = {};
/** Small things to remember until the next start. */
export const storage = {
  get: (key, otherwise = null) => (key in kept ? kept[key] : otherwise),
  set: (key, value) => {
    kept[key] = value;
    please({ do: "store", key: String(key), value });
  },
  delete: (key) => {
    delete kept[key];
    please({ do: "store", key: String(key) });
  },
};

// ---- What changes outside ----------------------------------------------------------------------------------------------

/** What the user has chosen, by the keys in extension.toml. A secret is only told as `true` or `false`. */
export const settings = {};
/** `upright`: the bar is at the left or the right, so an island there has little width. */
export const theme = { dark: true, upright: false };
/** `cpu`, `memory` (0 to 1), `down` and `up` (bytes in a second). */
export const system = {};
/** `title`, `artist`, `playing`, `position` and `length` in seconds. */
export const media = {
  playPause: () => please({ do: "media", key: "play-pause" }),
  next: () => please({ do: "media", key: "next" }),
  previous: () => please({ do: "media", key: "previous" }),
};
/** The open windows, the last used ones first: `id`, `title`, `app`, `name`, `active`, `minimized`. */
export const windows = [];
export const focus = (id) => please({ do: "window", id, act: "focus" });
export const closeWindow = (id) => please({ do: "window", id, act: "close" });
export const minimize = (id) => please({ do: "window", id, act: "minimize" });
export const about = { locale: "en", version: "" };

const live = { settings, theme, system, media, windows };
const numbers = {};
const changes = new Map();
/** Be told when one of `settings`, `theme`, `system`, `media` or `windows` has changed. A view is drawn again by itself. */
export const on = (topic, f) => void changes.set(topic, [...(changes.get(topic) ?? []), f]);
const fill = (topic, value) => {
  const to = live[topic];
  if (Array.isArray(to)) to.splice(0, to.length, ...value);
  else if (to) {
    for (const k of Object.keys(to)) if (typeof to[k] !== "function" && !(k in value)) delete to[k];
    Object.assign(to, value);
  } else live[topic] = value;
};

// ---- The line from Smooth ----------------------------------------------------------------------------------------------

const hear = {
  start({ main, files, settings: s, storage: k, locale, version, dark }) {
    for (const name in files) native.file(name, files[name]);
    Object.assign(settings, s);
    Object.assign(kept, k);
    Object.assign(about, { locale, version });
    theme.dark = dark;
    import(main).then(() => void (started = true), trouble);
  },
  event({ view, rev, handler, value }) {
    const of = view === "search" ? found : views.get(view)?.handlers[rev % KEPT];
    const f = of?.rev === rev ? of.all[handler] : undefined;
    if (f) attempt(f, value);
  },
  see({ views }) {
    seen = new Set(views);
  },
  data({ topic, number, value }) {
    numbers[topic] = number;
    fill(topic, value);
    for (const f of changes.get(topic) ?? []) attempt(f, live[topic]);
  },
  answer({ id, ok, value }) {
    const a = answers.get(id);
    answers.delete(id);
    if (ok) a?.resolve(value);
    else a?.reject(new Error(value));
  },
  query({ query, text }) {
    asked = query;
    if (searching) Promise.resolve(attempt(searching, text)).then((hits) => asked === query && results(query, hits ?? []), () => {});
  },
};
let asked = 0;
let found = { rev: 0, all: [] };
const results = (query, hits) => {
  const all = [];
  const list = hits.slice(0, 20).map(({ onClick, title, sub, icon, mark, action, copy, open }) => ({
    title: String(title ?? ""),
    sub: String(sub ?? ""),
    mark: String(mark ?? ""),
    action: String(action ?? ""),
    icon,
    copy,
    open,
    click: onClick ? all.push(onClick) - 1 : undefined,
  }));
  found = { rev: query, all };
  say({ say: "hits", query, hits: list });
};

native.hear = (line) => {
  if (line !== undefined && line !== null) {
    const m = JSON.parse(line);
    hear[m.say]?.(m);
  }
  const now = Date.now();
  for (const [id, t] of [...timers]) {
    if (t.at > now || sleeps(t) || !timers.has(id)) continue;
    if (t.every) t.at = now + t.every;
    else timers.delete(id);
    attempt(t.f);
  }
};
// Once everything that had to happen has happened: draw what can be seen, and say when to come back.
native.turn = () => {
  if (started) for (const [view, v] of views) if (seen.has(view)) attempt(draw, view, v);
  let next = Infinity;
  for (const t of timers.values()) if (!sleeps(t)) next = Math.min(next, t.at);
  return next === Infinity ? null : Math.max(0, next - Date.now());
};
delete globalThis.native;
