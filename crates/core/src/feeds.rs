//! Parsers for the few things that come from the network, and for Steam's own files.
use crate::date::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Town {
    pub name: String,
    pub region: String,
    pub lat: f64,
    pub lon: f64,
}

/// What to ask for a town, until there is an answer: as it was typed, and then with the comma that has to stand before
/// a state or a country. `Auburn Washington` alone finds nothing, and `New York` must not be taken apart.
pub fn town_names(typed: &str) -> Vec<String> {
    let words: Vec<&str> = typed.split_whitespace().collect();
    let apart = if typed.contains(',') { 0 } else { words.len().saturating_sub(1).min(3) };
    let with_comma = (1..=apart).map(|n| words.split_at(words.len() - n)).map(|(town, region)| format!("{}, {}", town.join(" "), region.join(" ")));
    std::iter::once(words.join(" ")).chain(with_comma).collect()
}

/// Open-Meteo's geocoding answer: every town of that name, so the user can pick. Its order puts any county seat before
/// a larger town, and dams and hills are in it as well. Here real places come first, those with just this name, by size.
pub fn towns(json: &str, typed: &str) -> Vec<Town> {
    use crate::search::plain;
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let s = |x: &Value, k: &str| x.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let name = plain(typed.split(',').next().unwrap_or_default().trim());
    let mut all: Vec<_> = v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            let region = [s(t, "admin1"), s(t, "country")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
            let town = Town { name: s(t, "name"), region, lat: t["latitude"].as_f64()?, lon: t["longitude"].as_f64()? };
            let kind = s(t, "feature_code");
            let place = kind.is_empty() || kind.starts_with("PPL");
            Some(((!place, plain(&town.name) != name, std::cmp::Reverse(t["population"].as_u64().unwrap_or(0))), town))
        })
        .collect();
    all.sort_by_key(|t| t.0);
    all.into_iter().map(|t| t.1).collect()
}

/// The address to fetch a calendar from. `webcal` is what links call it that are meant for a calendar program.
pub fn calendar(typed: &str) -> Option<String> {
    let (scheme, rest) = typed.trim().split_once("://")?;
    let secure = ["https", "webcal", "webcals"].iter().any(|s| scheme.eq_ignore_ascii_case(s));
    (secure && !rest.is_empty()).then(|| format!("https://{rest}"))
}

/// A local calendar file, such as one exported from Outlook or Apple Calendar, as an absolute path.
/// `file:///…` links and paths in quotes copied from Explorer are accepted too.
pub fn calendar_file(typed: &str) -> Option<String> {
    let raw = typed.trim().trim_matches('"');
    let there = |path: &str| {
        let path = Path::new(path);
        let ics = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ics"));
        (ics && path.is_file()).then(|| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()).to_string_lossy().into_owned())
    };
    match raw.strip_prefix("file:///") {
        // A browser writes a space as `%20`. Who types the link may not, and names can have a `%` of their own.
        Some(path) => there(&crate::toast::decode(path)).or_else(|| there(path)),
        None => there(raw),
    }
}

/// A username, @mention, or whose page a pasted address of GitHub is: a profile, or something in a repository.
pub fn github_user(text: &str) -> &str {
    let path = text.split_once(['?', '#']).map_or(text, |(path, _)| path);
    const SITE: &str = "github.com";
    // Behind the site comes the name, and behind that whatever belongs to it. `git` writes a colon in between.
    if let Some(behind) = path.to_ascii_lowercase().find(SITE).and_then(|i| path[i + SITE.len()..].strip_prefix(['/', ':'])) {
        return behind.split('/').next().unwrap_or("");
    }
    path.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("")
}

/// The public contributions calendar of a GitHub profile: `(date, level 0-4, count)`, oldest first.
pub fn contributions(html: &str) -> Vec<(Date, u8, u32)> {
    let attr = |tag: &str, k: &str| -> Option<String> {
        let s = tag.find(&format!("{k}=\""))? + k.len() + 2;
        Some(tag[s..].split('"').next()?.to_string())
    };
    let mut counts = std::collections::HashMap::new();
    for t in html.split("<tool-tip").skip(1) {
        let (Some(id), Some(text)) = (attr(t.split('>').next().unwrap_or(""), "for"), t.split('>').nth(1)) else { continue };
        let n = text.trim_start().split(' ').next().unwrap_or("").replace(',', "").parse::<u32>().unwrap_or(0);
        counts.insert(id, n);
    }
    let mut out: Vec<_> = html
        .split("<td")
        .skip(1)
        .filter_map(|t| {
            let tag = t.split('>').next()?;
            let date = Date::parse(&attr(tag, "data-date")?)?;
            let n = attr(tag, "id").and_then(|id| counts.get(&id).copied()).unwrap_or(0);
            Some((date, attr(tag, "data-level")?.parse().ok()?, n))
        })
        .collect();
    out.sort();
    out
}

/// `"key" "value"` pairs anywhere in a Valve KeyValues file. Quotes and backslashes in them come with a backslash.
pub fn vdf(text: &str, key: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let mut rest = l.chars().peekable();
            // The next thing in quotes, unless the line has become a comment.
            let mut quoted = || {
                loop {
                    match rest.next()? {
                        '"' => break,
                        '/' if rest.peek() == Some(&'/') => return None,
                        _ => {}
                    }
                }
                let mut s = String::new();
                loop {
                    match rest.next()? {
                        '"' => return Some(s),
                        '\\' => match rest.next()? {
                            c @ ('"' | '\\') => s.push(c),
                            c => s.extend(['\\', c]),
                        },
                        c => s.push(c),
                    }
                }
            };
            let k = quoted()?;
            let v = quoted()?;
            k.eq_ignore_ascii_case(key).then_some(v)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar_addresses() {
        for t in ["https://a.example/B.ics?k=C", "webcal://a.example/B.ics?k=C", "webcals://a.example/B.ics?k=C", "Webcal://a.example/B.ics?k=C", " HTTPS://a.example/B.ics?k=C "] {
            assert_eq!(calendar(t).as_deref(), Some("https://a.example/B.ics?k=C"), "{t}");
        }
        assert_eq!(calendar("https://a.example/?next=webcal://b").as_deref(), Some("https://a.example/?next=webcal://b"));
        for t in ["", "http://a.example/b.ics", "a.example/b.ics", "https://", "webcal:// ", "ftp://a.example"] {
            assert_eq!(calendar(t), None, "{t}");
        }
    }
    #[test]
    fn reads_local_calendar_files() {
        let path = std::env::temp_dir().join(format!("smooth-calendar-{}.ics", std::process::id()));
        std::fs::write(&path, "BEGIN:VCALENDAR\nEND:VCALENDAR\n").unwrap();
        let text = path.to_str().unwrap();
        let absolute = std::path::absolute(&path).unwrap();
        assert_eq!(calendar_file(text).as_deref(), absolute.to_str());
        assert_eq!(calendar_file(&format!("\"{text}\"")).as_deref(), absolute.to_str());
        assert_eq!(calendar_file(&format!("file:///{}", text.replace('\\', "/"))).as_deref(), absolute.to_str());
        assert_eq!(calendar_file("https://a.example/B.ics"), None);
        assert_eq!(calendar_file("missing.ics"), None);
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn links_to_calendar_files_may_be_escaped() {
        let dir = std::env::temp_dir().join(format!("smooth-calendar-links-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let link = |name: &str| format!("file:///{}/{name}", dir.to_str().unwrap().replace('\\', "/"));
        for (name, written) in [("Đà Nẵng #100%.ics", "%C4%90%C3%A0%20N%E1%BA%B5ng%20%23100%25.ics"), ("Work #1.ics", "Work #1.ics"), ("100%.ics", "100%.ics"), ("a%20b.ics", "a%20b.ics")] {
            std::fs::write(dir.join(name), "").unwrap();
            assert_eq!(calendar_file(&link(written)).map(std::path::PathBuf::from), Some(dir.join(name)), "{written}");
        }
        // Where both are there, the link means what it says.
        std::fs::write(dir.join("a b.ics"), "").unwrap();
        assert_eq!(calendar_file(&link("a%20b.ics")).map(std::path::PathBuf::from), Some(dir.join("a b.ics")));
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn picks_a_london() {
        let t = towns(
            r#"{"results":[{"name":"London","admin1":"England","country":"United Kingdom","latitude":51.5,"longitude":-0.1},{"name":"London","admin1":"Ontario","country":"Canada","latitude":42.9,"longitude":-81.2}]}"#,
            "London",
        );
        assert_eq!(t[1].region, "Ontario, Canada");
        assert!(towns("{}", "").is_empty() && towns("x", "").is_empty());
    }
    #[test]
    fn a_larger_town_comes_before_a_county_seat() {
        let town = |name: &str, state: &str, kind: &str, n: u32| format!(r#"{{"name":"{name}","admin1":"{state}","feature_code":"{kind}","population":{n},"latitude":1.0,"longitude":1.0}}"#);
        let all = [town("Auburn Dam", "California", "DAM", 0), town("Auburn", "Nebraska", "PPLA2", 3500), town("New Auburn", "Ohio", "PPL", 90000), town("Auburn", "Washington", "PPL", 87000)];
        let json = format!(r#"{{"results":[{}]}}"#, all.join(","));
        let found: Vec<_> = towns(&json, "auburn, us").into_iter().map(|t| t.region).collect();
        assert_eq!(found, ["Washington", "Nebraska", "Ohio", "California"]);
    }
    #[test]
    fn a_state_gets_its_comma() {
        assert_eq!(town_names(" Auburn  Washington "), ["Auburn Washington", "Auburn, Washington"]);
        assert_eq!(town_names("Boston New Hampshire"), ["Boston New Hampshire", "Boston New, Hampshire", "Boston, New Hampshire"]);
        assert_eq!(town_names("Auburn, WA"), ["Auburn, WA"]);
        assert_eq!(town_names("London"), ["London"]);
    }
    #[test]
    fn reads_github_user() {
        for input in ["ada", "@ada", "https://github.com/ada/", "https://github.com/ada?tab=repositories", "https://github.com/ada/#readme", "https://github.com/ada?tab=repositories&q=org/repo"] {
            assert_eq!(github_user(input), "ada", "{input}");
        }
        // A repository belongs to somebody, and so does every page in it.
        for input in [
            "https://github.com/ada/engine",
            "github.com/ada/engine",
            "HTTPS://GitHub.com/ada/engine.git",
            "https://github.com/ada/engine/issues/5?q=a",
            "git@github.com:ada/engine.git",
            "https://gist.github.com/ada/1843",
        ] {
            assert_eq!(github_user(input), "ada", "{input}");
        }
        assert_eq!((github_user("https://github.com/"), github_user("")), ("", ""));
    }
    #[test]
    fn reads_contributions() {
        let h = r#"<td data-date="2026-12-24" id="d-0-1" data-level="3" role="x"></td><td data-date="2026-12-23" id="d-0-0" data-level="0"></td>
          <tool-tip id="t1" for="d-0-1" x>13 contributions on December 24th.</tool-tip><tool-tip for="d-0-0">No contributions on December 23rd.</tool-tip>"#;
        assert_eq!(contributions(h), [(Date::new(2026, 12, 23), 0, 0), (Date::new(2026, 12, 24), 3, 13)]);
    }
    #[test]
    fn steam_names_may_have_quotes() {
        assert_eq!(vdf(r#""name" "The \"Best\" Game""#, "name"), [r#"The "Best" Game"#]);
        assert_eq!(vdf(r#""path" "D:\\Games""#, "path"), [r"D:\Games"]);
    }
    #[test]
    fn steam_ignores_commented_key_values() {
        let text = r#"
            // "name" "Old name"
            "name" // "Not a real value"
            "name" "The \"Best\" Game" // "name" "Other"
            "name" "http://example.test"
        "#;
        assert_eq!(vdf(text, "name"), [r#"The "Best" Game"#, "http://example.test"]);
        let libraries = r#"
            // "path" "C:\\Old"
            "path" "D:\\Games"
        "#;
        assert_eq!(vdf(libraries, "path"), [r"D:\Games"]);
    }
    #[test]
    fn reads_steam() {
        assert_eq!(vdf("\"AppState\"\n{\n\t\"appid\"\t\t\"322170\"\n\t\"name\"\t\t\"Geometry Dash\"\n}", "name"), ["Geometry Dash"]);
    }
}
