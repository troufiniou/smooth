//! Extensions: what one may say about itself, ask for and show. An extension describes, and Smooth draws. Its code runs in a
//! process of its own (`crates/host`) and only ever sends lines of JSON, which are read and bounded here.
pub mod index;
pub mod manifest;
pub mod node;
pub mod page;
pub mod record;
pub mod said;
pub mod url;

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

pub use manifest::{Manifest, Wants};
pub use node::{Kind, Node, Tree};
pub use record::Record;
pub use said::Said;

/// The version of the format. Within one number things are only ever added.
pub const API: u32 = 1;

/// A name that is kept for good, so that it can be passed around like a number: there are only as many as somebody has
/// installed, and `Island` is copied everywhere.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Name(&'static str);
impl Name {
    /// The longest one there can be.
    const LONGEST: usize = 140;
    pub fn new(s: &str) -> Name {
        static ALL: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
        let mut all = ALL.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        match all.get(s) {
            Some(known) => Name(known),
            None => {
                let kept: &'static str = Box::leak(s.to_string().into_boxed_str());
                all.insert(kept);
                Name(kept)
            }
        }
    }
    pub fn as_str(self) -> &'static str {
        self.0
    }
}
impl std::fmt::Debug for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

/// An island of an extension, written `ext:publisher.name/island` in the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Part {
    pub of: Name,
    pub id: Name,
}
impl Part {
    pub fn new(of: &str, id: &str) -> Part {
        Part { of: Name::new(of), id: Name::new(id) }
    }
}
impl std::fmt::Display for Part {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "ext:{}/{}", self.of.0, self.id.0)
    }
}
impl std::str::FromStr for Part {
    type Err = ();
    fn from_str(s: &str) -> Result<Part, ()> {
        let (of, id) = s.strip_prefix("ext:").filter(|s| s.len() <= Name::LONGEST).and_then(|s| s.split_once('/')).ok_or(())?;
        (manifest::is_id(of) && manifest::is_word(id)).then(|| Part::new(of, id)).ok_or(())
    }
}
impl Serialize for Part {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}
impl<'de> Deserialize<'de> for Part {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Part, D::Error> {
        String::deserialize(d)?.parse().map_err(|()| serde::de::Error::custom("not an island"))
    }
}

/// A text of somebody else, cut to what can be shown, and without what would break a line or turn it around.
pub fn tame(s: &str, most: usize) -> String {
    let odd = |c: char| c.is_control() && c != '\n' || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let mut out: String = s.chars().filter(|c| !odd(*c)).take(most + 1).collect();
    if out.chars().count() > most {
        out.pop();
        out.pop();
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_island_has_a_name_that_can_be_written_down() {
        let p: Part = "ext:somebody.builds/main".parse().unwrap();
        assert_eq!(p, Part::new("somebody.builds", "main"));
        assert_eq!(p.to_string(), "ext:somebody.builds/main");
        for bad in ["somebody.builds/main", "ext:builds/main", "ext:somebody.builds", "ext:somebody.builds/../x", "ext:Somebody.builds/main", "ext:a.b/"] {
            assert!(bad.parse::<Part>().is_err(), "{bad}");
        }
        assert!(format!("ext:a.b/{}", "x".repeat(200)).parse::<Part>().is_err());
    }
    #[test]
    fn texts_of_others_are_tame() {
        assert_eq!(tame("a\tb\u{202e}c\nd", 10), "abc\nd");
        assert_eq!(tame("abcdef", 4), "abc…");
        assert_eq!(tame("abcd", 4), "abcd");
        assert_eq!(tame("żółwżółw", 5), "żółw…");
    }
}
