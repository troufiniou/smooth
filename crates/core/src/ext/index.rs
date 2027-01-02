//! The list of extensions: which ones there are, which version of each, and which were switched off for everybody. It comes from
//! `smooth-extensions` and is signed there, so it does not matter who it was passed on by.
use super::manifest::{is_file, is_id};
use super::tame;
use crate::release::Version;
use serde::Deserialize;
use std::collections::HashSet;

/// Where the list is, and where the files of each extension are.
pub const LIST: &str = "https://raw.githubusercontent.com/fursonek/smooth-extensions/main/index";
const FILES: &str = "https://github.com/fursonek/smooth-extensions/releases/download";
/// What people look at, one page for each.
pub const SITE: &str = "https://smoothapp.dev/extensions";
pub const LONGEST: usize = 16 << 20;
/// What a package can hold, also once it was taken apart.
pub const PACKAGE: u64 = 6 << 20;
const MANY: usize = 200;

/// The keys it can be signed with: the one in use, and one that is kept away for the day the first has to go.
pub const KEYS: [&str; 2] =
    ["qZslo3FmaNmRM+GYsNH45CfxccCExd30T6De7j9FbGB2wF+Kly/it+0Ie6jULIHe+lehqi80oOsrErEHh6+v6Q==", "Ogv87dyWyR91+c7Db41IuZdmZG9/pZaaOn/AcEFMv990QlwZUoEads9VTXw6OiBh002TBlnPdVVgq3Y5trk2aQ=="];

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Picture {
    pub file: String,
    pub sha256: String,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Pictures {
    pub icon: Picture,
    pub banner: Picture,
}

/// One that can be added, in the version that is given out.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Listed {
    pub id: String,
    pub name: String,
    pub description: String,
    pub author: String,
    pub version: String,
    /// Somebody has read the code of this version.
    pub verified: bool,
    pub sha256: String,
    pub size: u64,
    pub pictures: Pictures,
}
impl Listed {
    fn sound(&self) -> bool {
        let sum = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        let picture = |p: &Picture| is_file(&p.file) && !p.file.contains('/') && sum(&p.sha256);
        is_id(&self.id) && self.version().is_some() && sum(&self.sha256) && (1..=PACKAGE).contains(&self.size) && picture(&self.pictures.icon) && picture(&self.pictures.banner)
    }
    pub fn version(&self) -> Option<Version> {
        Version::parse(&self.version)
    }
    pub fn package(&self) -> String {
        format!("{}-{}.zip", self.id, self.version)
    }
    /// Whether it should take the place of this version, which the user has. A mark is not given up for something newer.
    pub fn updates(&self, have: &str, verified: bool) -> bool {
        self.version() > Version::parse(have) && (self.verified || !verified)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Blocked {
    pub id: String,
    #[serde(default)]
    pub why: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Index {
    /// Goes up with every change, so that nobody can be shown an old one.
    pub number: u64,
    pub extensions: Vec<Listed>,
    pub blocked: Vec<Blocked>,
}
impl Index {
    /// The first line is the signature of all that follows. `signed` gets the key, the signature and what was signed.
    pub fn open(bytes: &[u8], signed: impl Fn(&[u8; 64], &[u8; 64], &[u8]) -> bool) -> Option<Index> {
        let end = bytes.iter().position(|b| *b == b'\n')?;
        let (line, data) = (std::str::from_utf8(&bytes[..end]).ok()?, &bytes[end + 1..]);
        let signature = base64(line)?;
        if !KEYS.iter().filter_map(|k| base64(k)).any(|k| signed(&k, &signature, data)) {
            return None;
        }
        Index::read(data)
    }
    fn read(data: &[u8]) -> Option<Index> {
        let mut i: Index = serde_json::from_slice(data).ok()?;
        let mut seen = HashSet::new();
        // One that this version cannot make sense of must not take the others with it.
        i.extensions.retain(|e| e.sound() && seen.insert(e.id.clone()));
        for e in &mut i.extensions {
            for (text, most) in [(&mut e.name, 60), (&mut e.description, 300), (&mut e.author, 80)] {
                *text = tame(&text.replace('\n', " "), most);
            }
        }
        i.blocked.iter_mut().for_each(|b| b.why = tame(&b.why.replace('\n', " "), 300));
        Some(i)
    }
    pub fn get(&self, id: &str) -> Option<&Listed> {
        self.extensions.iter().find(|e| e.id == id)
    }
    /// Why nobody should have this one.
    pub fn blocked(&self, id: &str) -> Option<&str> {
        self.blocked.iter().find(|b| b.id == id).map(|b| b.why.as_str())
    }
}

pub fn address(id: &str, file: &str) -> String {
    format!("{FILES}/{id}/{file}")
}
/// `smooth://install/publisher.name`, as the website links it. It can only name something from the list.
pub fn link(s: &str) -> Option<&str> {
    let id = s.trim().strip_prefix("smooth://install/")?;
    Some(id.strip_suffix('/').unwrap_or(id)).filter(|id| is_id(id))
}

/// 64 bytes, which is what keys and signatures have.
fn base64(s: &str) -> Option<[u8; 64]> {
    let s = s.trim_end().strip_suffix("==").filter(|s| s.len() == 86)?;
    let (mut out, mut n, mut bits, mut held) = ([0; 64], 0, 0u32, 0);
    for b in s.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        (bits, held) = (bits << 6 | v as u32, held + 6);
        if held >= 8 {
            held -= 8;
            *out.get_mut(n)? = (bits >> held) as u8;
            n += 1;
        }
    }
    (n == 64).then_some(out)
}

/// Take a package apart: a zip file without compression, whose sum was compared already. `None` if it is anything else.
pub fn unpack(b: &[u8]) -> Option<Vec<(String, &[u8])>> {
    let u16 = |at: usize| Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize);
    let u32 = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize);
    // The end says where the list of the files is. There is no remark after it.
    let end = b.len().checked_sub(22).filter(|e| u32(*e) == Some(0x0605_4b50))?;
    let (many, mut at) = (u16(end + 10)?, u32(end + 16)?);
    let (mut out, mut seen, mut room) = (vec![], HashSet::new(), PACKAGE as usize);
    if many > MANY {
        return None;
    }
    for _ in 0..many {
        if u32(at)? != 0x0201_4b50 || u16(at + 10)? != 0 {
            return None;
        }
        let (size, long, more, from) = (u32(at + 24)?, u16(at + 28)?, u16(at + 30)? + u16(at + 32)?, u32(at + 42)?);
        let name = std::str::from_utf8(b.get(at + 46..at + 46 + long)?).ok()?;
        if !is_file(name) || device(name) || !seen.insert(name.to_ascii_lowercase()) || u32(from)? != 0x0403_4b50 || u32(at + 20)? != size {
            return None;
        }
        room = room.checked_sub(size)?;
        let start = from + 30 + u16(from + 26)? + u16(from + 28)?;
        out.push((name.to_string(), b.get(start..start.checked_add(size)?)?));
        at += 46 + long + more;
    }
    Some(out)
}
/// Names that Windows has kept for itself since the days of DOS.
fn device(name: &str) -> bool {
    name.split('/').any(|p| {
        let p = p.split('.').next().unwrap_or_default().trim_end().to_ascii_lowercase();
        matches!(p.as_str(), "con" | "prn" | "aux" | "nul") || p.len() == 4 && (p.starts_with("com") || p.starts_with("lpt")) && p.ends_with(|c: char| c.is_ascii_digit())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn listed(more: &str) -> String {
        let sum = "0".repeat(64);
        format!(
            r#"{{"number":3,"extensions":[{{"id":"ada.tea","name":"Tea\nx","version":"1.2.0","sha256":"{sum}","size":10,"pictures":{{"icon":{{"file":"i.png","sha256":"{sum}"}},"banner":{{"file":"b.png","sha256":"{sum}"}}}},"new":1}}{more}],"blocked":[{{"id":"eve.bad","why":"It lies."}}]}}"#
        )
    }
    fn signed(data: &str) -> Vec<u8> {
        format!("{}\n{data}", KEYS[0]).into_bytes()
    }
    #[test]
    fn only_a_signed_list_counts() {
        let b = signed(&listed(""));
        assert!(Index::open(&b, |_, _, _| false).is_none());
        // The signature in here is the first key itself, so that this stands for one that fits.
        let i = Index::open(&b, |k, s, data| k == s && data.starts_with(b"{")).unwrap();
        assert_eq!((i.number, i.extensions[0].name.as_str(), i.blocked("eve.bad"), i.blocked("ada.tea")), (3, "Tea x", Some("It lies."), None));
        for bad in [&b""[..], b"\n{}", b"x\n{}"] {
            assert!(Index::open(bad, |_, _, _| true).is_none());
        }
    }
    #[test]
    fn what_makes_no_sense_is_left_out() {
        let good = listed("");
        let other = good.split_once('[').unwrap().1.split_once("],\"blocked").unwrap().0;
        for bad in [other.replace("ada.tea", "../x"), other.replace("1.2.0", "1"), other.replace("i.png", "a/../i.png"), other.replace("\"size\":10", "\"size\":99999999"), other.into()] {
            assert_eq!(Index::read(listed(&format!(",{bad}")).as_bytes()).unwrap().extensions.len(), 1, "{bad}");
        }
        assert_eq!(Index::read(listed(&format!(",{}", other.replace("ada.tea", "ada.milk"))).as_bytes()).unwrap().extensions.len(), 2);
    }
    #[test]
    fn a_mark_is_not_given_up() {
        let e = |verified| Listed { version: "1.2.0".into(), verified, ..Default::default() };
        assert!(e(true).updates("1.1.9", true) && e(true).updates("1.1.9", false) && e(false).updates("1.1.9", false));
        assert!(!e(false).updates("1.1.9", true) && !e(true).updates("1.2.0", false) && !e(true).updates("1.10.0", false));
    }
    #[test]
    fn links_name_only_what_is_in_the_list() {
        assert_eq!(link("smooth://install/ada.tea"), Some("ada.tea"));
        assert_eq!(link("smooth://install/ada.tea/"), Some("ada.tea"));
        for bad in [
            "smooth://install/",
            "smooth://install/ada",
            "smooth://install/ada.tea/x",
            "smooth://install/../ada.tea",
            "smooth://remove/ada.tea",
            "https://install/ada.tea",
            "smooth://install/ada.tea?x=\"",
            "--quit",
        ] {
            assert_eq!(link(bad), None, "{bad}");
        }
    }

    fn zip(files: &[(&str, &[u8])], method: u8) -> Vec<u8> {
        let (mut b, mut list) = (vec![], vec![]);
        for (name, data) in files {
            let from = b.len() as u32;
            let (n, s) = ((name.len() as u16).to_le_bytes(), (data.len() as u32).to_le_bytes());
            b.extend([&[0x50, 0x4b, 3, 4, 20, 0, 0, 0, method, 0][..], &[0; 8], &s, &s, &n, &[0, 0], name.as_bytes(), data].concat());
            list.extend([&[0x50, 0x4b, 1, 2, 20, 0, 20, 0, 0, 0, method, 0][..], &[0; 8], &s, &s, &n, &[0; 12], &from.to_le_bytes(), name.as_bytes()].concat());
        }
        let (at, many) = (b.len() as u32, (files.len() as u16).to_le_bytes());
        let long = list.len() as u32;
        b.extend(list);
        b.extend([&[0x50, 0x4b, 5, 6, 0, 0, 0, 0][..], &many, &many, &long.to_le_bytes(), &at.to_le_bytes(), &[0, 0]].concat());
        b
    }
    #[test]
    fn a_package_is_taken_apart() {
        let b = zip(&[("extension.toml", b"id"), ("lib/a.js", b"")], 0);
        assert_eq!(unpack(&b).unwrap(), [("extension.toml".to_string(), &b"id"[..]), ("lib/a.js".to_string(), &b""[..])]);
        assert!(unpack(&zip(&[("a", b"id")], 8)).is_none(), "nothing in here unpacks that");
        for bad in ["../a", "/a", "a\\b", "C:a", "nul", "con.js", "lib/COM1.txt", ".a", "a/"] {
            assert!(unpack(&zip(&[(bad, b"")], 0)).is_none(), "{bad}");
        }
        assert!(unpack(&zip(&[("a.js", b""), ("A.js", b"")], 0)).is_none());
        for n in 0..b.len() {
            assert!(unpack(&b[..n]).is_none());
        }
        // Whatever a byte is changed to, it neither panics nor reaches outside.
        for n in 0..b.len() {
            let mut c = b.clone();
            c[n] = 0xff;
            let _ = unpack(&c);
        }
    }
}
