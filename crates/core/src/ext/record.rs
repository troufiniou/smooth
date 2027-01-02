//! What Smooth keeps about an extension that is installed: what it was allowed, what the user has chosen for it, and the
//! little it wants to remember. All of it goes into one encrypted file.
use super::manifest::{Manifest, Setting, SettingKind, Wants};
use super::url::{Place, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// The most an extension can remember, as it is written down.
pub const STORAGE: usize = 64 << 10;
/// How long something typed into its settings can be.
const TYPED: usize = 2000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub on: bool,
    /// The folder of its author, who is working on it. Otherwise it is among the installed ones.
    pub folder: Option<String>,
    /// Somebody had read the code of this version when it came in.
    pub verified: bool,
    /// What the user has agreed to. A later version that wants more has to ask again.
    pub allowed: Wants,
    /// Only what differs from what its author suggests.
    pub settings: BTreeMap<String, String>,
    pub secrets: BTreeMap<String, String>,
    pub storage: BTreeMap<String, Value>,
}

/// A header with its name, what is in it, and whether that is a secret.
pub type Header = (String, String, bool);

impl Record {
    /// What is set now.
    pub fn value<'a>(&'a self, s: &'a Setting) -> &'a str {
        let fits = |v: &&String| match s.kind {
            SettingKind::Switch => matches!(v.as_str(), "on" | "off"),
            SettingKind::Choice => s.options.contains(v),
            _ => true,
        };
        self.settings.get(&s.key).filter(fits).unwrap_or(&s.default)
    }
    /// Keep what was typed or chosen. Nothing for a secret forgets it.
    pub fn set(&mut self, s: &Setting, v: &str) {
        let v: String = v.trim().chars().take(TYPED).collect();
        let (to, none) = if s.kind == SettingKind::Secret { (&mut self.secrets, v.is_empty()) } else { (&mut self.settings, v == s.default) };
        if none {
            to.remove(&s.key);
        } else {
            to.insert(s.key.clone(), v);
        }
    }
    /// The settings as the script sees them. About a secret it only learns whether there is one.
    pub fn told(&self, m: &Manifest) -> BTreeMap<String, Value> {
        let tell = |s: &Setting| match s.kind {
            SettingKind::Switch => Value::Bool(self.value(s) == "on"),
            SettingKind::Secret => Value::Bool(self.secrets.contains_key(&s.key)),
            _ => Value::String(self.value(s).into()),
        };
        m.settings.iter().map(|s| (s.key.clone(), tell(s))).collect()
    }
    /// Everywhere it may ask: what it was allowed, and the addresses the user has typed in for it.
    pub fn places(&self, m: &Manifest) -> Vec<Place> {
        let typed = m.settings.iter().filter(|s| s.kind == SettingKind::Address).filter_map(|s| Place::of(self.value(s)));
        m.wants.network.iter().filter(|p| self.allowed.network.contains(p)).cloned().chain(typed).collect()
    }
    /// The headers of a request, with `{secret:key}` replaced by what the user has typed in for it. That only goes to where it
    /// belongs, and the script never gets to see it.
    pub fn headers(&self, m: &Manifest, url: &Url, all: &BTreeMap<String, String>) -> Result<Vec<Header>, String> {
        all.iter().map(|(name, v)| self.fill(m, url, v).map(|(v, secret)| (name.clone(), v, secret))).collect()
    }
    fn fill(&self, m: &Manifest, url: &Url, text: &str) -> Result<(String, bool), String> {
        const OPEN: &str = "{secret:";
        let (mut out, mut rest, mut secret) = (String::new(), text, false);
        while let Some((before, after)) = rest.split_once(OPEN) {
            let (key, after) = after.split_once('}').ok_or("a `{secret:` without its `}`")?;
            let s = m.setting(key).filter(|s| s.kind == SettingKind::Secret).ok_or(format!("there is no secret `{key}` among the settings"))?;
            if !s.to.iter().any(|p| p.holds(url)) {
                return Err(format!("the secret `{key}` may not go to {}", url.host));
            }
            out += before;
            out += self.secrets.get(key).ok_or(format!("`{key}` is not set yet"))?;
            (rest, secret) = (after, true);
        }
        Ok((out + rest, secret))
    }
    /// Remember something, or forget it.
    pub fn store(&mut self, key: &str, value: Option<Value>) -> Result<(), String> {
        let Some(v) = value else {
            self.storage.remove(key);
            return Ok(());
        };
        let long = |k: &str, v: &Value| k.len() + v.to_string().len() + 6;
        let others: usize = self.storage.iter().filter(|(k, _)| *k != key).map(|(k, v)| long(k, v)).sum();
        if others + long(key, &v) > STORAGE {
            return Err(format!("the storage is full: there is room for {} KB", STORAGE >> 10));
        }
        self.storage.insert(key.into(), v);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::url;
    use super::*;
    use serde_json::json;
    fn manifest() -> Manifest {
        let text = r#"
id = "somebody.builds"
name = "Builds"
version = "1.0.0"
api = 1
main = "main.js"
[[island]]
id = "main"
[[setting]]
key = "token"
title = "Token"
type = "secret"
to = ["api.github.com"]
[[setting]]
key = "server"
title = "Server"
type = "address"
[[setting]]
key = "loud"
title = "Loud"
type = "switch"
default = true
[[setting]]
key = "size"
title = "Size"
type = "choice"
options = ["Small", "Large"]
[permissions]
network = ["api.github.com", "example.com"]
"#;
        Manifest::parse(text).unwrap()
    }
    fn setting(m: &Manifest, key: &str) -> Setting {
        m.setting(key).unwrap().clone()
    }
    #[test]
    fn a_secret_stays_one() {
        let (m, mut r) = (manifest(), Record::default());
        let github = url::parse("https://api.github.com/user").unwrap();
        let ask = |v: &str| BTreeMap::from([("Authorization".to_string(), v.to_string())]);
        assert!(r.headers(&m, &github, &ask("Bearer {secret:token}")).unwrap_err().contains("not set"));
        r.set(&setting(&m, "token"), " abc ");
        assert_eq!(r.told(&m)["token"], json!(true));
        assert!(!serde_json::to_string(&r.told(&m)).unwrap().contains("abc"));
        assert_eq!(r.headers(&m, &github, &ask("Bearer {secret:token}")).unwrap(), [("Authorization".into(), "Bearer abc".into(), true)]);
        assert!(!r.headers(&m, &github, &ask("plain")).unwrap()[0].2);
        let other = url::parse("https://example.com/").unwrap();
        assert!(r.headers(&m, &other, &ask("{secret:token}")).unwrap_err().contains("may not go"));
        assert!(r.headers(&m, &github, &ask("{secret:server}")).is_err(), "that is no secret");
        assert!(r.headers(&m, &github, &ask("{secret:token")).is_err());
        r.set(&setting(&m, "token"), "");
        assert!(r.secrets.is_empty());
    }
    #[test]
    fn an_address_that_was_typed_in_can_be_asked() {
        let (m, mut r) = (manifest(), Record::default());
        let holds = |r: &Record, u: &str| r.places(&m).iter().any(|p| p.holds(&url::parse(u).unwrap()));
        assert!(!holds(&r, "https://api.github.com/"), "nobody has agreed to it yet");
        r.allowed = m.wants.clone();
        assert!(holds(&r, "https://api.github.com/") && !holds(&r, "https://home.example.org/"));
        r.set(&setting(&m, "server"), "https://home.example.org/api");
        assert!(holds(&r, "https://home.example.org/other"));
    }
    #[test]
    fn what_no_longer_fits_is_not_used() {
        let (m, mut r) = (manifest(), Record::default());
        assert_eq!((r.told(&m)["loud"].clone(), r.told(&m)["size"].clone()), (json!(true), json!("Small")));
        r.set(&setting(&m, "size"), "Large");
        r.set(&setting(&m, "loud"), "off");
        assert_eq!((r.told(&m)["loud"].clone(), r.told(&m)["size"].clone()), (json!(false), json!("Large")));
        r.settings.insert("size".into(), "Huge".into());
        assert_eq!(r.told(&m)["size"], json!("Small"));
    }
    #[test]
    fn the_storage_has_an_end() {
        let mut r = Record::default();
        r.store("a", Some(json!("x".repeat(40 << 10)))).unwrap();
        assert!(r.store("b", Some(json!("x".repeat(40 << 10)))).is_err());
        r.store("a", Some(json!(1))).unwrap();
        r.store("b", Some(json!("x".repeat(40 << 10)))).unwrap();
        r.store("b", None).unwrap();
        assert_eq!(r.storage.len(), 1);
    }
}
