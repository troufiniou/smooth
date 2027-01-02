//! Addresses an extension may ask for. They are taken apart here and nowhere else: if two readers of an address disagreed about
//! which host it names, one could be allowed and another one asked.

use serde::{Deserialize, Serialize};

/// An address in parts that have been checked.
#[derive(Clone, Debug, PartialEq)]
pub struct Url {
    pub secure: bool,
    pub host: String,
    pub port: u16,
    /// From the slash on, without the `#fragment`.
    pub path: String,
}

impl std::fmt::Display for Url {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (kind, usual) = if self.secure { ("https", 443) } else { ("http", 80) };
        write!(f, "{kind}://{}", self.host)?;
        if self.port != usual {
            write!(f, ":{}", self.port)?;
        }
        f.write_str(&self.path)
    }
}

/// This computer, the only place that may be asked without encryption.
fn here(host: &str) -> bool {
    host == "localhost" || host == "127.0.0.1"
}

pub fn parse(s: &str) -> Option<Url> {
    // Everything that readers of addresses are known to disagree about.
    if s.len() > 8000 || s.bytes().any(|b| !(0x21..0x7f).contains(&b) || b == b'\\') {
        return None;
    }
    let (secure, rest) = match s.split_once("://")? {
        ("https", r) => (true, r),
        ("http", r) => (false, r),
        _ => return None,
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (place, path) = rest.split_at(end);
    let (host, port) = match place.split_once(':') {
        Some((h, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => (h, p.parse().ok().filter(|p| *p != 0)?),
        Some(_) => return None,
        None => (place, if secure { 443 } else { 80 }),
    };
    let host = host.to_ascii_lowercase();
    if !is_host(&host) || !secure && !here(&host) {
        return None;
    }
    let path = path.split('#').next().unwrap_or("");
    Some(Url { secure, host, port, path: if path.starts_with('/') { path.into() } else { format!("/{path}") } })
}

/// Letters, digits, dots and hyphens.
fn is_host(h: &str) -> bool {
    let part = |p: &str| (1..=63).contains(&p.len()) && !p.starts_with('-') && !p.ends_with('-') && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    h.len() <= 253 && h.split('.').all(part)
}

impl Url {
    /// Where a redirect leads that was the answer to this.
    pub fn follow(&self, to: &str) -> Option<Url> {
        if to.contains("://") {
            return parse(to);
        }
        let origin = format!("{}://{}:{}", if self.secure { "https" } else { "http" }, self.host, self.port);
        match to {
            t if t.starts_with("//") => parse(&format!("{}:{t}", if self.secure { "https" } else { "http" })),
            t if t.starts_with('/') => parse(&format!("{origin}{t}")),
            t => parse(&format!("{origin}{}/{t}", self.path.split('?').next()?.rsplit_once('/')?.0)),
        }
    }
    pub fn same_place(&self, o: &Url) -> bool {
        (self.secure, &self.host, self.port) == (o.secure, &o.host, o.port)
    }
}

/// A place in the list of permissions: `api.example.com`, `*.example.com` or `localhost:8123`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    host: String,
    /// One that was written down; otherwise the usual ones.
    port: Option<u16>,
    below: bool,
}
impl Place {
    pub fn parse(s: &str) -> Option<Place> {
        let (host, port) = match s.split_once(':') {
            Some((h, p)) => (h, Some(p.parse().ok().filter(|p| *p != 0)?)),
            None => (s, None),
        };
        let (below, host) = host.strip_prefix("*.").map_or((false, host), |h| (true, h));
        // `*.com` would be everybody.
        let enough = if below { host.contains('.') } else { host.contains('.') || host == "localhost" };
        (host == host.to_ascii_lowercase() && is_host(host) && enough).then(|| Place { host: host.into(), port, below })
    }
    /// The place an address that somebody has typed leads to.
    pub fn of(address: &str) -> Option<Place> {
        let u = parse(address.trim())?;
        let usual = u.port == if u.secure { 443 } else { 80 };
        Some(Place { host: u.host, port: (!usual).then_some(u.port), below: false })
    }
    pub fn holds(&self, u: &Url) -> bool {
        let host = u.host == self.host && !self.below || self.below && u.host.strip_suffix(&self.host).is_some_and(|h| h.ends_with('.'));
        host && u.port == self.port.unwrap_or(if u.secure { 443 } else { 80 })
    }
}
impl std::fmt::Display for Place {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}{}", if self.below { "*." } else { "" }, self.host)?;
        self.port.map_or(Ok(()), |p| write!(f, ":{p}"))
    }
}

impl Serialize for Place {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}
impl<'de> Deserialize<'de> for Place {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Place, D::Error> {
        Place::parse(&String::deserialize(d)?).ok_or_else(|| serde::de::Error::custom("not a place"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_in_parts() {
        let u = parse("https://API.Example.com/a/b?x=1#frag").unwrap();
        assert_eq!((u.host.as_str(), u.port, u.path.as_str()), ("api.example.com", 443, "/a/b?x=1"));
        assert_eq!(parse("https://a.de").unwrap().path, "/");
        assert_eq!(parse("https://a.de?x").unwrap().path, "/?x");
        assert_eq!(parse("http://localhost:8123/x").unwrap().port, 8123);
    }
    #[test]
    fn what_could_be_read_in_two_ways_is_refused() {
        for bad in [
            "http://example.com/",
            "https://good.com@evil.com/",
            "https://good.com\\@evil.com/",
            "https://evil.com\\.good.com/",
            "https://good.com:443@evil.com/",
            "https://good.com:/",
            "https://good.com:0/",
            "https://good.com:99999/",
            "https:///evil.com",
            "https://good.com /",
            "https://good.com\n/",
            "https://gооd.com/",
            "https://[::1]/",
            "https://a..b/",
            "file:///c:/",
            "javascript:alert(1)",
            "",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
    #[test]
    fn places_hold_what_they_say() {
        let holds = |p: &str, u: &str| Place::parse(p).unwrap().holds(&parse(u).unwrap());
        assert!(holds("api.github.com", "https://api.github.com/x"));
        assert!(!holds("api.github.com", "https://api.github.com.evil.com/x"));
        assert!(!holds("api.github.com", "https://api.github.com:8443/x"));
        assert!(holds("*.example.com", "https://a.b.example.com/"));
        assert!(!holds("*.example.com", "https://example.com/") && !holds("*.example.com", "https://notexample.com/"));
        assert!(holds("localhost:8123", "http://localhost:8123/") && !holds("localhost", "http://localhost:8123/"));
        for bad in ["*", "*.com", "com", "https://a.com", "a.com/x", "A.com", "a b.com", "a.com:x", ""] {
            assert_eq!(Place::parse(bad), None, "{bad}");
        }
    }
    #[test]
    fn an_address_of_the_user_opens_only_that_place() {
        let p = Place::of(" https://home.example.org:8123/lovelace ").unwrap();
        assert_eq!(p.to_string(), "home.example.org:8123");
        assert!(p.holds(&parse("https://home.example.org:8123/api").unwrap()) && !p.holds(&parse("https://home.example.org/api").unwrap()));
        assert_eq!(Place::of("home"), None);
    }
    #[test]
    fn redirects() {
        let u = parse("https://a.de/x/y?z").unwrap();
        assert_eq!(u.follow("/q").unwrap().path, "/q");
        assert_eq!(u.follow("q?1").unwrap().path, "/x/q?1");
        assert_eq!(u.follow("//b.de/q").unwrap().host, "b.de");
        assert!(!u.same_place(&u.follow("https://b.de/").unwrap()) && u.same_place(&u.follow("q").unwrap()));
        assert_eq!(u.follow("http://b.de/"), None, "never back to an open line");
    }
}
