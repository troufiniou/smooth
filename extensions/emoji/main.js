import { search, storage, copy, close } from "smooth";
import { ALL } from "./emoji.js";

/** What people call them, where the Unicode name says something else. */
const ALSO = {
  "😂": "lol laugh haha", "🤣": "rofl lol laugh", "👍": "yes ok like good", "👎": "no dislike bad", "🎉": "tada congratulations yay", "🔥": "lit hot",
  "❤️": "love", "😍": "love", "🙏": "please thanks pray", "🚀": "launch ship", "💯": "100 perfect", "🤔": "hmm think", "😭": "sad sob cry", "😢": "sad",
  "👀": "look see", "✅": "done yes ok", "❌": "no wrong", "💩": "poop", "🤷": "dunno", "🤦": "facepalm", "🥳": "party birthday", "😴": "sleep tired", "☕": "coffee tea",
  "🐛": "insect", "✨": "new shiny", "👋": "hello hi bye wave", "💪": "strong muscle", "👏": "clap bravo", "😎": "cool", "🎂": "birthday", "🍕": "food", "⚠️": "caution",
};
const all = ALL.trim().split("\n").map((line) => {
  const [emoji] = line.split(" ", 1);
  const name = line.slice(emoji.length + 1);
  return { emoji, name, words: `${name} ${ALSO[emoji] ?? ""}`.split(/[\s-]+/) };
});

/** How often each was taken, so that the usual ones come first. */
const taken = () => storage.get("taken", {});

search((text) => {
  const typed = text.toLowerCase().split(/\s+/);
  const often = taken();
  const score = ({ emoji, name, words }) => {
    let sum = 0;
    for (const t of typed) {
      const found = words.some((w) => w === t) ? 3 : words.some((w) => w.startsWith(t)) ? 1 : 0;
      if (!found) return 0;
      sum += found;
    }
    return sum + (words[0].startsWith(typed[0]) ? 1 : 0) + Math.min(often[emoji] ?? 0, 9) * 2 - name.length / 1000;
  };
  return all
    .map((e) => ({ ...e, score: score(e) }))
    .filter((e) => e.score > 0)
    .sort((a, b) => b.score - a.score)
    .slice(0, 8)
    .map(({ emoji, name }) => ({
      title: name[0].toUpperCase() + name.slice(1),
      mark: emoji,
      action: "Copy",
      onClick: () => {
        const now = taken();
        storage.set("taken", { ...now, [emoji]: (now[emoji] ?? 0) + 1 });
        copy(emoji);
        close();
      },
    }));
});
