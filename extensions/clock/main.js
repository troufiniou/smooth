import { island, panel, every, settings, about, Canvas, Column, Text } from "smooth";

// Smooth draws a view again after everything that happens here, so a timer with nothing to do is enough to keep the time.
every(1000, () => {});

/** Where the end of a hand is that turns around the middle. */
const end = (middle, length, turn) => [middle + length * Math.sin(turn * 2 * Math.PI), middle - length * Math.cos(turn * 2 * Math.PI)];
const hand = (pen, middle, from, to, turn, color, width) => pen.line(...end(middle, from, turn), ...end(middle, to, turn), color, width);
const turns = (now) => ({ hours: ((now.getHours() % 12) + now.getMinutes() / 60) / 12, minutes: (now.getMinutes() + now.getSeconds() / 60) / 60, seconds: now.getSeconds() / 60 });
const said = (now) => now.toTimeString().slice(0, 5);

island("clock", () => {
  const now = new Date();
  // To the minute: the small one would otherwise be drawn sixty times for the same picture.
  now.setSeconds(0);
  const { hours, minutes } = turns(now);
  return Column(
    { align: "center", justify: "center", pad: 4, label: said(now) },
    Canvas(28, 28, (pen) => {
      pen.circle(14, 14, 12.5, "dim", { width: 1.5 });
      hand(pen, 14, 0, 6, hours, "text", 2.2);
      hand(pen, 14, 0, 9.5, minutes, "accent", 1.6);
    }),
  );
});

panel("clock", () => {
  const now = new Date();
  const { hours, minutes, seconds } = turns(now);
  const m = 110;
  return Column(
    { width: 252, align: "center", gap: 12 },
    Canvas(2 * m, 2 * m, (pen) => {
      pen.circle(m, m, m - 1, "card");
      for (let i = 0; i < 60; i++) hand(pen, m, m - (i % 5 ? 9 : 14), m - 6, i / 60, i % 5 ? "faint" : "dim", i % 5 ? 1 : 2);
      if (settings.numbers) {
        for (let i = 1; i <= 12; i++) {
          const [x, y] = end(m, m - 27, i / 12);
          pen.text(x, y, i, "dim", { size: 15, weight: "semibold", align: "center" });
        }
      }
      hand(pen, m, 0, 50, hours, "text", 6);
      hand(pen, m, 0, 76, minutes, "text", 4);
      hand(pen, m, -18, 84, seconds, "accent", 1.5);
      pen.circle(m, m, 5, "accent");
    }, { label: said(now) }),
    Text(now.toDateString(), { color: "dim", align: "center" }),
  );
});
