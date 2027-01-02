import { island, panel, every, registry, settings, Row, Column, Scroll, ListRow, Text, Heading, Icon, Empty } from "smooth";

const KEY = "Software\\HWiNFO64\\VSB";
const MOST = 64;

/** What HWiNFO reports: `{ sensor, label, value }`. */
let values = [];

// Only while it can be seen. HWiNFO writes its values there every two seconds.
every(2000, async () => {
  const all = [];
  for (let i = 0; i < MOST; i += 8) {
    const some = await Promise.all(Array.from({ length: 8 }, (_, k) => Promise.all(["Sensor", "Label", "Value"].map((n) => registry(KEY, n + (i + k))))));
    const there = some.filter(([, label]) => label !== null);
    all.push(...there.map(([sensor, label, value]) => ({ sensor: String(sensor ?? ""), label: String(label), value: String(value ?? "").trim() })));
    if (there.length < some.length) break;
  }
  values = all;
});

const sign = (value) => (/°/.test(value) ? "cpu" : /RPM/i.test(value) ? "refresh" : /\bW\b|\bV\b/.test(value) ? "bolt" : "speed");
/** Temperatures that one would want to notice. */
const ink = (value) => {
  const degrees = /°C/.test(value) ? parseFloat(value.replace(",", ".")) : 0;
  return degrees >= 90 ? "bad" : degrees >= 80 ? "warn" : "text";
};

island("sensors", () => {
  const names = settings.shown.split(",").map((s) => s.trim().toLowerCase()).filter(Boolean);
  const shown = names.length ? names.map((n) => values.find((v) => v.label.toLowerCase() === n)).filter(Boolean).slice(0, 3) : values.slice(0, 2);
  if (!shown.length) return Row({ label: "No values from HWiNFO" }, Icon("speed", { color: "dim" }));
  return Row(
    { gap: 12, align: "center", label: shown.map((v) => `${v.label}: ${v.value}`).join("\n") },
    shown.map((v) => Row({ gap: 5, align: "center" }, Icon(sign(v.value), { size: 13, color: "dim" }), Text(v.value, { color: ink(v.value), weight: "semibold" }))),
  );
});

panel("sensors", () => {
  if (!values.length) return Column({ width: 360 }, Empty("speed", "No values yet", "Start HWiNFO with its sensors, and turn on “Reporting to Gadget” for what you want to see."));
  const groups = new Map();
  for (const v of values) groups.set(v.sensor, [...(groups.get(v.sensor) ?? []), v]);
  return Scroll(
    { width: 360, gap: 4 },
    [...groups].map(([sensor, all]) => [
      Heading(sensor, { size: 12, color: "dim" }),
      all.map((v) => ListRow({ text: v.label, icon: sign(v.value), height: 34 }, Text(v.value, { color: ink(v.value), weight: "semibold" }))),
    ]),
  );
});
