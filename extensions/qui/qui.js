// What qui (https://github.com/autobrr/qui), a web interface for qBittorrent, tells about its instances and their torrents.

/** How many torrents are asked for, in each direction. */
export const ROWS = 20;
/** The list of instances rarely changes, so it is asked for less often, in milliseconds. */
const LIST = 15_000;
/** How far back the chart goes, and how much time one of its points stands for. */
const SPAN = 300_000;
const STEP = 5_000;
/** After this long without an answer nobody knows how fast it was. */
const HOLD = 20_000;

/** Why there are no numbers: `text` is a key of words.js, or what Windows says if there is no connection. */
export class Trouble extends Error {
  constructor(text, { code = 0, everywhere = false } = {}) {
    super(text);
    this.code = code;
    /** What is wrong with the key or the line is wrong for every instance. */
    this.everywhere = everywhere;
  }
}
const stranger = () => new Trouble("Something else answers there. Check the address, or whether the host has a login page of its own before qui.");

/** The address as it was typed or copied from the browser, as the start of every request. Empty if Smooth would not ask there:
 *  without encryption it only does on this computer. */
export const address = (typed) => {
  const url = typed.trim().split(/[?#]/)[0].replace(/\/+$/, "").replace(/\/api$/, "").replace(/\/+$/, "");
  return /^(https:\/\/[^\s@\\/]+|http:\/\/(localhost|127\.0\.0\.1)(:\d+)?)(\/[^\s@\\]*)?$/.test(url) ? url : "";
};

/** A key as it was pasted, if it can be one: it travels in a line of its own. */
export const isKey = (typed) => /^[\x21-\x7e]{1,512}$/.test(typed.trim());

const fetched = async (url, key) => {
  let answer;
  try {
    answer = await fetch(url, { headers: { Accept: "application/json", "X-API-Key": key } });
  } catch (e) {
    // Led to another place, most likely to a page for signing in.
    if (e.message.includes("not among the permissions")) throw stranger();
    // Windows has no words for many of these.
    throw new Trouble(e.message.trim() || "Nobody answers at this address, or Windows does not trust its certificate.", { everywhere: true });
  }
  const text = await answer.text();
  if (answer.ok) {
    try {
      return JSON.parse(text);
    } catch {
      // Unknown paths and other servers answer with a web page.
      throw stranger();
    }
  }
  if (answer.status === 401 && answer.headers.get("www-authenticate")) throw new Trouble("The host asks for a password of its own before qui, and this extension cannot give it.", { everywhere: true });
  // Without any key qui says 403, and only the text tells it from a missing right.
  if (answer.status === 401 || (answer.status === 403 && /unauthorized/i.test(text))) throw new Trouble("The API key was refused.", { everywhere: true });
  if (answer.status === 403) throw new Trouble("The API key may not read enough.");
  throw new Trouble("qui answered with error {}.", { code: answer.status });
};

/** A number that may be missing, or below zero for “not known”. */
const whole = (v) => (Number.isFinite(v) && v > 0 ? Math.floor(v) : 0);
const real = (v) => (Number.isFinite(v) && v > 0 ? v : 0);

/** What goes through one instance. Speeds in bytes a second, the rest in bytes; `ever` is missing in older versions. */
const flow = (v) =>
  v?.up_info_speed === undefined
    ? null
    : {
        down: whole(v.dl_info_speed),
        up: whole(v.up_info_speed),
        session: [whole(v.dl_info_data), whole(v.up_info_data)],
        ever: typeof v.alltime_ul === "number" ? [whole(v.alltime_dl), whole(v.alltime_ul)] : null,
      };
const both = (a, b) => (a && b ? [a[0] + b[0], a[1] + b[1]] : (a ?? b));
const NONE = { down: 0, up: 0, session: [0, 0], ever: null };
const add = (a, b) => ({ down: a.down + b.down, up: a.up + b.up, session: both(a.session, b.session), ever: both(a.ever, b.ever) });
/** Sent for each byte received: since ever if that is known, or in this session. */
export const ratioOf = ({ ever, session }) => {
  const [down, up] = ever ?? session;
  return down > 0 ? up / down : null;
};

const torrent = (instance, t) => ({
  id: `${instance} ${t.hash ?? t.name}`,
  instance,
  name: String(t.name ?? "").slice(0, 300),
  down: whole(t.dlspeed),
  up: whole(t.upspeed),
  ratio: real(t.ratio),
  sent: whole(t.uploaded),
  done: Math.min(real(t.progress), 1),
  // 8640000 stands for never.
  left: t.eta > 0 && t.eta < 8_640_000 ? Math.floor(t.eta) : null,
  seeds: whole(t.num_seeds),
  peers: whole(t.num_leechs),
});

/** Asks qui, and remembers between two rounds what need not be asked again. */
export class Client {
  #url;
  #key;
  #list = [];
  #listed = null;
  #asked = false;
  /** How many requests the last round took. */
  cost = 0;

  constructor(url, key) {
    this.#url = url;
    this.#key = key.trim();
  }
  #get(path) {
    this.cost++;
    return fetched(this.#url + path, this.#key);
  }
  /** One round. `only`: the name of the chosen instance, or nothing; `lists`: whether somebody looks at the torrents. */
  async look(only, lists, now = Date.now()) {
    this.cost = 0;
    if (this.#listed === null || now - this.#listed >= LIST) {
      this.#listed = null;
      this.#list = await this.#instances();
      this.#listed = now;
    }
    const named = only.trim().toLowerCase();
    const asked = this.#list.filter((i) => !named || i.name.toLowerCase() === named);
    if (!asked.length) {
      this.#listed = null;
      throw new Trouble("qui has no active instance, or none of this name.");
    }
    const found = { uploads: [], downloads: [], total: 0, broken: 0 };
    const parts = [];
    let first = null;
    for (const i of asked) {
      try {
        // For an instance that is gone qui keeps telling the last numbers, so what counts is whether it is connected.
        // A qui that has just started has not tried yet; the first round makes it.
        if (this.#asked && !i.connected) throw new Trouble("qui does not reach qBittorrent.");
        parts.push({ ...i, flow: await this.#one(i.id, lists ? found : null) });
      } catch (e) {
        if (!(e instanceof Trouble) || e.everywhere) throw e;
        first ??= e;
        parts.push({ ...i, flow: null });
      }
    }
    if (!this.#asked) this.#listed = null;
    this.#asked = true;
    if (parts.every((p) => !p.flow)) throw first;
    return { parts, sum: parts.reduce((s, p) => (p.flow ? add(s, p.flow) : s), NONE), lists: lists ? sorted(found) : null };
  }
  async #instances() {
    let list;
    try {
      list = await this.#get("/api/instances");
    } catch (e) {
      throw e.code === 404 ? stranger() : e;
    }
    if (!Array.isArray(list)) throw stranger();
    return list
      .filter((i) => i?.id > 0 && i.isActive !== false)
      .map((i) => ({ id: i.id, name: String(i.name ?? ""), connected: i.connected !== false, place: i.sortOrder ?? 0 }))
      .sort((a, b) => a.place - b.place || a.id - b.id);
  }
  async #one(id, found) {
    let now = null;
    try {
      now = flow(await this.#get(`/api/instances/${id}/transfer-info`));
    } catch (e) {
      // qui answers for qBittorrent with an error of its own.
      if (e.code >= 500) throw new Trouble("qui does not reach qBittorrent.");
      // Older versions do not have it, but the list of torrents says the same.
      if (e.code !== 404) throw e;
    }
    if (found) {
      const up = await this.#get(torrents(id, ROWS, "upspeed"));
      const down = await this.#get(torrents(id, ROWS, "dlspeed"));
      now ??= flow(up?.serverState);
      if (!now) throw stranger();
      found.uploads.push(...(up?.torrents ?? []).map((t) => torrent(id, t)));
      found.downloads.push(...(down?.torrents ?? []).map((t) => torrent(id, t)));
      found.total += Math.max(whole(up?.counts?.total), whole(up?.counts?.status?.all));
      found.broken += whole(up?.counts?.status?.errored);
    } else now ??= flow((await this.#get(torrents(id, 1, "upspeed")))?.serverState);
    if (!now) throw stranger();
    return now;
  }
}
// `cached`: what qui knows already, instead of making it ask qBittorrent.
const torrents = (id, limit, sort) => `/api/instances/${id}/torrents?page=0&limit=${limit}&sort=${sort}&order=desc&prefer=cached&filters=${encodeURIComponent('{"status":["active"]}')}`;
/** The fastest first, and only those that move. */
const sorted = (f) => {
  const by = (list, way) => list.filter((t) => t[way] > 0).sort((a, b) => b[way] - a[way] || (a.name < b.name ? -1 : 1)).slice(0, ROWS);
  return { ...f, uploads: by(f.uploads, "up"), downloads: by(f.downloads, "down") };
};

/** How fast it was in the last minutes. */
export class History {
  #all = [];
  push(now, { down, up }) {
    // The clock may have been set back.
    this.#all = this.#all.filter((s) => s.now <= now && now - s.now <= SPAN + HOLD);
    this.#all.push({ now, down, up });
  }
  /** At even steps up to the last answer, though the answers come as they like. */
  points() {
    const now = this.#all.at(-1)?.now ?? 0;
    const n = SPAN / STEP;
    return Array.from({ length: n }, (_, i) => {
      const at = now - (n - 1 - i) * STEP;
      const last = this.#all.findLast((s) => s.now <= at);
      return last && at - last.now <= HOLD ? last : NONE;
    });
  }
}
