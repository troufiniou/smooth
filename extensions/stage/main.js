import { replace, Row, Column, Scroll, Text, AppIcon, WindowPicture, Empty } from "smooth";

const LIST = 300;

// Smooth keeps the keys and knows which window is chosen. It tells so in `selected`, and here it only becomes a picture.
replace("switcher", ({ room: [w, h], windows, selected }) => {
  const width = Math.min(1100, w);
  const chosen = windows[selected];
  if (!chosen) return Column({ width: 420 }, Empty("apps", "No open windows"));
  const picture = Math.round((width - LIST - 48) * 0.6);
  return Row(
    { width, gap: 16, pad: 16 },
    Scroll(
      { width: LIST, gap: 2, height: Math.min(h - 32, picture + 54) },
      windows.map((window) =>
        // Everything with a window is a way to it: a click goes there, and the chosen one gets the frame.
        Row(
          { key: String(window.id), window: window.id, gap: 10, pad: 8, radius: 12, align: "center", label: window.title },
          AppIcon(window.app, { size: 26 }),
          Column({ grow: 1, gap: 0 }, Text(window.title, { weight: "semibold" }), Text(window.name, { size: 12, color: "dim" })),
        ),
      ),
    ),
    Column(
      { grow: 1, gap: 12 },
      WindowPicture(chosen.id, { height: picture }),
      Row({ gap: 10, align: "center" }, AppIcon(chosen.app, { size: 32 }), Column({ grow: 1, gap: 0 }, Text(chosen.title, { size: 15, weight: "semibold" }), Text(chosen.minimized ? `${chosen.name} · minimized` : chosen.name, { color: "dim" }))),
    ),
  );
});
