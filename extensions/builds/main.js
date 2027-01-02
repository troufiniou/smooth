import { island, panel, every, settings, on, open, Row, Column, Scroll, ListRow, Text, Heading, Icon, IconButton, Empty } from "smooth";

/** The last builds, the newest one first. `null`: nothing has been asked yet. */
let runs = null;
let wrong = "";
let loading = false;
let asked = 0;

const LOOKS = {
  success: { icon: "check", color: "good", word: "Passed" },
  failure: { icon: "close", color: "bad", word: "Failed" },
  timed_out: { icon: "timer", color: "bad", word: "Took too long" },
  startup_failure: { icon: "close", color: "bad", word: "Did not start" },
  action_required: { icon: "warning", color: "warn", word: "Waits for somebody" },
  cancelled: { icon: "stop", color: "dim", word: "Cancelled" },
};
const look = (run) => (run.status === "completed" ? (LOOKS[run.conclusion] ?? { icon: "more", color: "dim", word: "Skipped" }) : { icon: "refresh", color: "warn", word: "Running" });

const ago = (time) => {
  const minutes = Math.round((Date.now() - Date.parse(time)) / 60000);
  if (minutes < 1) return "now";
  if (minutes < 60) return `${minutes} min ago`;
  if (minutes < 48 * 60) return `${Math.round(minutes / 60)} h ago`;
  return `${Math.round(minutes / 1440)} days ago`;
};

const load = async () => {
  const repository = settings.repository.trim();
  if (!/^[\w.-]+\/[\w.-]+$/.test(repository)) {
    runs = [];
    wrong = "Type in a repository like owner/name.";
    return;
  }
  loading = true;
  asked = Date.now();
  try {
    const headers = { Accept: "application/vnd.github+json" };
    // The token itself never gets here. Smooth puts it into the header on the way out.
    if (settings.token) headers.Authorization = "Bearer {secret:token}";
    const answer = await fetch(`https://api.github.com/repos/${repository}/actions/runs?per_page=12`, { headers });
    if (repository !== settings.repository.trim()) return;
    if (answer.status === 404) throw new Error("There is no such repository, or it is private.");
    if (answer.status === 401) throw new Error("GitHub does not accept the access token.");
    if (answer.status === 403 || answer.status === 429) throw new Error("GitHub wants a break. It goes on by itself.");
    if (!answer.ok) throw new Error(`GitHub answered with ${answer.status}.`);
    runs = (await answer.json()).workflow_runs;
    wrong = "";
  } catch (e) {
    // What was there before is still worth more than nothing.
    wrong = e.message;
    runs ??= [];
  } finally {
    loading = false;
  }
};

// Also while nobody looks at it: that is what it is for.
every(30_000, () => {
  const minutes = Number(settings.every.match(/\d+/)[0]);
  if (!loading && Date.now() - asked >= minutes * 60_000 - 1000) return load();
}, { always: true });
let before = `${settings.repository} ${settings.token}`;
on("settings", () => {
  const now = `${settings.repository} ${settings.token}`;
  if (now !== before) {
    before = now;
    runs = null;
    load();
  }
});

island("builds", () => {
  const last = runs?.[0];
  const { icon, color, word } = last ? look(last) : { icon: runs ? "warning" : "more", color: "dim", word: wrong || "Loading" };
  const name = settings.repository.split("/")[1] ?? "Builds";
  return Row({ gap: 7, align: "center", label: `${settings.repository}: ${word}` }, Icon(icon, { color, size: 14 }), settings.name && Text(name, { weight: "semibold" }));
});

panel("builds", () =>
  Column(
    { width: 380, gap: 10 },
    Row(
      { align: "center", gap: 4 },
      Column({ gap: 1, grow: 1 }, Heading("Builds"), Text(settings.repository, { color: "dim", size: 12 })),
      IconButton("refresh", { label: "Look for news", onClick: load }),
      IconButton("globe", { label: "Open on GitHub", onClick: () => open(`https://github.com/${settings.repository}/actions`) }),
    ),
    wrong && runs?.length > 0 && Text(wrong, { color: "warn", size: 12, lines: 2 }),
    runs === null
      ? Empty("more", "Loading")
      : runs.length === 0
        ? Empty("code", wrong ? "No builds to show" : "No builds yet", wrong)
        : Scroll(
            { gap: 2, height: Math.min(runs.length, 7) * 52 - 2 },
            runs.map((run) => {
              const { icon, color, word } = look(run);
              return ListRow(
                { key: String(run.id), icon, color, text: run.display_title, sub: `${word} · ${run.name} · ${run.head_branch}`, onClick: () => open(run.html_url) },
                Text(ago(run.updated_at), { color: "faint", size: 12 }),
              );
            }),
          ),
  ),
);
