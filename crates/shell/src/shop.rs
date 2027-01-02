//! Extensions from the list: looking what there is, fetching one, and keeping those that are there up to date. What is not signed, or
//! not exactly what was listed, goes nowhere.
use crate::app::{file, App, Tick};
use crate::ext::{installed, read, Offer};
use crate::jobs::Msg;
use crate::state::*;
use crate::views::topic;
use smooth_core::ext::index::{self, Index, Listed, LIST, LONGEST, PACKAGE};
use smooth_core::ext::{Manifest, Name};
use smooth_core::i18n::{pair, tr};
use smooth_core::release::{Version, REPO};
use smooth_core::store;
use smooth_platform::util::{self, sha256, thread};
use smooth_platform::web;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How often the list is asked for while there is an extension from it, in milliseconds.
const AGAIN: u64 = 6 * 60 * 60_000;
/// A list that was just here need not be asked for again when somebody looks at the page, or follows a link.
const FRESH: Duration = Duration::from_secs(600);
const JUST_NOW: Duration = Duration::from_secs(60);
const FACE: usize = 1 << 20;
const FACES: usize = 300;
/// The process an extension runs in, as it lies beside the program or in the release of this version.
pub const HOST: &str = "smooth-host.exe";
const HOST_FILE: &str = if cfg!(target_arch = "aarch64") { "smooth-host-arm64.exe" } else { HOST };
/// The sum of the one that belongs to this program. The release puts it in.
const HOST_SUM: Option<&str> = option_env!("SMOOTH_HOST_SUM");

/// What is known about the list.
#[derive(Default)]
pub struct Shop {
    pub list: Index,
    pub looking: bool,
    pub trouble: Option<String>,
    looked: Option<Instant>,
    /// The one that is being fetched.
    pub fetching: Option<Name>,
    /// Somebody has followed a link to it, and the list is on its way.
    wanted: Option<String>,
    /// The icons that are there, by their sums.
    faces: HashSet<String>,
    /// Updates that did not work. They are left alone until the next start, or a click.
    failed: HashSet<(Name, String)>,
}
impl Shop {
    /// The picture of one that is not installed.
    pub fn face(&self, e: &Listed) -> Option<PathBuf> {
        let sum = &e.pictures.icon.sha256;
        self.faces.contains(sum).then(|| faces().join(sum))
    }
}

/// Why a package is fetched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum For {
    /// Somebody wants to have it, and is asked about it first.
    Adding,
    /// Somebody wants the newer version.
    Update,
    /// Nobody waits for it, so nothing is said about it either.
    Itself,
}

/// What came of something that had to be fetched.
pub enum Got {
    List(Result<(Index, Vec<u8>), String>),
    Faces(HashSet<String>),
    Package(Box<Listed>, For, Result<(Box<Manifest>, PathBuf), String>),
}

fn kept() -> PathBuf {
    file("catalogue").join("index")
}
fn faces() -> PathBuf {
    file("catalogue").join("icons")
}
/// Where something is until somebody has agreed to it.
fn waiting() -> PathBuf {
    file("extensions").join(".new")
}

/// From the internet, or from a folder that stands for it when something is tried out. That has to be signed just the same.
fn bring(at: Option<(&str, &str)>, limit: usize) -> Result<Vec<u8>, String> {
    if let Some(dir) = std::env::var_os("SMOOTH_CATALOGUE").map(PathBuf::from) {
        let f = at.map_or_else(|| dir.join("index"), |(id, f)| dir.join(id).join(f));
        return std::fs::read(&f).map_err(|e| format!("{}: {e}", f.display()));
    }
    web::fetch(&at.map_or_else(|| LIST.into(), |(id, f)| index::address(id, f)), limit, |_| {}).map_err(|e| e.message())
}
fn exactly(at: (&str, &str), sum: &str, limit: usize) -> Result<Vec<u8>, String> {
    let b = bring(Some(at), limit)?;
    if sha256(&b) == sum {
        Ok(b)
    } else {
        Err(tr("What arrived is not what was published").into())
    }
}
/// Fetch a package and put it where it waits.
fn package(e: &Listed) -> Result<(Box<Manifest>, PathBuf), String> {
    let b = exactly((&e.id, &e.package()), &e.sha256, PACKAGE as usize)?;
    let dir = waiting().join(format!("{}-{}", e.id, e.version));
    unpack(&b, &dir)?;
    let m = read(&dir)?;
    if m.id != e.id || m.version != e.version {
        return Err(tr("What arrived is not what was published").into());
    }
    Ok((m.into(), dir))
}
fn unpack(b: &[u8], dir: &Path) -> Result<(), String> {
    let files = index::unpack(b).ok_or(tr("What arrived is not what was published"))?;
    let _ = std::fs::remove_dir_all(dir);
    for (name, data) in files {
        let to = dir.join(name.replace('/', "\\"));
        to.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&to, data)).map_err(|e| e.to_string())?;
    }
    Ok(())
}
/// Put it in the place of the one before. If that does not work, everything stays as it was.
fn move_in(from: &Path, to: &Path) -> std::io::Result<()> {
    // No id begins with a dot.
    let before = to.with_file_name(format!(".{}.old", to.file_name().unwrap_or_default().display()));
    let _ = std::fs::remove_dir_all(&before);
    let was = to.exists();
    if was {
        std::fs::rename(to, &before)?;
    }
    std::fs::rename(from, to).inspect_err(|_| {
        if was {
            let _ = std::fs::rename(&before, to);
        }
    })?;
    let _ = std::fs::remove_dir_all(before);
    Ok(())
}

/// The program that extensions run in. Most people have none, so it is only fetched for the first one.
pub fn host() -> Result<PathBuf, String> {
    let beside = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name(HOST);
    if beside.is_file() {
        return Ok(beside);
    }
    let sum = HOST_SUM.ok_or(format!("{HOST} is not beside the program"))?;
    // All extensions start at the same time, and one of them fetches it for the others.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let to = fetched_host(sum);
    if std::fs::read(&to).is_ok_and(|b| sha256(&b) == sum) {
        return Ok(to);
    }
    let b = match std::env::var_os("SMOOTH_CATALOGUE") {
        Some(dir) => std::fs::read(Path::new(&dir).join(HOST_FILE)).map_err(|e| format!("{HOST_FILE}: {e}"))?,
        None => web::fetch(&format!("https://github.com/{REPO}/releases/download/v{}/{HOST_FILE}", Version::own()), 16 << 20, |_| {}).map_err(|e| e.message())?,
    };
    if sha256(&b) != sum {
        return Err(tr("What arrived is not what was published").into());
    }
    // Those of earlier versions.
    let _ = std::fs::remove_dir_all(file("host"));
    store::write_atomic(&to, &b).map_err(|e| e.to_string())?;
    Ok(to)
}

fn fetched_host(sum: &str) -> PathBuf {
    file("host").join(&sum[..16]).join(HOST)
}
/// It has to be fetched first, and that did not work so far.
pub fn no_host() -> bool {
    HOST_SUM.is_some_and(|sum| !fetched_host(sum).is_file()) && !std::env::current_exe().is_ok_and(|e| e.with_file_name(HOST).is_file())
}

impl App {
    /// What was known when the program ended. So whatever was switched off for everybody stays off without a network.
    pub fn open_shop(&mut self) {
        let _ = std::fs::remove_dir_all(waiting());
        if let Some(i) = std::fs::read(kept()).ok().and_then(|b| Index::open(&b, util::signed)) {
            self.st.exts.shop.list = i;
            self.shut_out();
        }
        self.after(Tick::Catalogue, 90_000);
        self.linked();
    }
    /// Somebody has clicked on the website. Another process has written down where.
    pub fn linked(&mut self) {
        let f = file("link.txt");
        let Ok(text) = std::fs::read_to_string(&f) else { return };
        let fresh = f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < Duration::from_secs(120)));
        let _ = std::fs::remove_file(&f);
        let Some(id) = index::link(&text).filter(|_| fresh) else { return };
        self.st.exts.shop.wanted = Some(id.into());
        if self.st.exts.shop.looked.is_some_and(|t| t.elapsed() < JUST_NOW) {
            return self.follow();
        }
        self.say(tr("Looking for extensions…"), id);
        self.look_at_list();
    }
    /// The list is here, so whoever has followed a link can get what they wanted.
    fn follow(&mut self) {
        let shop = &mut self.st.exts.shop;
        // One after the other.
        if shop.fetching.is_some() {
            return;
        }
        let Some(id) = shop.wanted.take() else { return };
        if let Some(why) = shop.list.blocked(&id) {
            let why = why.to_string();
            return self.say(tr("This extension was switched off for everybody"), &why);
        }
        let Some(e) = shop.list.get(&id) else { return self.say(tr("There is no such extension"), &id) };
        let same = self.st.exts.all.iter().any(|x| x.manifest.id == id && x.record.folder.is_none() && !e.updates(&x.manifest.version, x.record.verified));
        if same {
            // Nothing to do but to show it.
            self.st.exts.unfolded = Some(Name::new(&id));
            return self.open(What::Settings(Page::Extensions), None, None);
        }
        self.add_listed(&id);
    }

    /// Somebody looks at the page of the extensions.
    pub fn look_into_shop(&mut self) {
        if self.st.exts.shop.looked.is_none_or(|t| t.elapsed() > FRESH) {
            self.look_at_list();
        } else {
            self.look_for_faces();
        }
    }
    pub fn look_at_list(&mut self) {
        let shop = &mut self.st.exts.shop;
        if std::mem::replace(&mut shop.looking, true) {
            return;
        }
        shop.trouble = None;
        self.dirty |= topic::VIEW;
        let link = self.link.clone();
        thread("catalogue", move || {
            let open = |b: Vec<u8>| Index::open(&b, util::signed).map(|i| (i, b)).ok_or(tr("What arrived is not what was published").to_string());
            link.send(Msg::Shop(Got::List(bring(None, LONGEST).and_then(open))));
        });
    }
    /// From time to time, for those who have something from there.
    pub fn due_list(&mut self) {
        if self.st.exts.all.iter().any(|e| e.record.folder.is_none()) || self.st.exts.broken.values().any(|b| b.0.folder.is_none()) {
            self.look_at_list();
        }
        self.after(Tick::Catalogue, AGAIN);
    }

    pub fn got(&mut self, g: Got) {
        self.dirty |= topic::VIEW;
        match g {
            Got::List(Err(why)) => {
                self.st.exts.shop.looking = false;
                self.st.exts.shop.trouble = Some(why.clone());
                if self.st.exts.shop.wanted.take().is_some() {
                    self.say(tr("The list of extensions could not be fetched"), &why);
                }
            }
            Got::List(Ok((i, bytes))) => {
                let shop = &mut self.st.exts.shop;
                (shop.looking, shop.looked) = (false, Some(Instant::now()));
                // An older one than that which is known is a mistake on the way, or somebody who wants to hide a warning.
                if i.number > shop.list.number {
                    shop.list = i;
                    let _ = self.writer.write(kept(), bytes, |b| b);
                    self.shut_out();
                }
                if matches!(self.open_view(), Some(What::Settings(Page::Extensions))) {
                    self.look_for_faces();
                }
                self.follow();
                self.keep_up();
            }
            Got::Faces(f) => self.st.exts.shop.faces.extend(f),
            Got::Package(e, why, r) => {
                let shop = &mut self.st.exts.shop;
                shop.fetching = None;
                if why == For::Adding {
                    shop.wanted.take_if(|w| *w == e.id);
                }
                match r {
                    Ok((m, dir)) => self.arrived_package(*e, m, dir, why),
                    Err(wrong) => self.package_failed(&e, why, &wrong),
                }
                self.follow();
                self.keep_up();
            }
        }
    }
    fn open_view(&self) -> Option<&What> {
        self.shown.panel.as_ref().map(|p| &p.what)
    }
    /// Fetch the icons of what is not installed, one after the other, and forget those of what is gone.
    fn look_for_faces(&mut self) {
        let shop = &self.st.exts.shop;
        let all: Vec<(String, String, String)> = shop.list.extensions.iter().take(FACES).map(|e| (e.id.clone(), e.pictures.icon.file.clone(), e.pictures.icon.sha256.clone())).collect();
        if all.iter().all(|a| shop.faces.contains(&a.2)) {
            return;
        }
        let (link, known) = (self.link.clone(), shop.faces.clone());
        thread("faces", move || {
            let dir = faces();
            for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                if !all.iter().any(|a| f.file_name().to_str() == Some(&a.2)) {
                    let _ = std::fs::remove_file(f.path());
                }
            }
            let mut failed = 0;
            for (id, name, sum) in all.iter().filter(|a| !known.contains(&a.2)) {
                let to = dir.join(sum);
                let there = std::fs::read(&to).is_ok_and(|b| sha256(&b) == *sum) || exactly((id, name), sum, FACE).is_ok_and(|b| store::write_atomic(&to, &b).is_ok());
                if there {
                    link.send(Msg::Shop(Got::Faces([sum.clone()].into())));
                } else {
                    failed += 1;
                    // There is no network, most likely.
                    if failed > 3 {
                        return;
                    }
                }
            }
        });
    }

    /// Fetch one and ask whether it may come in.
    pub fn add_listed(&mut self, id: &str) {
        self.fetch_listed(id, For::Adding);
    }
    pub fn fetch_listed(&mut self, id: &str, why: For) {
        let shop = &mut self.st.exts.shop;
        let Some(e) = shop.list.get(id).cloned().filter(|_| shop.fetching.is_none()) else { return };
        shop.fetching = Some(Name::new(id));
        self.dirty |= topic::VIEW;
        let link = self.link.clone();
        thread("package", move || {
            let r = package(&e);
            link.send(Msg::Shop(Got::Package(e.into(), why, r)));
        });
    }
    fn package_failed(&mut self, e: &Listed, why: For, wrong: &str) {
        self.st.exts.shop.failed.insert((Name::new(&e.id), e.version.clone()));
        if why != For::Itself {
            self.say(&pair(tr("That did not work"), &e.name), wrong);
        }
    }
    fn arrived_package(&mut self, e: Listed, m: Box<Manifest>, dir: PathBuf, why: For) {
        let have = self.st.exts.all.iter().find(|x| x.manifest.id == e.id);
        let may = have.is_some_and(|x| m.wants.within(&x.record.allowed));
        if why != For::Adding && may {
            match self.move_in(&m, &dir, e.verified) {
                Ok(()) => self.reload(Name::new(&e.id)),
                Err(wrong) => self.package_failed(&e, why, &wrong),
            }
            return;
        }
        if why == For::Itself {
            // It wants more than before. That is for the user to decide, who sees on the page that it is there.
            let _ = std::fs::remove_dir_all(dir);
            return self.package_failed(&e, why, "");
        }
        let more = have.is_some();
        self.st.exts.offer = Some(Offer { manifest: (*m).into(), dir, sure: false, more, verified: Some(e.verified) });
        self.open(What::Consent, None, None);
    }
    /// Its files go to where the installed ones are, in the place of those before.
    pub fn move_in(&mut self, m: &Manifest, dir: &Path, verified: bool) -> Result<(), String> {
        let n = Name::new(&m.id);
        self.end(n);
        move_in(dir, &installed(&m.id)).map_err(|e| e.to_string())?;
        if let Some(e) = self.st.exts.all.iter_mut().find(|e| e.name == n) {
            (e.record.verified, e.record.folder, e.dir) = (verified, None, installed(&m.id));
            self.keep_records();
        }
        Ok(())
    }

    /// Nobody has agreed to it, so what was fetched for it goes as well.
    pub fn drop_offer(&mut self) {
        if let Some(o) = self.st.exts.offer.take().filter(|o| o.verified.is_some()) {
            thread("forget", move || drop(std::fs::remove_dir_all(o.dir)));
        }
    }
    /// Those that were verified and want nothing new get their updates by themselves, one after the other.
    fn keep_up(&mut self) {
        let x = &self.st.exts;
        if !self.st.cfg.general.extension_updates || x.shop.fetching.is_some() {
            return;
        }
        let due = x.all.iter().filter(|e| e.record.on).find_map(|e| {
            let to = x.update_of(e.name).filter(|u| u.verified && !x.shop.failed.contains(&(e.name, u.version.clone())))?;
            Some(to.id.clone())
        });
        if let Some(id) = due {
            self.fetch_listed(&id, For::Itself);
        }
    }
    /// Switch off what nobody should have any more.
    fn shut_out(&mut self) {
        let x = &self.st.exts;
        let out: Vec<(Name, String)> = x.all.iter().filter(|e| e.record.on).filter_map(|e| Some((e.name, x.blocked(e)?.to_string()))).collect();
        for (n, why) in out {
            let name = self.st.exts.all.iter().find(|e| e.name == n).map_or(String::new(), |e| e.manifest.name.clone());
            self.with_extension(n, crate::ext::Do::Switch);
            self.say(tr("This extension was switched off for everybody"), &format!("{name}: {why}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_moves_in_where_another_was() {
        let dir = std::env::temp_dir().join(format!("smooth-shop-{}", std::process::id()));
        let (new, to) = (dir.join("new"), dir.join("ada.tea"));
        let write = |d: &Path, t: &str| std::fs::create_dir_all(d).and_then(|_| std::fs::write(d.join("a"), t)).unwrap();
        let there = || std::fs::read_to_string(to.join("a")).unwrap();
        write(&new, "1");
        move_in(&new, &to).unwrap();
        write(&new, "2");
        move_in(&new, &to).unwrap();
        assert_eq!(there(), "2");
        assert!(move_in(&new, &to).is_err(), "there is none to move");
        assert_eq!((there().as_str(), std::fs::read_dir(&dir).unwrap().count()), ("2", 1));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
