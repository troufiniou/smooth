//! `extension.toml`: who made it, what it adds, and what it asks for.
use super::url::Place;
use super::{tame, API};
use crate::color::{Color, Palette};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The name of the file every extension has.
pub const FILE: &str = "extension.toml";

/// Lower case letters, digits and hyphens.
pub fn is_word(s: &str) -> bool {
    (1..=40).contains(&s.len()) && !s.starts_with('-') && !s.ends_with('-') && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
/// `publisher.name`.
pub fn is_id(s: &str) -> bool {
    s.split_once('.').is_some_and(|(a, b)| is_word(a) && is_word(b))
}
/// A file inside of the folder of the extension, and nowhere else.
pub fn is_file(s: &str) -> bool {
    let part = |p: &str| !p.is_empty() && !p.starts_with('.') && !p.ends_with(['.', ' ']) && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b' '));
    s.len() <= 200 && s.split('/').all(part)
}

/// A picture in the folder that Smooth can show.
pub fn is_picture(s: &str) -> bool {
    let kind = s.rsplit_once('.').map(|(_, k)| k.to_ascii_lowercase());
    is_file(s) && kind.is_some_and(|k| ["png", "jpg", "jpeg", "webp", "bmp", "ico"].contains(&k.as_str()))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub licence: String,
    /// Where the source is.
    pub source: String,
    /// A square picture by which people know it again, and a wide one that shows what it does.
    pub icon: Option<String>,
    pub banner: Option<String>,
    /// The script; a theme has none.
    pub main: Option<String>,
    pub islands: Vec<Island>,
    /// The views of Smooth it takes the place of.
    pub replaces: Vec<String>,
    pub search: Option<Search>,
    pub settings: Vec<Setting>,
    pub wants: Wants,
    pub theme: Option<Theme>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Island {
    pub id: String,
    pub name: String,
    /// A click opens a panel of the same name.
    pub panel: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Search {
    /// It is only asked about what begins with this, and then gets what follows. Empty: about everything.
    pub prefix: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SettingKind {
    Text,
    Switch,
    Choice,
    /// An address. Typing it in allows the extension to ask there.
    Address,
    /// Kept encrypted. The script never sees it, and only names it in the header of a request.
    Secret,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub key: String,
    pub title: String,
    pub hint: String,
    pub kind: SettingKind,
    /// `on` and `off` for a switch.
    pub default: String,
    pub options: Vec<String>,
    /// The places a secret may be sent to.
    pub to: Vec<Place>,
}

/// What an extension asks for. All of it is shown before it is installed, and checked again every time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wants {
    pub network: BTreeSet<Place>,
    /// Values below these keys of `HKEY_CURRENT_USER`.
    pub registry: BTreeSet<String>,
    /// The song that plays, and the keys of the player.
    pub media: bool,
    /// The load of the computer.
    pub system: bool,
    /// Which windows are open and what they are called.
    pub windows: bool,
    /// Everything that is typed into the search. Without a prefix of its own it gets that.
    pub typing: bool,
}
impl Wants {
    /// Things that say a lot about somebody.
    pub fn sensitive(&self) -> bool {
        self.windows || self.typing || !self.registry.is_empty()
    }
    /// It sees what is private and can send it away.
    pub fn could_leak(&self) -> bool {
        self.sensitive() && !self.network.is_empty()
    }
    /// Whether all of this was allowed before.
    pub fn within(&self, allowed: &Wants) -> bool {
        self.network.is_subset(&allowed.network)
            && self.registry.is_subset(&allowed.registry)
            && (!self.media || allowed.media)
            && (!self.system || allowed.system)
            && (!self.windows || allowed.windows)
            && (!self.typing || allowed.typing)
    }
    /// Whether this value of the registry may be read.
    pub fn reads(&self, path: &str) -> bool {
        // Backslashes only, or one reader could see another key than the next.
        let plain = !path.contains(['/', '\0']) && path.split('\\').all(|p| !p.is_empty());
        let path = path.to_lowercase();
        plain && self.registry.iter().map(|r| r.to_lowercase()).any(|r| path == r || path.strip_prefix(&r).is_some_and(|p| p.starts_with('\\')))
    }
}

/// Colours and shapes. What is missing stays as the user has it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Theme {
    pub dark: Option<Colours>,
    pub light: Option<Colours>,
    /// In percent, as in the settings.
    pub corners: Option<f32>,
    pub shadows: Option<f32>,
    pub font: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Colours {
    pub accent: Option<Hex>,
    pub text: Option<Hex>,
    pub glass: Option<Hex>,
    /// How little the glass lets through, from 0 to 1.
    pub tint: Option<f32>,
    pub border: Option<Hex>,
    pub good: Option<Hex>,
    pub warn: Option<Hex>,
    pub bad: Option<Hex>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hex(pub Color);
impl<'de> Deserialize<'de> for Hex {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Hex, D::Error> {
        let s = String::deserialize(d)?;
        Color::parse(&s).filter(|_| s.starts_with('#')).map(Hex).ok_or_else(|| serde::de::Error::custom(format!("{s} is not a colour like #7aa2f7")))
    }
}

impl Colours {
    /// Put these colours into a palette. What is written stays readable, whatever somebody has chosen.
    pub fn apply(&self, p: &mut Palette) {
        if let Some(Hex(c)) = self.glass {
            let a = (p.tint.0.a, p.tint.1.a);
            p.tint = (c.alpha(a.0), c.mix(Color::BLACK, 0.12).alpha(a.1));
            p.solid = c;
        }
        if let Some(t) = self.tint.filter(|t| t.is_finite()) {
            let t = t.clamp(0.3, 1.0);
            p.tint = (p.tint.0.alpha(t), p.tint.1.alpha(t));
        }
        if let Some(Hex(c)) = self.text {
            p.text = readable_on(c, p.solid, 7.0);
            (p.dim, p.faint) = (p.text.alpha(0.72), p.text.alpha(0.56));
        } else {
            p.text = readable_on(p.text, p.solid, 7.0);
        }
        if let Some(Hex(c)) = self.accent {
            p.accent = readable_on(c, p.solid, 3.0);
            p.on_accent = if p.accent.contrast(Color::BLACK) >= p.accent.contrast(Color::WHITE) { Color::BLACK } else { Color::WHITE };
        }
        if let Some(Hex(c)) = self.border {
            p.rim = (c, c.alpha(0.6));
        }
        for (to, c) in [(&mut p.good, self.good), (&mut p.warn, self.warn), (&mut p.bad, self.bad)] {
            if let Some(Hex(c)) = c {
                *to = readable_on(c, p.solid, 3.0);
            }
        }
    }
}
/// The colour itself, or as much lighter or darker as it takes to be read there.
fn readable_on(c: Color, back: Color, least: f32) -> Color {
    let to = if back.luminance() < 0.18 { Color::WHITE } else { Color::BLACK };
    (0..=20).map(|i| c.mix(to, i as f32 / 20.0)).find(|c| c.contrast(back) >= least).unwrap_or(to)
}

/// The views that can be replaced as a whole.
pub const VIEWS: [&str; 5] = ["switcher", "home", "player", "calendar", "weather"];

#[derive(Deserialize)]
struct RawIsland {
    id: String,
    name: Option<String>,
    #[serde(default = "yes")]
    panel: bool,
}
fn yes() -> bool {
    true
}
#[derive(Deserialize)]
struct RawReplace {
    view: String,
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawWants {
    network: Vec<String>,
    registry: Vec<String>,
    media: bool,
    system: bool,
    windows: bool,
}
#[derive(Deserialize)]
struct RawSearch {
    #[serde(default)]
    prefix: String,
}
#[derive(Deserialize)]
struct RawSetting {
    key: String,
    title: String,
    #[serde(default)]
    hint: String,
    #[serde(rename = "type")]
    kind: SettingKind,
    default: Option<toml::Value>,
    #[serde(default)]
    options: Vec<String>,
    #[serde(default)]
    to: Vec<String>,
}
#[derive(Deserialize)]
struct Raw {
    id: String,
    name: String,
    version: String,
    api: u32,
    #[serde(default)]
    description: String,
    #[serde(default)]
    author: String,
    #[serde(default, alias = "license")]
    licence: String,
    #[serde(default)]
    source: String,
    icon: Option<String>,
    banner: Option<String>,
    main: Option<String>,
    #[serde(default, rename = "island")]
    islands: Vec<RawIsland>,
    #[serde(default, rename = "replace")]
    replaces: Vec<RawReplace>,
    search: Option<RawSearch>,
    #[serde(default, rename = "setting")]
    settings: Vec<RawSetting>,
    #[serde(default)]
    permissions: RawWants,
    theme: Option<Theme>,
    #[serde(flatten)]
    rest: BTreeMap<String, toml::Value>,
}

impl Manifest {
    /// Why it cannot be used is for its author, so it is in English and names the place.
    pub fn parse(text: &str) -> Result<Manifest, String> {
        if text.len() > 64 << 10 {
            return Err("longer than 64 KB".into());
        }
        let r: Raw = toml::from_str(text).map_err(|e| e.to_string().trim().to_string())?;
        let wrong = |ok: bool, what: String| if ok { Ok(()) } else { Err(what) };
        if let Some(k) = r.rest.keys().next() {
            return Err(format!("`{k}` is not known here"));
        }
        wrong(r.api == API, format!("api = {} needs another version of Smooth, which has api = {API}", r.api))?;
        wrong(is_id(&r.id), format!("id = \"{}\" has to look like \"publisher.name\", in lower case letters, digits and hyphens", r.id))?;
        wrong(!r.name.trim().is_empty(), "name is empty".into())?;
        wrong(crate::release::Version::parse(&r.version).is_some(), format!("version = \"{}\" has to look like \"1.0.0\"", r.version))?;
        if let Some(m) = &r.main {
            wrong(is_file(m) && m.ends_with(".js"), format!("main = \"{m}\" has to be a .js file in the folder"))?;
        }
        for (what, file) in [("icon", &r.icon), ("banner", &r.banner)] {
            wrong(file.as_deref().is_none_or(is_picture), format!("{what} = \"{}\" has to be a picture in the folder, like \"{what}.png\"", file.as_deref().unwrap_or_default()))?;
        }
        wrong(r.main.is_some() || r.theme.is_some(), "there is neither main nor [theme]".into())?;
        let does = !r.islands.is_empty() || !r.replaces.is_empty() || r.search.is_some();
        wrong(r.main.is_some() || !does, "what it adds needs a script in main".into())?;
        wrong(r.main.is_none() || does, "main adds nothing: there is no [[island]], [[replace]] or [search]".into())?;
        wrong(r.islands.len() <= 12 && r.settings.len() <= 40, "more than 12 islands or 40 settings".into())?;
        let mut seen = BTreeSet::new();
        for i in &r.islands {
            wrong(is_word(&i.id) && seen.insert(&i.id), format!("the id of the island \"{}\" is there twice or not made of lower case letters, digits and hyphens", i.id))?;
        }
        for v in &r.replaces {
            wrong(VIEWS.contains(&v.view.as_str()), format!("\"{}\" cannot be replaced, only {}", v.view, VIEWS.join(", ")))?;
        }
        if let Some(s) = &r.search {
            wrong(s.prefix.chars().count() <= 20 && s.prefix.trim_start() == s.prefix, "the prefix of the search is too long or begins with a space".into())?;
        }
        // What it would show there are the titles of all windows.
        wrong(r.permissions.windows || !r.replaces.iter().any(|v| v.view == "switcher"), "the switcher shows the windows, so [permissions] needs windows = true".into())?;
        let places = |all: &[String]| all.iter().map(|p| Place::parse(p).ok_or(format!("\"{p}\" is not a place like \"api.example.com\""))).collect::<Result<Vec<_>, _>>();
        let mut keys = BTreeSet::new();
        let mut settings = vec![];
        for s in r.settings {
            wrong(is_word(&s.key) && keys.insert(s.key.clone()), format!("the key of the setting \"{}\" is there twice or not made of lower case letters, digits and hyphens", s.key))?;
            wrong((s.kind == SettingKind::Choice) != s.options.is_empty(), format!("the setting \"{}\": only a choice has options, and it needs some", s.key))?;
            wrong((s.kind == SettingKind::Secret) != s.to.is_empty(), format!("the setting \"{}\": only a secret has `to`, the places it may be sent to, and it needs one", s.key))?;
            let default = match (s.kind, s.default) {
                (SettingKind::Switch, v) => if v.and_then(|v| v.as_bool()).unwrap_or(false) { "on" } else { "off" }.into(),
                (SettingKind::Secret, Some(_)) => return Err(format!("the setting \"{}\": a secret has no default", s.key)),
                (SettingKind::Choice, v) => v.and_then(|v| v.as_str().map(String::from)).filter(|v| s.options.contains(v)).unwrap_or(s.options[0].clone()),
                (_, v) => v.and_then(|v| v.as_str().map(String::from)).unwrap_or_default(),
            };
            let to = places(&s.to)?;
            settings.push(Setting { key: s.key, title: tame(&s.title, 60), hint: tame(&s.hint, 120), kind: s.kind, default, options: s.options.iter().map(|o| tame(o, 40)).collect(), to });
        }
        let w = r.permissions;
        for k in &w.registry {
            let fine = k.split('\\').count() >= 2 && k.split('\\').all(|p| !p.trim().is_empty()) && !k.contains('/');
            wrong(fine, format!("\"{k}\" is not a key like \"Software\\\\Somebody\\\\Something\""))?;
        }
        let network: BTreeSet<Place> = places(&w.network)?.into_iter().collect();
        for s in settings.iter().flat_map(|s| &s.to) {
            wrong(network.contains(s), format!("a secret is to go to {s}, which is not among the permissions"))?;
        }
        if let Some(s) = Some(r.source.as_str()).filter(|s| !s.is_empty()) {
            wrong(super::url::parse(s).is_some_and(|u| u.secure), format!("source = \"{s}\" has to be an https address"))?;
        }
        Ok(Manifest {
            name: tame(r.name.trim(), 40),
            version: r.version,
            description: tame(r.description.trim(), 300),
            author: tame(r.author.trim(), 60),
            licence: tame(r.licence.trim(), 60),
            source: r.source,
            icon: r.icon,
            banner: r.banner,
            main: r.main,
            islands: r.islands.into_iter().map(|i| Island { name: i.name.map_or_else(|| tame(r.name.trim(), 40), |n| tame(&n, 40)), id: i.id, panel: i.panel }).collect(),
            replaces: r.replaces.into_iter().map(|v| v.view).collect(),
            wants: Wants { network, registry: w.registry.into_iter().collect(), media: w.media, system: w.system, windows: w.windows, typing: r.search.as_ref().is_some_and(|s| s.prefix.is_empty()) },
            search: r.search.map(|s| Search { prefix: s.prefix.to_lowercase() }),
            settings,
            theme: r.theme,
            id: r.id,
        })
    }
    pub fn setting(&self, key: &str) -> Option<&Setting> {
        self.settings.iter().find(|s| s.key == key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HEAD: &str = "id = \"somebody.thing\"\nname = \"Thing\"\nversion = \"1.0.0\"\napi = 1\n";
    fn read(rest: &str) -> Result<Manifest, String> {
        Manifest::parse(&format!("{HEAD}{rest}"))
    }
    #[test]
    fn a_whole_one() {
        let m = read(
            r##"main = "main.js"
source = "https://github.com/somebody/thing"
[[island]]
id = "builds"
[[setting]]
key = "token"
title = "Token"
type = "secret"
to = ["api.github.com"]
[[setting]]
key = "size"
title = "Size"
type = "choice"
options = ["Small", "Large"]
[permissions]
network = ["api.github.com"]
"##,
        )
        .unwrap();
        assert_eq!((m.islands[0].name.as_str(), m.islands[0].panel), ("Thing", true));
        assert_eq!(m.setting("size").unwrap().default, "Small");
        assert!(!m.wants.sensitive());
    }
    #[test]
    fn a_theme_needs_no_script() {
        let m = read("[theme]\ncorners = 20\n[theme.dark]\naccent = \"#ff8800\"\n").unwrap();
        assert!(m.main.is_none() && m.theme.unwrap().dark.unwrap().accent.is_some());
    }
    #[test]
    fn mistakes_are_named() {
        let island = "main = \"main.js\"\n[[island]]\nid = \"a\"\n";
        for (rest, says) in [
            ("", "neither main nor"),
            ("main = \"main.js\"\n", "adds nothing"),
            ("[[island]]\nid = \"a\"\n[theme]\n", "needs a script"),
            ("main = \"../x.js\"\n[[island]]\nid = \"a\"\n", "in the folder"),
            ("main = \"main.js\"\nislands = 1\n", "`islands` is not known"),
            (&format!("{island}[[island]]\nid = \"a\"\n"), "twice"),
            (&format!("{island}[[replace]]\nview = \"settings\"\n"), "cannot be replaced"),
            (&format!("{island}[[replace]]\nview = \"switcher\"\n"), "windows = true"),
            (&format!("{island}[permissions]\nkernel = true\n"), "kernel"),
            (&format!("{island}[permissions]\nnetwork = [\"*\"]\n"), "not a place"),
            (&format!("{island}[permissions]\nregistry = [\"Software\"]\n"), "not a key"),
            (&format!("{island}[[setting]]\nkey = \"k\"\ntitle = \"K\"\ntype = \"secret\"\nto = [\"a.com\"]\n"), "not among the permissions"),
            ("[theme.dark]\naccent = \"red\"\n", "not a colour"),
            ("icon = \"../icon.png\"\n[theme]\n", "picture in the folder"),
            ("banner = \"banner.svg\"\n[theme]\n", "picture in the folder"),
        ] {
            let e = read(rest).unwrap_err();
            assert!(e.contains(says), "{rest:?} says {e:?}");
        }
        assert!(Manifest::parse(&HEAD.replace("api = 1", "api = 2")).unwrap_err().contains("another version"));
        assert!(Manifest::parse(&HEAD.replace("somebody.thing", "Thing")).unwrap_err().contains("publisher.name"));
    }
    #[test]
    fn files_stay_in_their_folder() {
        assert!(is_file("main.js") && is_file("lib/a-b_c.js"));
        for bad in ["", "/a", "../a", "a/../b", "a//b", "c:/a", "a\\b", ".git/config", "a.", "nul:", "a/"] {
            assert!(!is_file(bad), "{bad}");
        }
    }
    #[test]
    fn more_than_before_has_to_be_asked_again() {
        let w = |n: &[&str], windows| Wants { network: n.iter().map(|p| Place::parse(p).unwrap()).collect(), windows, ..Default::default() };
        let had = w(&["a.com", "b.com"], false);
        assert!(w(&["a.com"], false).within(&had));
        assert!(!w(&["c.com"], false).within(&had) && !w(&["a.com"], true).within(&had));
        assert!(w(&["a.com"], true).could_leak() && !w(&[], true).could_leak());
    }
    #[test]
    fn only_the_keys_that_were_named() {
        let w = Wants { registry: [r"Software\HWiNFO64\VSB".to_string()].into(), ..Default::default() };
        assert!(w.reads(r"Software\HWiNFO64\VSB") && w.reads(r"software\hwinfo64\vsb\a"));
        for bad in [r"Software\HWiNFO64", r"Software\HWiNFO64\VSBX", r"Software\HWiNFO64\VSB\\a", "Software/HWiNFO64/VSB", ""] {
            assert!(!w.reads(bad), "{bad}");
        }
    }
    #[test]
    fn a_theme_stays_readable() {
        for dark in [true, false] {
            for (text, glass) in [(0x000000, 0x101010), (0xffffff, 0xfefefe), (0x777777, 0x707070), (0x00ff00, 0x3030aa)] {
                let mut p = Palette::new(dark, crate::color::rgb(0x7aa2f7), 0.7);
                let hex = |c| Some(Hex(crate::color::rgb(c)));
                Colours { text: hex(text), glass: hex(glass), accent: hex(glass), ..Default::default() }.apply(&mut p);
                assert!(p.text.contrast(p.solid) >= 4.5, "{text:x} on {glass:x}: {}", p.text.contrast(p.solid));
                assert!(p.accent.contrast(p.solid) >= 2.9 && p.on_accent.contrast(p.accent) >= 4.0);
            }
        }
    }
}
