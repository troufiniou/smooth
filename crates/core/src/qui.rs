//! What qui (<https://github.com/autobrr/qui>), a web interface for qBittorrent, tells about its instances and their torrents.
use crate::search::encode;
use serde_json::Value;
use std::collections::VecDeque;

/// How many torrents are asked for, in each direction.
pub const ROWS: usize = 20;
/// How far back the chart goes, and how much time one of its points stands for, in seconds.
pub const SPAN: f64 = 300.0;
const STEP: f64 = 5.0;
/// After this long without an answer nobody knows how fast it was.
const HOLD: f64 = 20.0;
/// The list of instances rarely changes, so it is asked for less often, in seconds.
const LIST: f64 = 15.0;

/// Why there are no numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Nobody answers at that address.
    Silent,
    /// Its certificate is not one Windows trusts.
    Certificate,
    /// The key is missing or refused.
    Key,
    /// The key may not read what is needed.
    Forbidden,
    /// Somebody answers, but not qui.
    Stranger,
    /// qui has no instance that is switched on, or not the chosen one.
    Nothing,
    /// qui is there, but qBittorrent does not answer it.
    Down,
    /// Another answer of the server.
    Code(u32),
}

impl Trouble {
    /// What an answer other than 200 means.
    pub fn of(code: u32, body: &str) -> Trouble {
        match code {
            401 => Trouble::Key,
            // Without any key qui says 403, and only the text tells it from a missing right.
            403 if body.to_ascii_lowercase().contains("unauthorized") => Trouble::Key,
            403 => Trouble::Forbidden,
            // The key is not carried along to another address.
            300..=399 => Trouble::Stranger,
            n => Trouble::Code(n),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Instance {
    pub id: u64,
    pub name: String,
    /// Whether qui reaches it. Only means something once qui had a reason to try.
    connected: bool,
    place: i64,
}

/// What goes through one instance, or all of them. Speeds in bytes a second, the rest in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flow {
    pub down: u64,
    pub up: u64,
    /// Since qBittorrent was started.
    pub session: (u64, u64),
    /// Since ever; older versions do not say.
    pub ever: Option<(u64, u64)>,
}
impl Flow {
    fn read(v: &Value) -> Option<Flow> {
        v.get("up_info_speed")?;
        let n = |k: &str| whole(&v[k]);
        Some(Flow {
            down: n("dl_info_speed"),
            up: n("up_info_speed"),
            session: (n("dl_info_data"), n("up_info_data")),
            ever: v.get("alltime_ul").filter(|v| v.is_number()).map(|_| (n("alltime_dl"), n("alltime_ul"))),
        })
    }
    fn add(&mut self, o: &Flow) {
        let both = |a: (u64, u64), b: (u64, u64)| (a.0.saturating_add(b.0), a.1.saturating_add(b.1));
        self.down = self.down.saturating_add(o.down);
        self.up = self.up.saturating_add(o.up);
        self.session = both(self.session, o.session);
        self.ever = match (self.ever, o.ever) {
            (Some(a), Some(b)) => Some(both(a, b)),
            (a, b) => a.or(b),
        };
    }
    /// Sent for each byte received: since ever if that is known, or in this session.
    pub fn ratio(&self) -> Option<f64> {
        let (down, up) = self.ever.unwrap_or(self.session);
        (down > 0).then_some(up as f64 / down as f64)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Torrent {
    pub instance: u64,
    pub name: String,
    pub down: u64,
    pub up: u64,
    pub ratio: f64,
    pub sent: u64,
    /// 0–1.
    pub done: f32,
    /// Seconds until it is complete.
    pub left: Option<i64>,
    pub seeds: u64,
    pub peers: u64,
}

/// Everything one round of questions found out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// Every instance that is switched on, to choose from.
    pub all: Vec<Instance>,
    /// Those that were asked; `None` for one that does not answer.
    pub parts: Vec<(Instance, Option<Flow>)>,
    pub sum: Flow,
    /// Only when they were asked for.
    pub lists: Option<Lists>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lists {
    /// The fastest first, and only those that move.
    pub downloads: Vec<Torrent>,
    pub uploads: Vec<Torrent>,
    pub total: u64,
    pub broken: u64,
}

/// Asks qui, and remembers between two rounds what need not be asked again.
#[derive(Default)]
pub struct Client {
    list: Vec<Instance>,
    listed: Option<f64>,
    asked: bool,
}

impl Client {
    /// One round. `get` fetches a path below the address of qui, `now` is any clock in seconds,
    /// `only` the chosen instance or 0, `lists` whether somebody looks at the torrents.
    pub fn look(&mut self, only: u64, lists: bool, now: f64, mut get: impl FnMut(&str) -> Result<String, Trouble>) -> Result<Look, Trouble> {
        if self.listed.is_none_or(|t| now - t >= LIST) {
            self.listed = None;
            let list = get("/api/instances").map_err(|t| if t == Trouble::Code(404) { Trouble::Stranger } else { t })?;
            self.list = instances(&json(&list)?)?;
            self.listed = Some(now);
        }
        let all = self.list.clone();
        let asked: Vec<Instance> = all.iter().filter(|i| only == 0 || i.id == only).cloned().collect();
        if asked.is_empty() {
            self.listed = None;
            return Err(Trouble::Nothing);
        }
        let mut look = Look { all, lists: lists.then(Lists::default), ..Default::default() };
        let mut first = None;
        for i in asked {
            // For an instance that is gone qui keeps telling the last numbers, so what counts is whether it is
            // connected. A qui that has just started has not tried yet; the first round makes it.
            let part = if self.asked && !i.connected { Err(Trouble::Down) } else { one(i.id, look.lists.as_mut(), &mut get) };
            match part {
                Ok(f) => {
                    look.sum.add(&f);
                    look.parts.push((i, Some(f)));
                }
                // What is wrong with the key is wrong everywhere.
                Err(t @ (Trouble::Key | Trouble::Silent | Trouble::Certificate)) => return Err(t),
                Err(t) => {
                    first.get_or_insert(t);
                    look.parts.push((i, None));
                }
            }
        }
        if !std::mem::replace(&mut self.asked, true) {
            self.listed = None;
        }
        if look.parts.iter().all(|p| p.1.is_none()) {
            return Err(first.unwrap_or(Trouble::Down));
        }
        if let Some(l) = &mut look.lists {
            for (v, speed) in [(&mut l.downloads, (|t| t.down) as fn(&Torrent) -> u64), (&mut l.uploads, |t| t.up)] {
                v.retain(|t| speed(t) > 0);
                v.sort_by(|a, b| speed(b).cmp(&speed(a)).then_with(|| a.name.cmp(&b.name)));
                v.truncate(ROWS);
            }
        }
        Ok(look)
    }
}

/// One instance. Its torrents go into `lists`.
fn one(id: u64, lists: Option<&mut Lists>, get: &mut impl FnMut(&str) -> Result<String, Trouble>) -> Result<Flow, Trouble> {
    let flow = match get(&format!("/api/instances/{id}/transfer-info")) {
        Ok(t) => json(&t).ok().and_then(|v| Flow::read(&v)),
        // Older versions do not have it, but the list of torrents says the same.
        Err(Trouble::Code(404)) => None,
        // qui answers for qBittorrent with an error of its own.
        Err(Trouble::Code(500..=599)) => return Err(Trouble::Down),
        Err(t) => return Err(t),
    };
    let Some(lists) = lists else {
        return match flow {
            Some(f) => Ok(f),
            None => Flow::read(&json(&get(&torrents(id, 1, "upspeed"))?)?["serverState"]).ok_or(Trouble::Stranger),
        };
    };
    let up = json(&get(&torrents(id, ROWS, "upspeed"))?)?;
    let down = json(&get(&torrents(id, ROWS, "dlspeed"))?)?;
    let flow = flow.or_else(|| Flow::read(&up["serverState"])).ok_or(Trouble::Stranger)?;
    let rows = |v: &Value| v["torrents"].as_array().into_iter().flatten().map(|t| torrent(id, t)).collect::<Vec<_>>();
    lists.uploads.extend(rows(&up));
    lists.downloads.extend(rows(&down));
    let counts = &up["counts"];
    lists.total += whole(&counts["total"]).max(whole(&counts["status"]["all"]));
    lists.broken += whole(&counts["status"]["errored"]);
    Ok(flow)
}

fn torrents(id: u64, limit: usize, sort: &str) -> String {
    // `cached`: what qui knows already, instead of making it ask qBittorrent.
    format!("/api/instances/{id}/torrents?page=0&limit={limit}&sort={sort}&order=desc&prefer=cached&filters={}", encode(r#"{"status":["active"]}"#))
}

/// Unknown paths and other servers answer with a web page.
fn json(text: &str) -> Result<Value, Trouble> {
    serde_json::from_str(text).map_err(|_| Trouble::Stranger)
}
/// A number that may come with a point, or below zero for “not known”.
fn whole(v: &Value) -> u64 {
    v.as_u64().unwrap_or_else(|| v.as_f64().unwrap_or(0.0).max(0.0) as u64)
}
/// Names may hold line breaks and other things that do not belong on one line.
fn line(v: &Value) -> String {
    v.as_str().unwrap_or("").chars().map(|c| if c.is_control() { ' ' } else { c }).take(300).collect::<String>().trim().to_string()
}

fn instances(v: &Value) -> Result<Vec<Instance>, Trouble> {
    let list = v.as_array().ok_or(Trouble::Stranger)?;
    let mut out: Vec<Instance> = list
        .iter()
        .filter(|i| i["isActive"] != Value::Bool(false))
        .filter_map(|i| {
            Some(Instance { id: i["id"].as_u64().filter(|n| *n > 0)?, name: line(&i["name"]), connected: i["connected"] != Value::Bool(false), place: i["sortOrder"].as_i64().unwrap_or(0) })
        })
        .collect();
    out.sort_by_key(|i| (i.place, i.id));
    Ok(out)
}

fn torrent(instance: u64, t: &Value) -> Torrent {
    let real = |k: &str| t[k].as_f64().filter(|n| n.is_finite()).unwrap_or(0.0).max(0.0);
    Torrent {
        instance,
        name: line(&t["name"]),
        down: whole(&t["dlspeed"]),
        up: whole(&t["upspeed"]),
        ratio: real("ratio"),
        sent: whole(&t["uploaded"]),
        done: real("progress").min(1.0) as f32,
        // 8640000 stands for never.
        left: t["eta"].as_i64().filter(|s| (1..8_640_000).contains(s)),
        seeds: whole(&t["num_seeds"]),
        peers: whole(&t["num_leechs"]),
    }
}

/// The address as it was typed or copied from the browser, as the start of every request. Empty if it is none.
pub fn address(typed: &str) -> String {
    let t = typed.trim();
    let (scheme, rest) = match t.split_once("://") {
        Some((s, rest)) if s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https") => (s.to_ascii_lowercase(), rest),
        Some(_) => return String::new(),
        None => (if at_home(host(t)) { "http" } else { "https" }.to_string(), t),
    };
    let rest = rest.split(['?', '#']).next().unwrap_or("").trim_end_matches('/');
    let rest = rest.strip_suffix("/api").unwrap_or(rest).trim_end_matches('/');
    // Whatever stands before an @ would be taken for a name and a password.
    if host(rest).is_empty() || rest.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '@' | '\\')) {
        return String::new();
    }
    format!("{scheme}://{rest}")
}
/// The host in what follows `://`, without the port.
fn host(rest: &str) -> &str {
    let h = rest.split(['/', '?', '#']).next().unwrap_or("");
    match h.strip_prefix('[') {
        Some(six) => six.split(']').next().unwrap_or(""),
        None => h.split(':').next().unwrap_or(""),
    }
}
/// This computer or one in the same house, where nobody bothers with certificates. An address without `https://`
/// is taken to mean that only there: the key should not cross the internet for everybody to read.
fn at_home(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    match h.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(a)) => a.is_private() || a.is_loopback() || a.is_link_local() || (a.octets()[0] == 100 && a.octets()[1] & 0xc0 == 64),
        Ok(std::net::IpAddr::V6(a)) => a.is_loopback() || (a.segments()[0] & 0xfe00) == 0xfc00 || (a.segments()[0] & 0xffc0) == 0xfe80,
        Err(_) => !h.contains('.') || [".local", ".lan", ".home", ".internal", ".home.arpa"].iter().any(|e| h.ends_with(e)),
    }
}

/// A key as it was pasted, if it can be one: it travels in a line of its own, so nothing may break out of that.
pub fn key(typed: &str) -> Option<&str> {
    Some(typed.trim()).filter(|k| !k.is_empty() && k.len() <= 512 && k.chars().all(|c| c.is_ascii_graphic()))
}

/// How fast it was in the last minutes.
#[derive(Clone, Debug, Default)]
pub struct History(VecDeque<(f64, u64, u64)>);
impl History {
    /// `now` is any clock in seconds.
    pub fn push(&mut self, now: f64, f: &Flow) {
        // The clock may have been set back.
        self.0.retain(|s| s.0 <= now);
        self.0.push_back((now, f.down, f.up));
        while self.0.front().is_some_and(|s| now - s.0 > SPAN + HOLD) {
            self.0.pop_front();
        }
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    /// Download and upload at even steps up to the last answer, though the answers come as they like.
    pub fn points(&self) -> Vec<(u64, u64)> {
        let now = self.0.back().map_or(0.0, |s| s.0);
        let n = (SPAN / STEP) as usize;
        (0..n)
            .map(|i| {
                let at = now - (n - 1 - i) as f64 * STEP;
                let last = self.0.iter().rev().find(|s| s.0 <= at + 0.001);
                last.filter(|s| at - s.0 <= HOLD).map_or((0, 0), |s| (s.1, s.2))
            })
            .collect()
    }
}

/// How long to wait before the next round, in milliseconds. A server that does not answer is left alone more and more.
pub fn pause(seconds: u32, failed: u32) -> u64 {
    let s = seconds.max(1) as u64;
    (s << failed.min(6)).min(s.max(60)) * 1000
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTED: &str = r#"[{"id":2,"name":"nas","isActive":true,"connected":false,"sortOrder":1},{"id":1,"name":"seed\nbox","isActive":true,"connected":true,"sortOrder":0},
        {"id":3,"name":"off","isActive":false,"connected":false,"sortOrder":2}]"#;
    const STATE: &str = r#"{"connection_status":"connected","up_info_speed":300,"dl_info_speed":200,"up_info_data":50,"dl_info_data":20,"alltime_ul":4000,"alltime_dl":1000}"#;
    const ROWS_UP: &str = r#"{"torrents":[{"hash":"a","name":"slow","upspeed":1,"ratio":2.5},{"hash":"b","name":"fast","upspeed":9.0,"eta":8640000},{"hash":"c","name":"still","upspeed":0}],
        "serverState":{"up_info_speed":7,"dl_info_speed":6},"counts":{"total":7,"status":{"all":7,"errored":1}}}"#;
    const ROWS_DOWN: &str = r#"{"torrents":[{"hash":"d","name":"new","dlspeed":5,"progress":0.6,"eta":240,"num_seeds":12,"num_leechs":-1}],"counts":{"total":7,"status":{"all":7,"errored":1}}}"#;

    fn answer(path: &str) -> Result<String, Trouble> {
        Ok(match path {
            "/api/instances" => LISTED,
            "/api/instances/1/transfer-info" => STATE,
            p if p.starts_with("/api/instances/1/torrents") => {
                assert!(p.ends_with("&filters=%7B%22status%22%3A%5B%22active%22%5D%7D"), "{p}");
                if p.contains("sort=upspeed") {
                    ROWS_UP
                } else {
                    ROWS_DOWN
                }
            }
            p if p.starts_with("/api/instances/2/") => return Err(Trouble::Code(503)),
            p => panic!("{p}"),
        }
        .into())
    }

    #[test]
    fn one_round() {
        let l = Client::default().look(0, true, 0.0, answer).unwrap();
        assert_eq!(l.all.iter().map(|i| (i.id, i.name.as_str())).collect::<Vec<_>>(), [(1, "seed box"), (2, "nas")]);
        assert_eq!(l.sum, Flow { down: 200, up: 300, session: (20, 50), ever: Some((1000, 4000)) });
        assert_eq!(l.sum.ratio(), Some(4.0));
        assert!(l.parts[0].1.is_some() && l.parts[1].1.is_none());
        let lists = l.lists.unwrap();
        assert_eq!((lists.total, lists.broken), (7, 1));
        assert_eq!(lists.uploads.iter().map(|t| (t.name.as_str(), t.up, t.left)).collect::<Vec<_>>(), [("fast", 9, None), ("slow", 1, None)]);
        let d = &lists.downloads[0];
        assert_eq!((d.done, d.left, d.seeds, d.peers), (0.6, Some(240), 12, 0));
    }
    #[test]
    fn asks_only_for_what_is_needed() {
        let mut paths = vec![];
        let mut c = Client::default();
        for now in [0.0, 5.0, 10.0, 25.0] {
            c.look(1, false, now, |p| {
                paths.push(p.to_string());
                answer(p)
            })
            .unwrap();
        }
        // The second round asks again who is connected, as the first may have been what made qui try.
        assert_eq!(paths.iter().map(|p| p == "/api/instances").collect::<Vec<_>>(), [true, false, true, false, false, true, false]);
        assert!(!paths.iter().any(|p| p.contains("torrents")));
    }
    #[test]
    fn a_lost_instance_does_not_count_with_its_last_numbers() {
        let mut c = Client::default();
        let stale = |p: &str| if p == "/api/instances" { answer(p) } else { Ok(STATE.into()) };
        // qui may just have started, so its word is not final yet.
        assert_eq!(c.look(0, false, 0.0, stale).unwrap().sum.down, 400);
        let l = c.look(0, false, 5.0, stale).unwrap();
        assert_eq!((l.sum.down, l.parts[1].1), (200, None));
        assert_eq!(c.look(2, false, 10.0, stale), Err(Trouble::Down));
        assert_eq!(c.look(9, false, 15.0, stale), Err(Trouble::Nothing));
    }
    #[test]
    fn older_servers_tell_it_with_the_torrents() {
        let old = |p: &str| if p.ends_with("transfer-info") { Err(Trouble::Code(404)) } else { answer(p) };
        for lists in [false, true] {
            let l = Client::default().look(1, lists, 0.0, old).unwrap();
            assert_eq!((l.sum.down, l.sum.up, l.sum.ever, l.lists.is_some()), (6, 7, None, lists));
            assert_eq!(l.sum.ratio(), None);
        }
    }
    #[test]
    fn what_went_wrong() {
        assert_eq!(Trouble::of(401, ""), Trouble::Key);
        assert_eq!(Trouble::of(403, "Unauthorized\n"), Trouble::Key);
        assert_eq!(Trouble::of(403, r#"{"error":"missing scope"}"#), Trouble::Forbidden);
        assert_eq!(Trouble::of(301, ""), Trouble::Stranger);
        assert_eq!(Trouble::of(500, ""), Trouble::Code(500));
        let look = |t: &str| Client::default().look(0, true, 0.0, |_| Ok(t.into()));
        assert_eq!(look("<!doctype html>"), Err(Trouble::Stranger));
        assert_eq!(look("{}"), Err(Trouble::Stranger));
        assert_eq!(look("[]"), Err(Trouble::Nothing));
        assert_eq!(Client::default().look(0, true, 0.0, |_| Err(Trouble::Code(404))), Err(Trouble::Stranger));
        // A key that is refused half way is not an instance that is down.
        let refused = |p: &str| if p == "/api/instances" { answer(p) } else { Err(Trouble::Key) };
        assert_eq!(Client::default().look(0, true, 0.0, refused), Err(Trouble::Key));
    }
    #[test]
    fn addresses_as_people_write_them() {
        for (typed, want) in [
            ("", ""),
            (" localhost:7476/ ", "http://localhost:7476"),
            ("192.168.1.4:7476", "http://192.168.1.4:7476"),
            ("100.101.102.103:7476", "http://100.101.102.103:7476"),
            ("[fd00::1]:7476", "http://[fd00::1]:7476"),
            ("nas", "http://nas"),
            ("nas.local/qui/", "http://nas.local/qui"),
            ("qui.example.org", "https://qui.example.org"),
            ("8.8.8.8:7476", "https://8.8.8.8:7476"),
            ("HTTP://qui.example.org/api/", "http://qui.example.org"),
            ("https://host/qui/api", "https://host/qui"),
            ("https://host/?x=1#top", "https://host"),
            ("https://", ""),
            ("ftp://host", ""),
            ("http://good@evil.example", ""),
            ("two words", ""),
        ] {
            assert_eq!(address(typed), want, "{typed}");
            assert_eq!(address(want), want, "{typed}, twice");
        }
    }
    #[test]
    fn keys() {
        assert_eq!(key(" abc123 \n"), Some("abc123"));
        assert_eq!([key(""), key("a\r\nHost: x"), key("é")], [None; 3]);
    }
    #[test]
    fn the_chart_has_even_steps() {
        let mut h = History::default();
        assert_eq!(h.points(), vec![(0, 0); 60]);
        for (t, d) in [(1000.0, 1), (1002.0, 2), (1012.0, 3), (1100.0, 4)] {
            h.push(t, &Flow { down: d, ..Default::default() });
        }
        let p: Vec<u64> = h.points().iter().map(|p| p.0).collect();
        // It ends with the last answer; one is good for twenty seconds.
        assert_eq!((p.len(), p[59], p[58]), (60, 4, 0));
        assert_eq!(p[38..47], [0, 1, 2, 2, 3, 3, 3, 3, 0][..]);
        h.push(2000.0, &Flow::default());
        assert_eq!(h.0.len(), 1);
    }
    #[test]
    fn a_silent_server_is_left_alone() {
        assert_eq!([0, 1, 2, 9].map(|n| pause(5, n)), [5000, 10_000, 20_000, 60_000]);
        assert_eq!(pause(15, 3), 60_000);
    }
}
