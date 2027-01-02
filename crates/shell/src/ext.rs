//! The extensions: which ones there are, their processes, what they ask for and what they are told. They say what they show, and
//! `views::ext` draws it. Whatever arrives here comes from somebody else's code and is checked against what the user allowed.
use crate::app::{file, App, Tick};
use crate::jobs::{Link, Msg};
use crate::state::*;
use crate::views::topic;
use serde_json::{json, Value};
use smooth_core::config::{Island, Zone};
use smooth_core::edit::TextBox;
use smooth_core::ext::index::Listed;
use smooth_core::ext::manifest::{self, Manifest, SettingKind, Theme, Wants};
use smooth_core::ext::page::Page as Laid;
use smooth_core::ext::said::{self, Level, Said, Tell, Want, WindowAct};
use smooth_core::ext::{url, Kind, Name, Node, Part, Record, Tree};
use smooth_core::i18n::tr;
use smooth_core::store;
use smooth_platform::jail::{self, Jail};
use smooth_platform::{media, util, vault, web, wins};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

pub const RECORDS: &str = "extensions.json";
/// All scripts of one together.
const SCRIPTS: usize = 2 << 20;
/// How much an answer from the network can hold, how many questions can be open, and how many there can be in a minute.
const ANSWER: usize = 700 << 10;
const OPEN: usize = 6;
const MINUTE: u32 = 120;
/// For so long after a click it may do what only somebody who clicks can want: open a page, copy, go to a window.
const CLICK: Duration = Duration::from_secs(8);
/// It gets this many starts in so much time, and then it stays away until somebody wants it back.
const STARTS: usize = 3;
const WHILE: Duration = Duration::from_secs(600);
/// What is kept of what it says to its author.
const LOG: usize = 200;
/// A list of windows that comes later than that is not worth waiting for.
const LATE: u64 = 150;

/// One of its views, as it was shown last.
pub struct View {
    pub tree: Tree,
    pub rev: u64,
    /// The number of the data it was made from.
    pub after: u64,
    /// Where everything goes, for the room it was last asked about.
    pub laid: RefCell<Option<([u32; 4], Rc<Laid>)>>,
}

pub struct Ext {
    pub name: Name,
    pub manifest: Rc<Manifest>,
    pub record: Record,
    pub dir: PathBuf,
    /// Why it does not run, or what went wrong last.
    pub trouble: Option<String>,
    pub log: VecDeque<(Level, String)>,
    pub views: HashMap<String, View>,
    /// What it found for what is typed into the search.
    pub hits: Vec<said::Hit>,
    pub query: u64,
    /// To which question that was the answer.
    answered: u64,
}
impl Ext {
    fn new(manifest: Manifest, record: Record, dir: PathBuf) -> Ext {
        Ext { name: Name::new(&manifest.id), manifest: manifest.into(), record, dir, trouble: None, log: VecDeque::new(), views: HashMap::new(), hits: vec![], query: 0, answered: 0 }
    }
    pub fn part(&self, island: &str) -> Part {
        Part { of: self.name, id: Name::new(island) }
    }
    pub fn view(&self, name: &str) -> Option<&View> {
        self.views.get(name)
    }
    /// The piece with that number, see `mark`.
    fn piece(&self, id: u64) -> Option<(&str, &View, &Node)> {
        self.views.iter().find_map(|(name, v)| v.tree.nodes.iter().enumerate().find(|(i, n)| mark(name, *i, n) == id).map(|(_, n)| (name.as_str(), v, n)))
    }
    /// Take what it shows now. What comes back belongs into its fields.
    fn show(&mut self, view: String, tree: Tree, rev: u64, after: u64) -> Result<Vec<(Field, String)>, String> {
        let known = match view.split_once(':') {
            Some(("island", id)) => self.manifest.islands.iter().any(|i| i.id == id),
            Some(("panel", id)) => self.manifest.islands.iter().any(|i| i.id == id && i.panel),
            Some(("view", v)) => self.manifest.replaces.iter().any(|r| r == v),
            _ => false,
        };
        if !known {
            return Err(format!("there is no {} in {}", view.replace(':', " "), manifest::FILE));
        }
        if !self.manifest.wants.windows && tree.windows().next().is_some() {
            return Err("something in a view stands for a window, and [permissions] has no windows = true".into());
        }
        let old = self.views.get(&view);
        // What is typed stays, unless the script wants something else there.
        let given = |v: &View, id: u64| v.tree.nodes.iter().enumerate().find(|(i, n)| mark(&view, *i, n) == id).map(|(_, n)| n.text.clone());
        let mut drafts = vec![];
        for (i, node) in tree.nodes.iter().enumerate().filter(|(_, n)| n.kind == Kind::Field) {
            let id = mark(&view, i, node);
            if old.and_then(|o| given(o, id)).as_deref() != Some(&node.text) {
                drafts.push((Field::Ext(self.name, id), node.text.clone()));
            }
        }
        self.views.insert(view, View { tree, rev, after, laid: RefCell::default() });
        self.trouble = None;
        Ok(drafts)
    }
    fn note(&mut self, level: Level, text: &str) {
        while self.log.len() >= LOG {
            self.log.pop_front();
        }
        self.log.push_back((level, text.into()));
    }
}

/// By what a field or a slider is known again after its view has changed: its key, or else its place.
pub fn mark(view: &str, i: usize, n: &Node) -> u64 {
    let mut h = DefaultHasher::new();
    view.hash(&mut h);
    if n.key.is_empty() {
        i.hash(&mut h);
    } else {
        n.key.hash(&mut h);
    }
    h.finish()
}

/// Somebody touched something in a view.
#[derive(Clone, Debug, PartialEq)]
pub struct Tap {
    pub of: Name,
    pub view: Rc<str>,
    pub rev: u64,
    pub handler: u32,
    pub value: Option<Value>,
}

/// What can be done with an extension in the settings.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Switch,
    /// Show its settings, or hide them.
    Unfold,
    Folder,
    Update,
    Restart,
    CopyLog,
    Remove,
    Set(Name, String),
}

/// An extension that somebody is about to let in.
pub struct Offer {
    pub manifest: Rc<Manifest>,
    pub dir: PathBuf,
    /// The user is asked for the second time.
    pub sure: bool,
    /// It is there already and wants more than before.
    pub more: bool,
    /// It comes from the list, and whether somebody has read it. Otherwise it is from the folder of its author.
    pub verified: Option<bool>,
}

#[derive(Default)]
pub struct Exts {
    pub all: Vec<Ext>,
    /// Those that could not be read, and why.
    pub broken: BTreeMap<String, (Record, String)>,
    pub offer: Option<Offer>,
    pub shop: crate::shop::Shop,
    /// The one whose settings are shown.
    pub unfolded: Option<Name>,
    /// Whose view is open in the place of one of Smooth. Decided when it opens, so that it does not change under the pointer.
    pub stands_in: Option<(&'static str, Name)>,
    /// A slider that is being moved, and where it is.
    pub slid: Option<(Name, u64, f32)>,
}
impl Exts {
    pub fn get(&self, n: Name) -> Option<&Ext> {
        self.all.iter().find(|e| e.name == n)
    }
    /// The newer version of one from the list, if there is one for it.
    pub fn update_of(&self, n: Name) -> Option<&Listed> {
        let e = self.get(n).filter(|e| e.record.folder.is_none())?;
        self.shop.list.get(n.as_str()).filter(|l| l.updates(&e.manifest.version, e.record.verified))
    }
    /// Why it was switched off for everybody. What somebody writes themselves is their own business.
    pub fn blocked(&self, e: &Ext) -> Option<&str> {
        self.shop.list.blocked(e.name.as_str()).filter(|_| e.record.folder.is_none())
    }
    fn get_mut(&mut self, n: Name) -> Option<&mut Ext> {
        self.all.iter_mut().find(|e| e.name == n)
    }
    /// Whether there is such an island at the moment.
    pub fn has(&self, p: Part) -> bool {
        self.get(p.of).is_some_and(|e| e.record.on && e.manifest.islands.iter().any(|i| i.id == p.id.as_str()))
    }
    pub fn island(&self, p: Part) -> Option<(&Ext, &manifest::Island)> {
        let e = self.get(p.of)?;
        Some((e, e.manifest.islands.iter().find(|i| i.id == p.id.as_str())?))
    }
    /// The islands of all that are switched on.
    pub fn islands(&self) -> impl Iterator<Item = Island> + '_ {
        self.all.iter().filter(|e| e.record.on).flat_map(|e| e.manifest.islands.iter().map(|i| Island::Extension(e.part(&i.id))))
    }
    pub fn theme(&self) -> Option<(&Ext, &Theme)> {
        self.all.iter().filter(|e| e.record.on).find_map(|e| Some((e, e.manifest.theme.as_ref()?)))
    }
    /// The one that draws this view of Smooth instead.
    fn replaces(&self, view: &str) -> Option<&Ext> {
        self.all.iter().find(|e| e.record.on && e.manifest.replaces.iter().any(|v| v == view))
    }
    /// Whose view that is, and its name, if it is one of an extension.
    pub fn of(&self, w: &What) -> Option<(&Ext, String)> {
        match w {
            What::Island(Island::Extension(p)) => Some((self.get(p.of)?, format!("island:{}", p.id.as_str()))),
            What::Widget(Island::Extension(p)) => Some((self.get(p.of)?, format!("panel:{}", p.id.as_str()))),
            w => {
                let view = replaceable(w)?;
                let (_, n) = self.stands_in.filter(|s| s.0 == view)?;
                let name = format!("view:{view}");
                self.get(n).filter(|e| e.record.on && e.views.contains_key(&name)).map(|e| (e, name))
            }
        }
    }
}
/// What the format calls a view that can be replaced.
fn replaceable(w: &What) -> Option<&'static str> {
    Some(match w {
        What::Switcher => "switcher",
        What::Home => "home",
        What::Player => "player",
        What::Calendar => "calendar",
        What::Weather => "weather",
        _ => return None,
    })
}

/// What comes from the process of an extension, or from the threads that work for it.
pub enum Event {
    /// Its process is there, or why it is not.
    Born(Result<Jail, String>),
    Said(Result<Said, String>),
    Ended(u32),
    /// The answer to a question.
    Answer(u64, Result<Value, String>),
}

/// A process that runs, or is about to.
struct Live {
    /// Which start this is. What an earlier one still says does not count.
    turn: u64,
    jail: Option<Jail>,
    /// Said before there was somebody to hear it.
    waiting: Vec<String>,
    told: HashMap<&'static str, String>,
    seen: Vec<String>,
    clicked: Option<Instant>,
    open: Arc<AtomicUsize>,
    minute: (Instant, u32),
}
impl Live {
    fn say(&mut self, t: &Tell) -> bool {
        match &self.jail {
            Some(j) => j.say(t.line()),
            None => {
                self.waiting.push(t.line());
                true
            }
        }
    }
    fn just_clicked(&self) -> bool {
        self.clicked.is_some_and(|t| t.elapsed() < CLICK)
    }
}

/// The part of the program that looks after them.
#[derive(Default)]
pub struct Keeper {
    live: HashMap<Name, Live>,
    turns: u64,
    /// The number of the newest data, and that of the newest list for the switcher.
    number: u64,
    list: u64,
    starts: HashMap<Name, VecDeque<Instant>>,
    /// To be started again at that time, and whether its files are different since.
    again: Vec<(Name, Instant, bool)>,
    folders: HashMap<Name, smooth_platform::files::Watch>,
    queries: u64,
    /// Smooth has crashed more than once in a row, so this time they stay away.
    pub calm: bool,
    /// The typeface in use.
    font: Option<String>,
}

/// A mistake in one line, with its place.
fn brief(why: &str) -> String {
    let mut l = why.lines().map(str::trim);
    let what = l.next().unwrap_or_default();
    match l.find(|l| l.starts_with("at ")) {
        // Inside of a function it is `at name (file:line:column)`.
        Some(at) => format!("{what} ({})", at.rsplit_once('(').map_or(&at[3..], |a| a.1).trim_end_matches(')')),
        None => what.into(),
    }
}
pub fn installed(id: &str) -> PathBuf {
    file("extensions").join(id)
}
/// Read what an extension says about itself.
pub fn read(dir: &Path) -> Result<Manifest, String> {
    let bytes = std::fs::read(dir.join(manifest::FILE)).map_err(|e| format!("{}: {e}", manifest::FILE))?;
    let text = store::text(&bytes).ok_or(format!("{} is not a text", manifest::FILE))?;
    Manifest::parse(&text).map_err(|e| format!("{}: {e}", manifest::FILE))
}
/// All scripts in its folder, by the names they import each other with.
fn scripts(dir: &Path) -> Result<BTreeMap<String, String>, String> {
    fn add(dir: &Path, under: &str, left: &mut usize, out: &mut BTreeMap<String, String>) -> Result<(), String> {
        for e in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
            let name = format!("{under}{}", e.file_name().to_string_lossy());
            let Ok(kind) = e.file_type() else { continue };
            // A link could lead out of the folder.
            if kind.is_dir() && manifest::is_file(&name) && !name.ends_with("node_modules") {
                add(&e.path(), &format!("{name}/"), left, out)?;
            } else if kind.is_file() && manifest::is_file(&name) && name.ends_with(".js") {
                let text = std::fs::read(e.path()).ok().and_then(|b| store::text(&b)).ok_or(format!("{name} cannot be read"))?;
                *left = left.checked_sub(text.len()).ok_or("the scripts have more than 2 MB")?;
                out.insert(name, text);
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    add(dir, "", &mut { SCRIPTS }, &mut out)?;
    Ok(out)
}
/// Start its process. Takes a moment, so not on the thread of the interface.
pub fn born(e: &Ext, name: &str, dark: bool, hear: impl Fn(Event) + Send + Sync + 'static) {
    let (dir, name) = (e.dir.clone(), name.to_string());
    let Some(main) = e.manifest.main.clone() else { return };
    let (settings, storage) = (e.record.told(&e.manifest), e.record.storage.clone());
    let hear = Arc::new(hear);
    util::thread("extension", move || {
        let start = || {
            let files = scripts(&dir)?;
            if !files.contains_key(&main) {
                return Err(format!("there is no {main}"));
            }
            let exe = crate::shop::host()?;
            let h = hear.clone();
            let j = Jail::new(&exe, &name, move |x| match x {
                jail::Heard::Line(l) => h(Event::Said(Said::parse(&l))),
                jail::Heard::Ended(code) => h(Event::Ended(code)),
            });
            let j = j.map_err(|e| format!("{}: {}", exe.display(), e.message()))?;
            let (locale, version) = (smooth_core::i18n::tag().to_string(), env!("CARGO_PKG_VERSION").to_string());
            j.say(Tell::Start { main, files, settings, storage, locale, version, dark }.line());
            Ok(j)
        };
        hear(Event::Born(start()));
    });
}

/// The windows as a script sees them, the last used one first.
fn windows(st: &State, order: impl Iterator<Item = isize>) -> Value {
    let one = |h: isize| {
        let w = st.wins.iter().find(|w| w.hwnd == h)?;
        let app = st.owner.get(&h).cloned().unwrap_or_default();
        Some(json!({"id": h as i64, "title": w.title, "app": app, "name": st.app_name(&app), "active": h == st.active, "minimized": w.minimized}))
    };
    order.filter_map(one).collect()
}
fn song(st: &State) -> Value {
    let Some(t) = &st.track else { return json!({}) };
    let at = std::time::SystemTime::now().checked_sub(t.at.elapsed()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
    json!({"title": t.title, "artist": t.artist, "playing": t.playing, "position": t.position, "length": t.duration, "at": at / 100 * 100})
}
/// An answer from the network, for the script.
fn answered(r: web::Reply) -> Value {
    let headers: BTreeMap<_, _> = r.headers.into_iter().filter(|h| h.0 != "set-cookie").collect();
    json!({"status": r.status, "url": r.url.to_string(), "headers": headers, "body": String::from_utf8_lossy(&r.body)})
}
fn load(st: &State) -> Value {
    let s = &st.stats;
    json!({"cpu": s.cpu, "memory": s.mem_used as f64 / s.mem_total.max(1) as f64, "down": s.down.round(), "up": s.up.round()})
}

impl App {
    /// Find those that are installed.
    pub fn find_extensions(&mut self) {
        let all: BTreeMap<String, Record> = store::load_with(&file(RECORDS), vault::unseal);
        for (id, r) in all {
            let dir = r.folder.as_ref().map_or_else(|| installed(&id), PathBuf::from);
            match read(&dir).and_then(|m| if m.id == id { Ok(m) } else { Err(format!("it calls itself {} now", m.id)) }) {
                Ok(m) => self.st.exts.all.push(Ext::new(m, r, dir)),
                Err(e) => drop(self.st.exts.broken.insert(id, (r, e))),
            }
        }
        self.ext.calm = self.run.crashes >= 2;
    }
    /// Once the bar is there.
    pub fn start_extensions(&mut self) {
        for n in self.st.exts.all.iter().map(|e| e.name).collect::<Vec<_>>() {
            self.look_after(n);
        }
    }
    /// They all speak another language now.
    pub fn restart_extensions(&mut self) {
        for n in self.ext.live.keys().copied().collect::<Vec<_>>() {
            self.start_anew(n);
        }
    }
    /// The typeface, which a theme can choose. What was measured with another one does not count any more.
    pub fn typeface(&mut self) {
        let font = Some(self.st.font().to_string());
        if self.ext.font != font {
            self.gfx.shared.set_family(font.as_deref().unwrap_or_default());
            self.ext.font = font;
        }
        self.st.exts.all.iter().flat_map(|e| e.views.values()).for_each(|v| *v.laid.borrow_mut() = None);
    }
    /// The fields in the settings begin with what is set.
    pub fn fill_settings(&mut self) {
        for e in &self.st.exts.all {
            for s in &e.manifest.settings {
                let text = if s.kind == SettingKind::Secret { "" } else { e.record.value(s) };
                self.st.drafts.insert(Field::ExtSetting(e.name, Name::new(&s.key)), TextBox::new(text));
            }
        }
    }
    /// What is to be written down about them.
    pub fn records(&self) -> BTreeMap<&str, &Record> {
        let e = &self.st.exts;
        e.all.iter().map(|e| (e.name.as_str(), &e.record)).chain(e.broken.iter().map(|(id, b)| (id.as_str(), &b.0))).collect()
    }
    pub fn keep_records(&mut self) {
        self.unsaved.extensions = true;
        self.after(Tick::Save, 1500);
    }
    fn troubled(&mut self, n: Name, why: &str) {
        if let Some(e) = self.st.exts.get_mut(n) {
            e.note(Level::Error, why);
            e.trouble = Some(brief(why));
        }
        self.dirty |= topic::EXT | topic::VIEW;
    }

    // Its process.

    /// Start it if it has to run, and keep an eye on the folder of its author.
    fn look_after(&mut self, n: Name) {
        let Some(e) = self.st.exts.get(n).filter(|e| e.record.on) else { return };
        if e.record.folder.is_some() && !self.ext.folders.contains_key(&n) {
            let link = self.link.clone();
            if let Some(w) = smooth_platform::files::watch(&e.dir, true, move || link.send(Msg::ExtensionWritten(n))) {
                self.ext.folders.insert(n, w);
            }
        }
        if !e.manifest.wants.within(&e.record.allowed) {
            return self.troubled(n, tr("This version wants more than you have allowed"));
        }
        if self.ext.calm {
            return self.troubled(n, tr("Left out after Smooth has crashed several times"));
        }
        if e.manifest.main.is_none() || self.ext.live.contains_key(&n) {
            return;
        }
        let starts = self.ext.starts.entry(n).or_default();
        starts.retain(|t| t.elapsed() < WHILE);
        if starts.len() >= STARTS {
            return self.troubled(n, tr("It has stopped several times in a row"));
        }
        starts.push_back(Instant::now());
        self.ext.turns += 1;
        let turn = self.ext.turns;
        let live = Live { turn, jail: None, waiting: vec![], told: HashMap::new(), seen: vec![], clicked: None, open: Default::default(), minute: (Instant::now(), 0) };
        self.ext.live.insert(n, live);
        let link = self.link.clone();
        born(e, n.as_str(), self.st.pal.dark, sends(link, n, turn));
        self.dirty |= topic::EXT;
    }
    pub fn end(&mut self, n: Name) {
        self.ext.live.remove(&n);
        self.ext.again.retain(|a| a.0 != n);
        if let Some(e) = self.st.exts.get_mut(n) {
            e.views.clear();
            e.hits.clear();
        }
        self.dirty |= topic::EXT | topic::SEARCH;
    }
    /// From the beginning, because somebody wants it.
    fn start_anew(&mut self, n: Name) {
        self.end(n);
        self.ext.starts.remove(&n);
        self.ext.folders.remove(&n);
        if let Some(e) = self.st.exts.get_mut(n) {
            e.trouble = None;
        }
        self.look_after(n);
    }
    /// Something in the folder of its author was written.
    pub fn extension_written(&mut self, n: Name) {
        self.ext.again.retain(|a| a.0 != n);
        self.ext.again.push((n, Instant::now() + Duration::from_millis(300), true));
        self.next_start();
    }
    fn next_start(&mut self) {
        self.cancel(Tick::Extensions);
        if let Some(t) = self.ext.again.iter().map(|a| a.1).min() {
            self.at(Tick::Extensions, t);
        }
    }
    pub fn due_extensions(&mut self) {
        let now = Instant::now();
        let due: Vec<(Name, bool)> = self.ext.again.iter().filter(|a| a.1 <= now).map(|a| (a.0, a.2)).collect();
        self.ext.again.retain(|a| a.1 > now);
        for (n, written) in due {
            if written {
                self.reload(n);
            } else {
                self.look_after(n);
            }
        }
        self.next_start();
    }
    /// Its files are different.
    pub fn reload(&mut self, n: Name) {
        let Some(e) = self.st.exts.get_mut(n) else { return };
        match read(&e.dir).and_then(|m| if m.id == n.as_str() { Ok(m) } else { Err("the id has changed, so it has to be added again".into()) }) {
            Ok(m) => e.manifest = m.into(),
            Err(why) => return self.troubled(n, &why),
        }
        let (on, themed) = (e.record.on, e.manifest.theme.is_some());
        self.forget_their_pictures();
        if on {
            self.start_anew(n);
        }
        if on && themed {
            self.look();
            self.restyle();
        }
        self.dirty = topic::ALL;
    }

    /// Under the same names there may be others now.
    fn forget_their_pictures(&mut self) {
        self.st.icons.borrow_mut().retain(|k, _| !k.starts_with(crate::views::ext::PICTURE) && !k.starts_with(crate::views::ext::BANNER));
    }

    /// Something has come from a process, or for it.
    pub fn heard(&mut self, n: Name, turn: u64, ev: Event) {
        let Some(live) = self.ext.live.get_mut(&n).filter(|l| l.turn == turn) else { return };
        match ev {
            Event::Born(Ok(j)) => {
                let fine = std::mem::take(&mut live.waiting).into_iter().all(|l| j.say(l));
                live.jail = Some(j);
                if !fine {
                    self.fell(n, "it does not listen");
                }
                self.dirty |= topic::EXT;
            }
            Event::Born(Err(why)) => {
                self.ext.live.remove(&n);
                self.troubled(n, &why);
                // There is no network yet, most likely. That is nothing to hold against the extension.
                if crate::shop::no_host() {
                    self.ext.starts.remove(&n);
                    self.ext.again.push((n, Instant::now() + Duration::from_secs(60), false));
                    self.next_start();
                }
            }
            Event::Ended(code) => self.fell(n, &format!("its process has ended with {code:#x}")),
            Event::Said(Err(why)) => self.troubled(n, &why),
            Event::Said(Ok(said)) => self.said(n, said),
            Event::Answer(id, r) => {
                let (ok, value) = match r {
                    Ok(v) => (true, v),
                    Err(e) => (false, Value::String(e)),
                };
                live.say(&Tell::Answer { id, ok, value });
            }
        }
    }
    fn fell(&mut self, n: Name, why: &str) {
        self.end(n);
        self.troubled(n, why);
        let before = self.ext.starts.get(&n).map_or(0, |s| s.len());
        self.ext.again.push((n, Instant::now() + Duration::from_millis([500, 5_000, 20_000][before.saturating_sub(1).min(2)]), false));
        self.next_start();
    }
    fn said(&mut self, n: Name, said: Said) {
        let Some(e) = self.st.exts.get_mut(n) else { return };
        match said {
            Said::View { view, tree, rev, after } => {
                let drafts = match e.show(view, tree, rev, after) {
                    Ok(d) => d,
                    Err(why) => return self.troubled(n, &why),
                };
                // What a slider shows comes from the script again, unless a finger is still on it.
                if !matches!(self.grab, crate::input::Grab::Slide(..)) {
                    self.st.exts.slid.take_if(|s| s.0 == n);
                }
                for (f, text) in drafts {
                    if self.st.draft(f) != text {
                        self.st.drafts.insert(f, TextBox::new(&text));
                    }
                }
                self.dirty |= topic::EXT;
            }
            Said::Hits { query, hits } => {
                if query == e.query {
                    (e.hits, e.answered) = (hits, query);
                    self.found_more();
                }
            }
            Said::Ask { id, want } => {
                let answer = self.wants(n, id, want);
                if let (Some(r), Some(l)) = (answer, self.ext.live.get(&n)) {
                    let turn = l.turn;
                    self.heard(n, turn, Event::Answer(id, r));
                }
            }
            Said::Log { level, text } => {
                e.note(level, &text);
                self.dirty |= topic::VIEW;
            }
            Said::Failed { text } => self.troubled(n, &text),
        }
    }

    // What it asks for.

    /// Do what it wants, if it may. `None`: the answer comes later.
    fn wants(&mut self, n: Name, id: u64, want: Want) -> Option<Result<Value, String>> {
        let live = self.ext.live.get_mut(&n)?;
        let e = self.st.exts.get_mut(n)?;
        let (wants, clicked) = (e.manifest.wants.clone(), live.just_clicked());
        let done = Some(Ok(Value::Null));
        let no = |what: &str| Some(Err(format!("[permissions] has no {what}")));
        let click = || Some(Err("only right after a click".to_string()));
        match want {
            Want::Fetch(f) => {
                if live.minute.0.elapsed() > Duration::from_secs(60) {
                    live.minute = (Instant::now(), 0);
                }
                if live.minute.1 >= MINUTE || live.open.load(SeqCst) >= OPEN {
                    return Some(Err(format!("at most {OPEN} requests at a time and {MINUTE} in a minute")));
                }
                live.minute.1 += 1;
                let Some(url) = url::parse(&f.url) else { return Some(Err(format!("{} cannot be asked", smooth_core::ext::tame(&f.url, 200)))) };
                let headers = match e.record.headers(&e.manifest, &url, &f.headers) {
                    Ok(h) => h,
                    Err(why) => return Some(Err(why)),
                };
                let places = e.record.places(&e.manifest);
                let q = web::Request { method: f.method, headers, body: f.body.unwrap_or_default().into_bytes() };
                let (open, hear) = (live.open.clone(), sends(self.link.clone(), n, live.turn));
                open.fetch_add(1, SeqCst);
                util::thread("ext-fetch", move || {
                    let r = web::ask(url, q, ANSWER, |u| places.iter().any(|p| p.holds(u))).map(answered);
                    open.fetch_sub(1, SeqCst);
                    hear(Event::Answer(id, r));
                });
                None
            }
            Want::Open { .. } | Want::Copy { .. } if !clicked => click(),
            Want::Open { url } => match url::parse(&url) {
                Some(u) => {
                    self.close(false);
                    self.act(Act::Url(u.to_string()), self.keyboard());
                    done
                }
                None => Some(Err(format!("{} cannot be opened", smooth_core::ext::tame(&url, 200)))),
            },
            Want::Copy { text } => {
                if self.copy(&text) {
                    self.say(tr("Copied"), &text);
                }
                done
            }
            Want::Store { key, value } => {
                let r = e.record.store(&key, value);
                self.keep_records();
                Some(r.map(|()| Value::Null))
            }
            Want::Registry { path, name } => {
                if !wants.reads(&path) {
                    return no(&format!("registry = [\"{}\"]", path.escape_default()));
                }
                let text = util::reg_text(HKEY_CURRENT_USER, &path, &name).map(Value::from);
                Some(Ok(text.or_else(|| util::reg_u32(HKEY_CURRENT_USER, &path, &name).map(Value::from)).unwrap_or_default()))
            }
            Want::Media { .. } if !wants.media => no("media = true"),
            Want::Media { key } => {
                let c = match key.as_str() {
                    "play-pause" => media::Cmd::Toggle,
                    "next" => media::Cmd::Next,
                    "previous" => media::Cmd::Prev,
                    _ => return Some(Err(format!("there is no key {}", smooth_core::ext::tame(&key, 40)))),
                };
                let _ = self.to.media.send(c);
                done
            }
            Want::Window { .. } if !wants.windows => no("windows = true"),
            Want::Window { .. } if !clicked => click(),
            Want::Window { id, act } => {
                let Some(h) = self.st.wins.iter().map(|w| w.hwnd).find(|h| *h as i64 == id) else { return Some(Err("that window is gone".into())) };
                match act {
                    WindowAct::Focus => self.pick_window(h),
                    WindowAct::Close => self.close_window(h),
                    WindowAct::Minimize => wins::minimize(h),
                }
                done
            }
            Want::Close => {
                let own = self.panel().is_some_and(|w| *w == What::Start && clicked || self.st.exts.of(w).is_some_and(|(e, _)| e.name == n));
                if own {
                    self.close(true);
                }
                done
            }
        }
    }

    // What it is told.

    /// Say what can be seen of each, and what has changed of what it knows.
    pub fn tell_extensions(&mut self, dirty: topic::Topics) {
        if self.ext.live.is_empty() {
            return;
        }
        let bars: Vec<isize> = if self.visible { self.screens.iter().filter(|s| s.side == crate::overlay::Side::Here).map(|s| s.m.id).collect() } else { vec![] };
        let on_bar: BTreeSet<Part> = bars.iter().flat_map(|m| self.st.islands_on(*m)).filter_map(|i| if let Island::Extension(p) = i { Some(p) } else { None }).collect();
        let open = self.panel().cloned();
        let switching = !self.switch_all.is_empty();
        let mut lost = vec![];
        let names: Vec<Name> = self.ext.live.keys().copied().collect();
        for n in names {
            let Some(e) = self.st.exts.get(n) else { continue };
            let (wants, mut see) = (e.manifest.wants.clone(), vec![]);
            for i in &e.manifest.islands {
                let p = e.part(&i.id);
                if on_bar.contains(&p) {
                    see.push(format!("island:{}", i.id));
                }
                // Once in advance, so that there is something to show when it opens.
                let name = format!("panel:{}", i.id);
                if i.panel && (open == Some(What::Widget(Island::Extension(p))) || !e.views.contains_key(&name)) {
                    see.push(name);
                }
            }
            for v in &e.manifest.replaces {
                let name = format!("view:{v}");
                let shown = open.as_ref().is_some_and(|w| replaceable(w) == Some(v)) || v == "switcher" && switching;
                if shown || !e.views.contains_key(&name) && v != "switcher" {
                    see.push(name);
                }
            }
            let Some(live) = self.ext.live.get(&n) else { continue };
            let mut news: Vec<(&'static str, Value, String)> = vec![];
            let mut know = |topic: &'static str, when: topic::Topics, may: bool, what: &dyn Fn() -> Value| {
                if may && (dirty & when != 0 || !live.told.contains_key(topic)) {
                    let v = what();
                    let line = v.to_string();
                    if live.told.get(topic) != Some(&line) {
                        news.push((topic, v, line));
                    }
                }
            };
            let (st, seen) = (&self.st, !see.is_empty());
            know("theme", topic::ALL, true, &|| json!({"dark": st.pal.dark, "upright": st.cfg.bar.edge.upright()}));
            know("settings", topic::EXT | topic::VIEW, true, &|| json!(e.record.told(&e.manifest)));
            know("media", topic::MEDIA, wants.media, &|| song(st));
            know("windows", topic::APPS, wants.windows, &|| windows(st, self.recent.iter().copied()));
            know("system", topic::STATS, wants.system && seen, &|| load(st));
            let mut lines: Vec<Tell> = vec![];
            for (topic, value, _) in &news {
                self.ext.number += 1;
                lines.push(Tell::Data { topic: topic.to_string(), number: self.ext.number, value: value.clone() });
            }
            let Some(live) = self.ext.live.get_mut(&n) else { continue };
            live.told.extend(news.into_iter().map(|(t, _, line)| (t, line)));
            if live.seen != see {
                lines.push(Tell::See { views: see.clone() });
                live.seen = see;
            }
            if !lines.iter().all(|l| live.say(l)) {
                lost.push(n);
            }
        }
        for n in lost {
            self.fell(n, "it does not listen");
        }
    }
    /// Whether one that can be seen wants to know how busy the computer is.
    pub fn meters_for_extensions(&self) -> bool {
        self.ext.live.iter().any(|(n, l)| !l.seen.is_empty() && self.st.exts.get(*n).is_some_and(|e| e.manifest.wants.system))
    }

    /// Decide who draws what is about to open.
    pub fn stand_in(&mut self, w: &What) {
        let Some(view) = replaceable(w) else { return };
        let ready = |e: &&Ext| {
            let v = e.views.get(&format!("view:{view}"));
            // An old list of windows would be worse than that of Smooth.
            v.is_some_and(|v| view != "switcher" || v.after >= self.ext.list) && self.ext.live.contains_key(&e.name)
        };
        self.st.exts.stands_in = self.st.exts.replaces(view).filter(ready).map(|e| (view, e.name));
    }
    /// Show the windows to choose from to whoever draws them instead. `fresh`: not only another one of them is chosen.
    pub fn tell_switcher(&mut self, fresh: bool) {
        let Some(n) = self.st.exts.replaces("switcher").map(|e| e.name) else { return };
        if !self.ext.live.contains_key(&n) {
            return;
        }
        self.ext.number += 1;
        if fresh {
            self.ext.list = self.ext.number;
            self.later(Tick::Late, LATE);
        }
        let st = &self.st;
        let (w, h) = self.screen(self.switch_on).map_or((1920.0, 1080.0), |s| (s.ctx.w, s.ctx.h));
        let value = json!({"room": [(w * 0.92).floor(), (h * 0.86).floor()], "windows": windows(st, st.switch.iter().copied()), "selected": st.selected, "query": st.query(Field::Filter)});
        let Some(live) = self.ext.live.get_mut(&n) else { return };
        if !live.seen.iter().any(|v| v == "view:switcher") {
            live.seen.push("view:switcher".into());
            live.say(&Tell::See { views: live.seen.clone() });
        }
        live.say(&Tell::Data { topic: "switcher".into(), number: self.ext.number, value });
    }
    /// It had its time to show the new list.
    pub fn late(&mut self) {
        let Some(("switcher", n)) = self.st.exts.stands_in.filter(|_| self.panel() == Some(&What::Switcher)) else { return };
        let there = self.st.exts.get(n).and_then(|e| e.view("view:switcher")).is_some_and(|v| v.after >= self.ext.list);
        if !there {
            self.st.exts.stands_in = None;
            self.troubled(n, "the list of windows came too late, so the one of Smooth was shown");
        }
    }

    // The search.

    /// Ask those that find something for what is typed.
    pub fn ask_extensions(&mut self, typed: &str) {
        let typed = typed.trim_start();
        let low = typed.to_lowercase();
        self.ext.queries += 1;
        let (query, mut asked) = (self.ext.queries, false);
        for e in &mut self.st.exts.all {
            let Some(s) = e.manifest.search.as_ref().filter(|_| e.record.on) else { continue };
            e.query = query;
            let rest = low.strip_prefix(&s.prefix).filter(|r| !r.trim().is_empty());
            let Some((rest, live)) = rest.zip(self.ext.live.get_mut(&e.name)) else {
                e.hits.clear();
                continue;
            };
            // As it was typed: the end of it is as long as that in small letters, apart from a few languages.
            let text = typed.get(typed.len().saturating_sub(rest.len())..).unwrap_or(rest).trim();
            live.say(&Tell::Query { query, text: text.into() });
            asked = true;
        }
        if asked {
            self.later(Tick::Hits, 400);
        }
    }
    /// What was found for an earlier text leaves if nothing new comes.
    pub fn forget_hits(&mut self) {
        let old: Vec<_> = self.st.exts.all.iter_mut().filter(|e| e.answered != e.query && !e.hits.is_empty()).collect();
        if !old.is_empty() {
            old.into_iter().for_each(|e| e.hits.clear());
            self.found_more();
        }
    }
    fn found_more(&mut self) {
        self.refresh_search();
        self.dirty |= topic::SEARCH;
    }

    // What the user does.

    pub fn tap(&mut self, t: Tap) {
        if let Some(l) = self.ext.live.get_mut(&t.of) {
            l.clicked = Some(Instant::now());
            l.say(&Tell::Event { view: t.view.to_string(), rev: t.rev, handler: t.handler, value: t.value });
        }
    }
    /// The text of one of its fields has changed, or Enter was pressed in it.
    pub fn typed_for(&mut self, n: Name, id: u64, enter: bool) {
        let text = self.st.query(Field::Ext(n, id)).into_owned();
        let Some((view, v, node)) = self.st.exts.get(n).and_then(|e| e.piece(id)) else { return };
        let Some(handler) = (if enter { node.submit } else { node.change }) else { return };
        self.tap(Tap { of: n, view: view.into(), rev: v.rev, handler, value: Some(text.into()) });
    }
    pub fn slid(&mut self, n: Name, id: u64, to: f32) {
        // In steps that can be seen, and no more often.
        let to = (to * 200.0).round() / 200.0;
        if self.st.exts.slid == Some((n, id, to)) {
            return;
        }
        self.st.exts.slid = Some((n, id, to));
        self.dirty |= topic::EXT;
        let Some((view, v, node)) = self.st.exts.get(n).and_then(|e| e.piece(id)) else { return };
        let Some(handler) = node.change else { return };
        self.tap(Tap { of: n, view: view.into(), rev: v.rev, handler, value: Some(to.into()) });
    }

    /// Look at an extension in a folder, and ask whether it may come in.
    pub fn offer_extension(&mut self, dir: PathBuf) {
        match read(&dir) {
            Ok(m) => {
                let more = self.st.exts.all.iter().any(|e| e.manifest.id == m.id);
                self.st.exts.offer = Some(Offer { manifest: m.into(), dir, sure: false, more, verified: None });
                self.open(What::Consent, None, None);
            }
            Err(e) => self.say(tr("This extension cannot be added"), &e),
        }
    }
    /// The user has said yes. For what says much about somebody, that takes two of them.
    pub fn consent(&mut self) {
        let Some(o) = &mut self.st.exts.offer else { return };
        if !o.sure && o.verified != Some(true) && o.manifest.wants.sensitive() {
            o.sure = true;
            self.dirty |= topic::VIEW;
            return;
        }
        let Some(Offer { manifest, mut dir, verified, .. }) = self.st.exts.offer.take() else { return };
        let n = Name::new(&manifest.id);
        if let Some(v) = verified {
            if let Err(why) = self.move_in(&manifest, &dir, v) {
                self.close(true);
                return self.say(tr("This extension cannot be added"), &why);
            }
            dir = installed(&manifest.id);
        }
        let mut record = self.st.exts.broken.remove(&manifest.id).map(|b| b.0).unwrap_or_default();
        self.end(n);
        if let Some(i) = self.st.exts.all.iter().position(|e| e.name == n) {
            record = self.st.exts.all.remove(i).record;
        }
        (record.on, record.folder, record.allowed) = (true, verified.is_none().then(|| dir.to_string_lossy().into_owned()), manifest.wants.clone());
        record.verified = verified == Some(true);
        let e = Ext::new((*manifest).clone(), record, dir);
        self.st.exts.all.push(e);
        self.st.exts.all.sort_by_key(|e| e.manifest.name.to_lowercase());
        self.st.exts.unfolded = Some(n);
        self.forget_their_pictures();
        self.switched_on(n);
        self.keep_records();
        self.open(What::Settings(Page::Extensions), None, None);
    }
    fn switched_on(&mut self, n: Name) {
        let Some(e) = self.st.exts.get(n) else { return };
        let (themed, islands) = (e.manifest.theme.is_some(), e.manifest.islands.iter().map(|i| Island::Extension(e.part(&i.id))).collect::<Vec<_>>());
        if themed {
            // Two of them would be a mixture that nobody has made.
            self.st.exts.all.iter_mut().filter(|e| e.name != n && e.manifest.theme.is_some()).for_each(|e| e.record.on = false);
        }
        let new: Vec<Island> = islands.into_iter().filter(|i| self.st.cfg.bar.zone(*i).is_none()).collect();
        self.set(|c| new.iter().for_each(|i| c.bar.put(*i, Some(Zone::Right))));
        self.start_anew(n);
        self.restyled(themed);
    }
    fn restyled(&mut self, themed: bool) {
        if themed {
            self.look();
            self.restyle();
        }
        self.dirty = topic::ALL;
    }
    pub fn with_extension(&mut self, n: Name, what: Do) {
        let out = self.st.exts.get(n).is_some_and(|e| self.st.exts.blocked(e).is_some());
        let Some(e) = self.st.exts.get_mut(n) else {
            // One that cannot be read can only go.
            if what == Do::Remove && self.st.exts.broken.remove(n.as_str()).is_some() {
                self.keep_records();
                self.dirty |= topic::VIEW;
            }
            return;
        };
        let themed = e.manifest.theme.is_some();
        self.dirty |= topic::VIEW | topic::EXT;
        if what == Do::Switch && !e.record.on && out {
            return;
        }
        match what {
            Do::Switch => {
                e.record.on ^= true;
                if e.record.on {
                    self.switched_on(n);
                } else {
                    e.trouble = None;
                    self.end(n);
                    self.ext.folders.remove(&n);
                    self.restyled(themed);
                }
                self.keep_records();
            }
            Do::Unfold => self.st.exts.unfolded = Some(n).filter(|n| self.st.exts.unfolded != Some(*n)),
            Do::Update => self.fetch_listed(n.as_str(), crate::shop::For::Update),
            Do::Folder => {
                let p = e.dir.to_string_lossy().into_owned();
                self.act(Act::Url(p), self.keyboard());
            }
            Do::Restart if !e.manifest.wants.within(&e.record.allowed) => {
                let dir = e.dir.clone();
                self.offer_extension(dir);
            }
            Do::Restart => {
                self.ext.starts.remove(&n);
                self.reload(n);
            }
            Do::CopyLog => {
                let all: Vec<String> = e.log.iter().map(|(l, t)| format!("{l:?}: {t}")).collect();
                self.copy(&all.join("\n"));
            }
            Do::Set(key, v) => {
                let m = e.manifest.clone();
                if let Some(s) = m.setting(key.as_str()) {
                    e.record.set(s, &v);
                    self.keep_records();
                }
            }
            Do::Remove => {
                let own = e.record.folder.is_none();
                self.end(n);
                self.ext.folders.remove(&n);
                self.st.exts.all.retain(|e| e.name != n);
                self.st.drafts.retain(|f, _| !matches!(f, Field::Ext(x, _) | Field::ExtSetting(x, _) if *x == n));
                self.set(|c| {
                    let of = |i: &Island| matches!(i, Island::Extension(p) if p.of == n);
                    for z in smooth_core::config::Bar::ZONES {
                        for i in c.bar.row(z).iter().copied().filter(of).collect::<Vec<_>>() {
                            c.bar.put(i, None);
                        }
                    }
                });
                self.restyled(themed);
                self.keep_records();
                util::thread("forget", move || {
                    // The process has to be gone first.
                    std::thread::sleep(Duration::from_secs(1));
                    jail::forget(n.as_str());
                    if own {
                        let _ = std::fs::remove_dir_all(installed(n.as_str()));
                    }
                });
            }
        }
    }
    /// A setting that was typed in counts when its field is left.
    pub fn typed_setting(&mut self, n: Name, key: Name, text: &str) {
        let secret = self.st.setting_kind(n, key) == Some(SettingKind::Secret);
        if secret {
            self.st.drafts.remove(&Field::ExtSetting(n, key));
            if text.is_empty() {
                return;
            }
        }
        self.with_extension(n, Do::Set(key, text.into()));
    }
}
fn sends(link: Link, n: Name, turn: u64) -> impl Fn(Event) + Send + Sync + 'static {
    let link = std::sync::Mutex::new(link);
    move |e| link.lock().unwrap_or_else(|e| e.into_inner()).send(Msg::Extension(n, turn, e))
}

/// What people call a view that can be replaced.
fn named(view: &str) -> &'static str {
    match view {
        "switcher" => "Alt+Tab",
        "home" => tr("Home"),
        "player" => tr("Music"),
        "calendar" => tr("Calendar"),
        _ => tr("Weather"),
    }
}
/// What an extension can do, in words, the worst first. The second of each says whether it is one to think about.
pub fn rights(m: &Manifest) -> Vec<(char, String, bool)> {
    use crate::ui::g;
    let w: &Wants = &m.wants;
    let mut v = vec![];
    if w.windows {
        v.push((g::APPS, tr("See which windows are open and what their titles say").to_string(), true));
    }
    if w.typing {
        v.push((g::SEARCH, tr("Read everything you type into the search of Start").into(), true));
    }
    for k in &w.registry {
        v.push((g::KEY, tr("Read what other programs have stored in {}").replace("{}", k), true));
    }
    if !w.network.is_empty() {
        let all: Vec<String> = w.network.iter().map(|p| p.to_string()).collect();
        v.push((g::GLOBE, tr("Exchange data with {}").replace("{}", &all.join(", ")), w.could_leak()));
    }
    if m.settings.iter().any(|s| s.kind == SettingKind::Address) {
        v.push((g::NETWORK, tr("Exchange data with an address you type in yourself").into(), false));
    }
    if m.settings.iter().any(|s| s.kind == SettingKind::Secret) {
        v.push((g::LOCK, tr("Use a key you type in, without ever seeing it").into(), false));
    }
    if w.media {
        v.push((g::MUSIC, tr("See the song that plays, and control it").into(), false));
    }
    if w.system {
        v.push((g::CPU, tr("See how busy the computer is").into(), false));
    }
    if !m.replaces.is_empty() {
        v.push((g::WINDOW, tr("Show its own version of: {}").replace("{}", &m.replaces.iter().map(|v| named(v)).collect::<Vec<_>>().join(", ")), false));
    }
    v
}

/// Run the extension in a folder for a picture, in a made-up state: until it has shown everything and nothing is on its way.
/// `sample` is a file with what the outside answers: an object with addresses, or `Key\\name` for the registry. Without it the
/// places it may ask are really asked.
pub fn rehearse(st: &mut State, dir: &Path, set: &[(&str, &str)], sample: Option<&Path>, typed: Option<&str>) -> Result<(), String> {
    let m = read(dir)?;
    let mut record = Record { on: true, folder: Some(dir.to_string_lossy().into_owned()), allowed: m.wants.clone(), ..Default::default() };
    for (key, v) in set {
        record.set(m.setting(key).ok_or(format!("there is no setting {key}"))?, v);
    }
    let sample: Option<BTreeMap<String, Value>> = match sample {
        Some(f) => Some(std::fs::read(f).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string())).map_err(|e| format!("{}: {e}", f.display()))?),
        None => None,
    };
    let dir = std::path::absolute(dir).map_err(|e| e.to_string())?;
    let (mut e, m) = (Ext::new(m.clone(), record, dir), m);
    if m.main.is_none() {
        st.exts.all.push(e);
        return Ok(());
    }
    let (to, from) = std::sync::mpsc::channel();
    let to = std::sync::Mutex::new(to);
    let hear = Arc::new(move |ev| drop(to.lock().unwrap_or_else(|e| e.into_inner()).send(ev)));
    // Not its own name, so that one that is installed is left in peace.
    let name = format!("rehearsal.{}", std::process::id());
    let h = hear.clone();
    born(&e, &name, st.pal.dark, move |ev| h(ev));
    let wanted: Vec<String> =
        m.islands.iter().flat_map(|i| std::iter::once(format!("island:{}", i.id)).chain(i.panel.then(|| format!("panel:{}", i.id)))).chain(m.replaces.iter().map(|v| format!("view:{v}"))).collect();
    let (began, mut heard, mut open, mut jail) = (Instant::now(), Instant::now(), 0, None::<Jail>);
    let mut r = Ok(());
    while began.elapsed() < Duration::from_secs(10) {
        let there = jail.is_some() && open == 0 && wanted.iter().all(|v| e.views.contains_key(v)) && (typed.is_none() || e.answered > 0);
        if there && (heard.elapsed() > Duration::from_millis(250) || began.elapsed() > Duration::from_secs(4)) {
            break;
        }
        let Ok(ev) = from.recv_timeout(Duration::from_millis(50)) else { continue };
        match ev {
            Event::Born(Ok(j)) => {
                let w = &m.wants;
                let switcher = json!({"room": [1766, 928], "windows": windows(st, st.switch.iter().copied()), "selected": st.selected, "query": ""});
                let all = [
                    ("theme", true, json!({"dark": st.pal.dark, "upright": st.cfg.bar.edge.upright()})),
                    ("media", w.media, song(st)),
                    ("windows", w.windows, windows(st, st.switch.iter().copied())),
                    ("system", w.system, load(st)),
                    ("switcher", m.replaces.iter().any(|v| v == "switcher"), switcher),
                ];
                for (topic, _, value) in all.into_iter().filter(|a| a.1) {
                    j.say(Tell::Data { topic: topic.into(), number: 1, value }.line());
                }
                j.say(Tell::See { views: wanted.clone() }.line());
                if let Some(text) = typed {
                    e.query = 1;
                    j.say(Tell::Query { query: 1, text: text.into() }.line());
                }
                jail = Some(j);
            }
            Event::Born(Err(why)) => {
                r = Err(why);
                break;
            }
            Event::Ended(code) => {
                r = Err(format!("its process has ended with {code:#x}"));
                break;
            }
            Event::Said(Ok(Said::View { view, tree, rev, after })) => match e.show(view, tree, rev, after) {
                Ok(d) => d.into_iter().for_each(|(f, t)| drop(st.drafts.insert(f, TextBox::new(&t)))),
                Err(why) => eprintln!("error: {why}"),
            },
            Event::Said(Ok(Said::Hits { query, hits })) => (e.hits, e.answered) = (hits, query),
            Event::Said(Ok(Said::Log { level, text })) => {
                eprintln!("{}: {text}", format!("{level:?}").to_lowercase());
                e.note(level, &text);
                continue;
            }
            Event::Said(Ok(Said::Failed { text }) | Err(text)) => {
                eprintln!("error: {text}");
                e.trouble = Some(brief(&text));
            }
            Event::Said(Ok(Said::Ask { id, want })) => {
                open += 1;
                let answer = match (want, &sample) {
                    (Want::Registry { path, name }, _) if !m.wants.reads(&path) => Err(format!("[permissions] has no {path}, where it wants {name}")),
                    (Want::Registry { path, name }, Some(s)) => Ok(s.get(&format!("{path}\\{name}")).cloned().unwrap_or_default()),
                    (Want::Fetch(f), Some(s)) => s.get(&f.url).ok_or(format!("the sample says nothing about {}", f.url)).map(|v| {
                        let body = v.as_str().map_or_else(|| v.to_string(), String::from);
                        json!({"status": 200, "url": f.url, "headers": {}, "body": body})
                    }),
                    (Want::Fetch(f), None) => match url::parse(&f.url).ok_or("not an address".to_string()).and_then(|u| Ok((e.record.headers(&m, &u, &f.headers)?, u))) {
                        Ok((headers, u)) => {
                            let (places, hear) = (e.record.places(&m), hear.clone());
                            util::thread("ext-fetch", move || {
                                let q = web::Request { method: f.method, headers, body: f.body.unwrap_or_default().into_bytes() };
                                let r = web::ask(u, q, ANSWER, |u| places.iter().any(|p| p.holds(u)));
                                hear(Event::Answer(id, r.map(answered)));
                            });
                            continue;
                        }
                        Err(why) => Err(why),
                    },
                    _ => Ok(Value::Null),
                };
                hear(Event::Answer(id, answer));
            }
            Event::Answer(id, answer) => {
                open -= 1;
                let (ok, value) = answer.map_or_else(|e| (false, e.into()), |v| (true, v));
                if let Some(j) = &jail {
                    j.say(Tell::Answer { id, ok, value }.line());
                }
            }
        }
        heard = Instant::now();
    }
    if let Some(v) = wanted.iter().find(|v| !e.views.contains_key(*v)).filter(|_| r.is_ok()) {
        eprintln!("it has not shown {v}");
    }
    drop(jail);
    std::thread::sleep(Duration::from_millis(150));
    jail::forget(&name);
    for i in &m.islands {
        st.cfg.bar.put(Island::Extension(e.part(&i.id)), Some(Zone::Right));
    }
    st.exts.stands_in = m.replaces.first().and_then(|v| manifest::VIEWS.into_iter().find(|x| x == v)).map(|v| (v, e.name));
    st.exts.all.push(e);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{screen, state, Easel};
    use crate::views;

    const HEAD: &str = "id = \"somebody.thing\"\nname = \"Thing\"\nversion = \"1.0.0\"\napi = 1\nmain = \"main.js\"\n";
    fn ext(rest: &str) -> Ext {
        let m = Manifest::parse(&format!("{HEAD}{rest}")).unwrap();
        let record = Record { on: true, allowed: m.wants.clone(), ..Default::default() };
        Ext::new(m, record, PathBuf::from(r"C:\thing"))
    }
    fn shown(e: &mut Ext, view: &str, root: Value) -> Result<Vec<(Field, String)>, String> {
        let Ok(Said::View { view, tree, rev, after }) = Said::parse(&json!({"say": "view", "view": view, "rev": 7, "root": root}).to_string()) else { panic!() };
        e.show(view, tree, rev, after)
    }
    fn part(id: &str) -> Island {
        Island::Extension(Part::new("somebody.thing", id))
    }
    /// What a click at these places does.
    fn acts(st: &State, w: &What, at: &[(f32, f32)]) -> Vec<Act> {
        let easel = Easel::new();
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let ctx = screen(1080.0);
        let out = easel.draw(st, ctx, views::size(st, &sh, ctx, w), |ui| views::draw(ui, w));
        at.iter().map(|(x, y)| out.spots.iter().rfind(|s| s.r.contains(*x, *y)).map_or(Act::None, |s| s.act.clone())).collect()
    }

    #[test]
    fn it_shows_only_what_it_said_it_would() {
        let mut e = ext("[[island]]\nid = \"a\"\n[[island]]\nid = \"b\"\npanel = false\n[[replace]]\nview = \"home\"\n");
        let text = json!({"type": "text", "text": "x"});
        for (view, fine) in [("island:a", true), ("panel:a", true), ("island:b", true), ("panel:b", false), ("island:c", false), ("view:home", true), ("view:player", false), ("home", false)] {
            assert_eq!(shown(&mut e, view, text.clone()).is_ok(), fine, "{view}");
        }
        // Which windows are open is not to be found out by trying.
        assert!(shown(&mut e, "island:a", json!({"type": "window", "window": 5})).unwrap_err().contains("windows = true"));
    }
    #[test]
    fn what_is_typed_stays_until_the_script_wants_something_else() {
        let mut e = ext("[[island]]\nid = \"a\"\n");
        let field = |text: &str| json!({"type": "column", "children": [{"type": "field", "key": "name", "text": text}]});
        let moved = json!({"type": "column", "children": [{"type": "text", "text": "new"}, {"type": "field", "key": "name", "text": "Ada"}]});
        let fills = |r: Result<Vec<(Field, String)>, String>| r.unwrap().into_iter().map(|d| d.1).collect::<Vec<_>>();
        assert_eq!(fills(shown(&mut e, "panel:a", field("Ada"))), ["Ada"]);
        assert!(fills(shown(&mut e, "panel:a", field("Ada"))).is_empty());
        assert!(fills(shown(&mut e, "panel:a", moved)).is_empty(), "the same one, in another place");
        assert_eq!(fills(shown(&mut e, "panel:a", field(""))), [""]);
    }
    #[test]
    fn a_click_says_what_was_there() {
        let mut e = ext("[[island]]\nid = \"a\"\n");
        shown(&mut e, "island:a", json!({"type": "row", "children": [{"type": "text", "text": "Hello"}]})).unwrap();
        shown(
            &mut e,
            "panel:a",
            json!({"type": "column", "pad": 0, "gap": 0, "children": [{"type": "button", "text": "Go", "click": 3}, {"type": "toggle", "text": "Loud", "on": true, "change": 4}]}),
        )
        .unwrap();
        let mut st = state();
        st.exts.all.push(e);
        let click = |w: What, x, y| acts(&st, &w, &[(x, y)]).remove(0);
        assert!(matches!(click(What::Island(part("a")), 20.0, 20.0), Act::Toggle(What::Widget(i)) if i == part("a")), "without anything else to do it opens its panel");
        let tap = |handler, value| Tap { of: Name::new("somebody.thing"), view: "panel:a".into(), rev: 7, handler, value };
        assert!(matches!(click(What::Widget(part("a")), 100.0, 10.0), Act::Tap(t) if t == tap(3, None)));
        assert!(matches!(click(What::Widget(part("a")), 320.0, 50.0), Act::Tap(t) if t == tap(4, Some(false.into()))), "it is told what was wanted");
    }
    #[test]
    fn an_island_is_there_when_it_has_something_to_show() {
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let mut st = state();
        st.cfg.bar.put(part("a"), Some(Zone::Right));
        let wide = |st: &State| views::ext::island_size(st, &sh, Part::new("somebody.thing", "a")).0;
        assert_eq!(wide(&st), 0.0, "it is not installed");
        let mut e = ext("[[island]]\nid = \"a\"\n");
        st.exts.all.push(ext("[[island]]\nid = \"a\"\n"));
        assert_eq!(wide(&st), 0.0, "it has said nothing yet");
        st.exts.all[0].trouble = Some("broken".into());
        assert!(wide(&st) > 0.0, "what is wrong can be seen");
        shown(&mut e, "island:a", json!({"type": "text", "text": "x".repeat(4000)})).unwrap();
        st.exts.all[0] = e;
        assert!((200.0..500.0).contains(&wide(&st)), "it leaves room for the others");
        st.exts.all[0].record.on = false;
        assert_eq!(wide(&st), 0.0);
        assert!(st.exts.islands().next().is_none());
    }
    #[test]
    fn a_view_in_the_place_of_another() {
        let mut e = ext("[[replace]]\nview = \"switcher\"\n[permissions]\nwindows = true\n");
        let rows = json!({"type": "column", "pad": 0, "gap": 0, "children": [
            {"type": "row", "window": 1, "height": 40, "width": 200}, {"type": "row", "window": 2, "height": 40, "width": 200}, {"type": "row", "window": 99, "height": 40, "width": 200},
        ]});
        shown(&mut e, "view:switcher", rows).unwrap();
        let mut st = state();
        st.wins = [1, 2].map(|hwnd| wins::Win { hwnd, title: String::new(), aumid: String::new(), exe: String::new(), pid: 1, minimized: false, monitor: 0 }).into();
        (st.switch, st.selected) = (vec![1, 2], 1);
        let n = e.name;
        st.exts.all.push(e);
        assert!(st.exts.of(&What::Switcher).is_none(), "only when it was ready as it opened");
        st.exts.stands_in = Some(("switcher", n));
        assert!(st.exts.of(&What::Home).is_none());
        let all = acts(&st, &What::Switcher, &[(50.0, 20.0), (50.0, 60.0), (50.0, 100.0)]);
        assert!(matches!(all[..], [Act::Window(1), Act::Window(2), Act::None]), "a window that is gone is no way to anywhere");
        st.exts.all[0].record.on = false;
        assert!(st.exts.of(&What::Switcher).is_none());
    }
    #[test]
    fn what_it_found_stands_among_the_results() {
        let mut st = state();
        let mut e = ext("[search]\nprefix = \":\"\n");
        let Ok(Said::Hits { hits, .. }) = Said::parse(
            r#"{"say":"hits","query":4,"hits":[{"title":"Rocket","mark":"🚀","action":"Copy","click":0},{"title":"Page","open":"javascript:alert(1)"},{"title":"Site","open":"https://example.com/"}]}"#,
        ) else {
            panic!()
        };
        (e.hits, e.query) = (hits, 4);
        st.exts.all.push(e);
        let all = crate::search::results(&st, ":rocket");
        assert!(matches!(&all[0], Hit { act: Act::Tap(Tap { rev: 4, handler: 0, .. }), .. }) && all[0].verb() == "Copy");
        assert!(matches!(all[1].act, Act::None), "only addresses of the web");
        assert!(matches!(&all[2].act, Act::Url(u) if u == "https://example.com/"));
        st.exts.all[0].record.on = false;
        assert!(crate::search::results(&st, ":rocket").iter().all(|h| h.title != "Rocket"));
    }
    #[test]
    fn what_it_may_is_said_with_the_worst_first() {
        let says = |rest: &str| rights(&Manifest::parse(&format!("{HEAD}{rest}")).unwrap()).into_iter().map(|r| (r.1, r.2)).collect::<Vec<_>>();
        let all = says("[[replace]]\nview = \"switcher\"\n[permissions]\nwindows = true\nnetwork = [\"example.com\"]\nregistry = ['Software\\Thing']\n");
        assert!(all[0].0.contains("windows") && all.iter().any(|a| a.0.contains(r"Software\Thing")));
        assert!(all.contains(&("Exchange data with example.com".into(), true)), "together with what it sees that is one to think about");
        assert_eq!(says("[[island]]\nid = \"a\"\n[permissions]\nnetwork = [\"example.com\"]\n"), [("Exchange data with example.com".into(), false)]);
        assert!(says("[search]\n")[0].1, "without a sign of its own it reads everything that is typed");
        assert!(says("[[island]]\nid = \"a\"\n").is_empty());
    }
    #[test]
    fn those_that_come_with_it_can_be_read() {
        let all = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extensions");
        let mut n = 0;
        for d in std::fs::read_dir(all).unwrap().flatten().filter(|d| d.path().is_dir()) {
            let m = read(&d.path()).unwrap();
            let files = scripts(&d.path()).unwrap();
            assert!(m.main.is_none_or(|m| files.contains_key(&m)) && !m.description.is_empty() && !m.licence.is_empty(), "{}", m.id);
            n += 1;
        }
        assert!(n >= 6);
    }
    #[test]
    fn a_mistake_says_where_it_is() {
        assert_eq!(brief("TypeError: not a function\n    at draw (main.js:3:5)\n    at show (main.js:9:1)"), "TypeError: not a function (main.js:3:5)");
        assert_eq!(brief("it does not listen"), "it does not listen");
    }
    #[test]
    fn its_scripts_are_found_by_their_names() {
        let dir = std::env::temp_dir().join(format!("smooth-scripts-{}", std::process::id()));
        for f in ["main.js", "lib/a.js", "node_modules/b.js", ".git/c.js", "picture.png"] {
            std::fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
            std::fs::write(dir.join(f), "x").unwrap();
        }
        let found = scripts(&dir).unwrap().into_keys().collect::<Vec<_>>();
        std::fs::write(dir.join("large.js"), "x".repeat(SCRIPTS)).unwrap();
        let large = scripts(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found, ["lib/a.js", "main.js"]);
        assert!(large.is_err());
    }
}
