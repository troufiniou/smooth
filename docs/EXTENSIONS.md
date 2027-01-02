# Writing an extension

An extension is a folder with two files: `extension.toml` says what it is and what it asks for, and `main.js` does the work. It can

- add **islands** to the bar, each with a **panel** that opens below it,
- find things in the **search** of Start,
- take the place of a whole **view**: Alt+Tab, home, the player, the calendar or the weather,
- bring a **theme**: colours, corners, shadows and a typeface. That needs no script at all.

![The extensions that come with Smooth, in its settings](images/extensions.png)

There is nothing to build and nothing to install. Every example in [`extensions`](../extensions) is one that works.

## The first one

`extension.toml`:

```toml
id = "ada.tea"            # publisher.name, in lower case letters, digits and hyphens
name = "Tea"
version = "1.0.0"
api = 1
description = "Counts the cups of today."
author = "Ada"
licence = "MIT"
source = "https://github.com/ada/tea"
main = "main.js"

[[island]]
id = "cups"
```

`main.js`:

```js
import { island, panel, storage, Row, Column, Icon, Text, Heading, Button } from "smooth";

let cups = storage.get("cups", 0);
const set = (n) => {
  cups = n;
  storage.set("cups", n);
};

island("cups", () => Row({ gap: 6, align: "center" }, Icon("heart", { color: "accent" }), Text(cups, { weight: "semibold" })));

panel("cups", () =>
  Column(
    { width: 260 },
    Heading(`${cups} cups today`),
    Button("One more", () => set(cups + 1)),
    Button("A new day", { look: "quiet", onClick: () => set(0) }),
  ),
);
```

In the settings of Smooth, on the page **Extensions**, choose the folder. From then on the extension starts again by itself whenever one of its files is saved. What it writes with `console.log` and the mistakes it makes are shown below its name there.

Or look at it without any of that:

```
smooth --render ext:C:\path\to\tea tea.png
smooth --render ext:C:\path\to\tea tea.png view=island light
```

`view` is `island`, `panel`, `search` (with `typed=…`), `consent`, `settings` or the name of a view it replaces. `with=key=value` sets one of its settings. `sample=answers.json` answers its requests from a file instead of the network, see [`extensions/builds/sample.json`](../extensions/builds/sample.json).

## Icon and banner

```toml
icon = "icon.png"
banner = "banner.jpg"
```

They are how people tell extensions apart, in the settings, when they install one, among the results of the search and on the website.

- **`icon`**: a square of 256 × 256 pixels without round corners; Smooth rounds them. One simple shape on a strong colour can still be told at 30 pixels, and letters cannot.
- **`banner`**: 1280 × 640 pixels, PNG or JPEG, best below 200 KB. Show what the extension looks like: `smooth --render … scale=2` makes sharp pictures of its views. Smooth shows only the middle of it, so keep what matters away from the upper and lower edge.

Without an icon it gets the first letter of its name on a colour. Both can be looked at with `view=consent` and `view=settings`.

## Views

A view is a function that returns what there is to see. It is not told what has changed: after everything that happens – a click, a timer, an answer, news from Smooth – it is called again, and Smooth finds out the difference. So keep what you know in plain variables and change them.

It says **what** is there and not where a pixel goes. Smooth draws it with its own letters, buttons and colours, so it fits every theme, high contrast, languages from right to left and any scale without your doing. Use colours by what they are for (`accent`, `dim`, `good`, `bad`) instead of exact ones.

`Row`, `Column`, `Grid`, `Card` and `Scroll` hold other pieces; `grow: 1` gives a piece what is left over. The rest is `Text`, `Heading`, `Badge`, `Icon`, `AppIcon`, `Image`, `Button`, `IconButton`, `Toggle`, `Slider`, `Field`, `Segments`, `ListRow`, `Divider`, `Spacer`, `Progress`, `Ring`, `Chart`, `Empty` and, for everything else, `Canvas`. All of them with all they can have are in [`extensions/smooth.d.ts`](../extensions/smooth.d.ts), which also makes an editor help you.

A few things to know:

- Give a `Field` a `key`, and the lines of a list that changes as well.
- On a bar at the left or right edge the row of an island stands upright by itself. `theme.upright` says so if you want to show less there.
- `every(ms, f)` rests while nothing of the extension can be seen. That is usually what you want; `{ always: true }` is for what has to go on.
- A view can have 2000 pieces, and a function gets half a second before it is stopped.

## Settings

```toml
[[setting]]
key = "city"
title = "City"
hint = "Shown below the title"
type = "text"             # or switch, choice (with options = [...]), address, secret
default = "Gdańsk"
```

Smooth draws them on its page and the script reads `settings.city`.

A **secret**, such as an access token, is kept encrypted and the script never gets it, only whether there is one. It names it in a header, and Smooth fills it in when the request goes to one of the places in `to`:

```toml
[[setting]]
key = "token"
title = "Access token"
type = "secret"
to = ["api.github.com"]
```

```js
fetch("https://api.github.com/user", { headers: { Authorization: "Bearer {secret:token}" } });
```

An **address** is for a server of the user. Typing it in allows the extension to ask there.

## Permissions

A script runs in a process of its own that Windows allows nothing: no files, no network, no programs. What it may do goes through Smooth, and only what stands in `extension.toml` and was agreed to. Somebody who installs it reads all of it first, so ask for as little as you can.

```toml
[permissions]
network = ["api.example.com"]         # only https, and only these
media = true                          # the song that plays, and its keys
system = true                         # how busy the computer is
windows = true                        # which windows are open, with their titles
registry = ['Software\HWiNFO64\VSB']  # values below this key of the current user, only to read
```

`windows`, `registry` and a search without a prefix say a lot about somebody, so Smooth asks a second time there. `open`, `copy` and everything with windows only work right after a click.

When a new version wants more than the one before, it does not run until the user has agreed again.

## Search

```toml
[search]
prefix = ":"
```

```js
search((text) => [{ title: "Rocket", mark: "🚀", copy: "🚀" }]);
```

With a prefix it is only asked about what begins with it, and gets the rest. It can return a promise. An answer to something that has changed since is dropped.

## In the place of a view

```toml
[[replace]]
view = "switcher"

[permissions]
windows = true
```

For Alt+Tab Smooth keeps the keys and says which window is chosen; the script turns the list into a picture, see [`extensions/stage`](../extensions/stage). If it does not answer in time, or has made a mistake, people get the view of Smooth, so nobody is ever stuck.

## Themes

```toml
id = "ada.night"
name = "Night"
version = "1.0.0"
api = 1

[theme]
corners = 60              # in percent, as in the settings
shadows = 80
font = "Cascadia Mono"

[theme.dark]
accent = "#7aa2f7"
text = "#c0caf5"
glass = "#1a1b26"
tint = 0.85               # from 0.3 to 1: how little the glass lets through
border = "#2f3549"
good = "#9ece6a"
warn = "#e0af68"
bad = "#f7768e"

[theme.light]
accent = "#34548a"
```

What you leave out stays as the user has it. Colours that could not be read on the glass are made lighter or darker. One theme is on at a time.

## Sending it in

Your extension gets onto [smoothapp.dev/extensions](https://smoothapp.dev/extensions), and from there into Smooth, like this:

1. Put it into a public repository on GitHub, alone or in a folder, with a licence of open source. The publisher in the `id` has to be the name of your account: `ada.tea` for `github.com/ada`.
2. [Open an issue with the link](https://github.com/fursonek/smooth-extensions/issues/new?template=extension.yml). A robot answers within a few minutes. It tells you what has to change, and looks again when you write `/check`.
3. Once everything passes, it is in the list, marked as **not checked**. Then somebody reads the code, and this version becomes **Verified**.

For a new version, write a higher `version` into `extension.toml` and push. It is found within a few hours. Those who have a verified version stay with it until the new one was read too.

A link to `smooth://install/ada.tea` opens Smooth and asks whether to add it.

What is looked at, and what would keep an extension out, is written in [smooth-extensions](https://github.com/fursonek/smooth-extensions#what-is-looked-at).

## What does not work

- No packages from npm that need Node or a browser. A file of plain JavaScript in the folder can be imported by its name: `import { x } from "./x.js"`.
- No pictures from addresses, only those in the folder.
- `fetch` is for texts up to 700 KB, at most 6 at a time and 120 a minute.
