import { island, panel, every, settings, theme, on, open, Row, Column, Grid, Card, Scroll, Canvas, Text, Heading, Icon, Button, Segments, Progress, Spacer } from "smooth";
import { address, Client, History, isKey, ratioOf, ROWS, Trouble } from "./qui.js";
import { bytes, percent, plural, ratio, span, speed, tr } from "./words.js";

/** The arrows up and down of the font of Windows. */
const TRAFFIC = "e8cb";
/** Smooth allows 120 requests a minute. Somebody with many instances is asked less often instead of running into that. */
const PER_REQUEST = 600;
/** Lists older than that are not worth showing while the new ones come. */
const STALE = 30_000;

let client, history, now, lists, listed, trouble, failed, next;
/** Counts up when something else is asked, so that an old answer is known as one. */
let turn = 0;
let busy = false;
/** The torrents that are shown: those that come in, or those that go out. */
let coming = false;

const start = () => {
  turn++;
  client = new Client(address(settings.address), settings.key);
  history = new History();
  now = lists = trouble = null;
  listed = failed = 0;
  next = 0;
};
start();
/** What was typed in does not have to be right, and then it is not asked with. */
const ready = () => address(settings.address) !== "" && isKey(settings.key);
const missing = () =>
  settings.address.trim() && !address(settings.address)
    ? tr("The address has to start with https://.")
    : settings.key.trim() && !isKey(settings.key)
      ? tr("That is not an API key.")
      : tr("Enter the address of qui and an API key in the settings of Smooth, on the page Extensions.");

// Smooth does not say what is open. But it draws only what can be seen, and again after every tick.
let drawn = 0;
let opened = 0;
const isOpen = () => Date.now() - drawn < 2500;
const look = () => {
  if (!isOpen()) {
    opened = Date.now();
    if (opened - listed > STALE) lists = null;
    setTimeout(tick, 0);
  }
  drawn = Date.now();
};

/** The torrents are only asked for while somebody looks at them, and at once when that begins. */
const wanting = () => isOpen() && listed < opened && !failed;

const tick = async () => {
  if (busy || !ready() || (Date.now() < next && !(wanting() && now))) return;
  const mine = turn;
  busy = true;
  try {
    const found = await client.look(settings.instance, isOpen());
    if (mine !== turn) return;
    now = found;
    if (found.lists) [lists, listed] = [found.lists, Date.now()];
    history.push(Date.now(), found.sum);
    [trouble, failed] = [null, 0];
  } catch (e) {
    if (mine !== turn) return;
    if (!(e instanceof Trouble)) console.error(e);
    [trouble, failed] = [e, failed + 1];
  } finally {
    busy = false;
    if (mine === turn) {
      const seconds = parseInt(settings.every, 10) * 1000;
      // A server that does not answer is left alone more and more.
      const pause = failed ? Math.min(seconds * 2 ** Math.min(failed, 6), 60_000) : seconds;
      next = Date.now() + Math.max(pause, client.cost * PER_REQUEST) - 100;
    }
    if (wanting()) setTimeout(tick, 0);
  }
};
every(1000, tick);

const asks = () => JSON.stringify([settings.address, settings.key, settings.instance]);
let before = asks();
on("settings", () => {
  if (asks() === before) return;
  before = asks();
  start();
});

const reason = (t) => tr(t.message, t.code);

// ---- On the bar ------------------------------------------------------------------------------------------------------

/** One that keeps its width, so that the island does not change its size all the time. */
const steady = (text, width, more) => Text(text, { size: 12.5, ...(theme.upright ? {} : { width }), ...more });

island("qbittorrent", () => {
  const icon = (color) => Icon(TRAFFIC, { size: 14, color });
  if (!ready()) return Row({ gap: 7, label: tr("Not connected") }, icon("dim"), !theme.upright && Text(tr("Connect"), { size: 12.5, color: "dim" }));
  if (trouble) return Row({ gap: 7, label: reason(trouble) }, icon("warn"), !theme.upright && Text(tr("Offline"), { size: 12.5, color: "dim" }));
  const { down = 0, up = 0 } = now?.sum ?? {};
  const way = (arrow, v) => Row({ gap: theme.upright ? 0 : 4 }, Text(arrow, { weight: "semibold", color: "accent" }), steady(theme.upright ? bytes(v) : speed(v), 62));
  return Row(
    { gap: 8, label: `${tr("Download")} ${speed(down)}, ${tr("Upload")} ${speed(up)}` },
    icon("dim"),
    settings.download && way("↓", down),
    settings.upload && way("↑", up),
    settings.ratio && Row({ gap: 5 }, !theme.upright && Text(tr("Ratio"), { size: 12.5, color: "dim" }), steady(ratio(now ? ratioOf(now.sum) : null), 30, { weight: "semibold" })),
  );
});

// ---- The panel -------------------------------------------------------------------------------------------------------

const WIDE = 388;
const HIGH = 104;

const chart = () =>
  Canvas(WIDE, HIGH, (pen) => {
    const points = history.points();
    const peak = Math.max(64 * 1024, ...points.flatMap((p) => [p.down, p.up]));
    const [left, right, top, bottom] = [12, WIDE - 12, 24, HIGH - 10];
    const line = (way) => points.map((p, i) => [left + (i * (right - left)) / (points.length - 1), bottom - (p[way] / peak) * (bottom - top)]);
    const stroke = (all, color) => all.slice(1).forEach(([x, y], i) => pen.line(...all[i], x, y, color, 2));
    const down = line("down");
    pen.shape([[left, bottom], ...down, [right, bottom]], "accent@0.18");
    stroke(down, "accent");
    stroke(line("up"), "good");
    pen.text(right, 12, `${span(300)} · ${speed(peak)}`, "faint", { size: 10.5, align: "end" });
  });

const stat = (name, value, sub, color) =>
  Card(
    { pad: 11, gap: 2 },
    Row({ gap: 6 }, color && Canvas(7, 7, (pen) => pen.circle(3.5, 3.5, 3.5, color)), Text(name, { size: 11.5, color: "dim", grow: 1 })),
    Text(value, { size: 14.5, weight: "semibold" }),
    Text(sub, { size: 10.5, color: "faint" }),
  );

/** One line for each instance; with only one there is nothing to tell apart. */
const instances = () =>
  now?.parts.length > 1 &&
  Card(
    { gap: 8, pad: 12 },
    // The ones in trouble are not left out.
    (now.parts.length > 6 ? now.parts.toSorted((a, b) => Number(!!a.flow) - Number(!!b.flow)).slice(0, 6) : now.parts).map((p) =>
      Row(
        { key: `i${p.id}` },
        Text(p.name, { size: 12.5, weight: "semibold", grow: 1 }),
        p.flow ? Text(`↓ ${speed(p.flow.down)}   ↑ ${speed(p.flow.up)}`, { size: 12, color: "dim" }) : Text(tr("Does not answer"), { size: 12, color: "warn" }),
      ),
    ),
  );

const line = (t) => {
  const place = now.parts.length > 1 && now.parts.find((p) => p.id === t.instance)?.name;
  const facts = coming
    ? [percent(t.done), t.left && tr("{} left", span(t.left)), plural(t.seeds, "{} seed|{} seeds"), place]
    : [`${tr("Ratio")} ${ratio(t.ratio)}`, tr("{} sent", bytes(t.sent)), plural(t.peers, "{} peer|{} peers"), place];
  return Column(
    { key: t.id, gap: 3, pad: 8, radius: 12, onClick: () => open(`${address(settings.address)}/instances/${t.instance}`) },
    Row({ gap: 10 }, Text(t.name, { grow: 1 }), Text(speed(coming ? t.down : t.up), { size: 12.5, weight: "semibold", color: coming ? "accent" : "good" })),
    Text(facts.filter(Boolean).join(" · "), { size: 11.5, color: "faint" }),
    coming && Progress(t.done, { height: 5 }),
  );
};

const torrents = () => {
  const shown = coming ? lists?.downloads : lists?.uploads;
  const tab = (name, all) => `${tr(name)}${all ? ` ${all.length}${all.length >= ROWS ? "+" : ""}` : ""}`;
  return [
    Segments({ items: [tab("Uploads", lists?.uploads), tab("Downloads", lists?.downloads)], chosen: coming ? 1 : 0, onChange: (i) => void (coming = i === 1) }),
    // Always as tall, or the panel would jump with every torrent that pauses.
    shown?.length === 0
      ? Column({ height: 236, justify: "center" }, Text(tr(coming ? "Nothing is coming in" : "Nothing is going out"), { size: 12.5, color: "faint", align: "center" }))
      : Scroll({ height: 236, gap: 2 }, shown?.map(line)),
  ];
};

const nothing = (icon, title, text, button) =>
  Column(
    { width: WIDE + 32, gap: 10 },
    Heading("qBittorrent"),
    Spacer({ height: 14 }),
    Column({ align: "center", gap: 8 }, Icon(icon, { size: 24, color: "faint" }), Text(title, { weight: "semibold", color: "dim" }), Text(text, { size: 12, color: "faint", align: "center", lines: 5, width: WIDE - 40 })),
    Spacer({ height: 14 }),
    button,
  );

panel("qbittorrent", () => {
  look();
  if (!ready()) return nothing(TRAFFIC, tr("Not connected"), missing());
  if (trouble) return nothing("warning", tr("No numbers from qui"), reason(trouble), Button(tr("Try again"), () => start()));
  const sum = now?.sum ?? { down: 0, up: 0, session: [0, 0], ever: null };
  const session = (n) => `${tr("Session")} ${bytes(n)}`;
  return Column(
    { width: WIDE + 32, gap: 10 },
    Row(
      Heading("qBittorrent", { grow: 1 }),
      lists?.total > 0 &&
        Text([plural(lists.total, "{} torrent|{} torrents"), lists.broken > 0 && plural(lists.broken, "{} with an error|{} with errors")].filter(Boolean).join(" · "), { size: 12.5, color: lists.broken > 0 ? "warn" : "dim" }),
    ),
    Card({ pad: 0 }, chart()),
    Grid(
      { columns: 3 },
      stat(tr("Download"), speed(sum.down), session(sum.session[0]), "accent"),
      stat(tr("Upload"), speed(sum.up), session(sum.session[1]), "good"),
      stat(tr("Ratio"), ratio(ratioOf(sum)), tr(sum.ever ? "Total" : "Session")),
    ),
    instances(),
    torrents(),
    Row(
      Text(sum.ever ? `${tr("Total")}   ↓ ${bytes(sum.ever[0])}   ↑ ${bytes(sum.ever[1])}` : "", { size: 11.5, color: "dim", grow: 1 }),
      Button(tr("Open qui"), { icon: "globe", onClick: () => open(address(settings.address)) }),
    ),
  );
});
