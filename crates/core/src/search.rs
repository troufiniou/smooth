//! Ranking for Start and Alt+Tab: accent-blind, forgiving, and fast enough to run on every key.

pub fn fold(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'ą' | 'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ă' => 'a',
        'ć' | 'ç' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'ę' | 'é' | 'è' | 'ê' | 'ë' | 'ě' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ł' | 'ľ' | 'ĺ' => 'l',
        'ń' | 'ñ' | 'ň' => 'n',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'ő' => 'o',
        'ř' | 'ŕ' => 'r',
        'ś' | 'š' | 'ß' | 'ș' | 'ş' => 's',
        'ť' | 'ț' | 'ţ' => 't',
        'ú' | 'ù' | 'û' | 'ü' | 'ů' | 'ű' => 'u',
        'ź' | 'ż' | 'ž' => 'z',
        'ý' | 'ÿ' => 'y',
        c => c,
    }
}

/// Higher is better; `None` when `query` does not match. Every query word must match somewhere.
pub fn score(query: &str, name: &str) -> Option<i32> {
    let name: Vec<char> = name.chars().collect();
    let low: Vec<char> = name.iter().map(|&c| fold(c)).collect();
    let start = |i: usize| i == 0 || !low[i - 1].is_alphanumeric() || (name[i].is_uppercase() && name[i - 1].is_lowercase()) || (low[i].is_ascii_digit() && !low[i - 1].is_ascii_digit());
    let mut total = 0;
    let mut any = false;
    for word in query.split_whitespace() {
        any = true;
        let q: Vec<char> = word.chars().map(fold).collect();
        total += word_score(&q, &low, &start)?;
    }
    any.then_some(total - (low.len() as i32) / 4)
}

fn word_score(q: &[char], low: &[char], start: &dyn Fn(usize) -> bool) -> Option<i32> {
    let n = q.len();
    if n > low.len() {
        return None;
    }
    let mut best: Option<i32> = None;
    for i in 0..=low.len() - n {
        if low[i..i + n] == *q {
            let s = if i == 0 && n == low.len() {
                1000
            } else if i == 0 {
                800
            } else if start(i) {
                600
            } else {
                300 - i.min(40) as i32
            };
            best = best.max(Some(s + n as i32 * 4));
        }
    }
    if best.is_some() {
        return best;
    }
    // Initials: "vsc" finds Visual Studio Code.
    let initials: Vec<char> = (0..low.len()).filter(|&i| low[i].is_alphanumeric() && start(i)).map(|i| low[i]).collect();
    if n >= 2 && initials.starts_with(q) {
        return Some(500 + n as i32 * 4);
    }
    // Letters in order, starting at a word, without big holes.
    if n < 3 {
        return None;
    }
    (0..low.len())
        .filter(|&i| low[i] == q[0] && start(i))
        .filter_map(|s| {
            let (mut at, mut gaps) = (s, 0i32);
            for &c in &q[1..] {
                let next = low[at + 1..].iter().position(|&x| x == c)?;
                gaps += next as i32;
                at += next + 1;
            }
            (gaps <= n as i32).then_some(200 - gaps * 15)
        })
        .max()
}

/// Words for programs of Windows that are neither in their name nor, for some, in the name of their program.
/// First how the id of the app starts, or its program without the ending; then what people type.
const WORDS: &[(&str, &[&str])] = &[
    ("mstsc", &["rdp", "mstsc", "remote desktop"]),
    ("Microsoft.Windows.RemoteDesktop", &["rdp", "mstsc", "remote desktop"]),
    ("Microsoft.WindowsNotepad_", &["notepad"]),
    ("Microsoft.WindowsCalculator_", &["calc", "calculator"]),
    ("Microsoft.Paint_", &["mspaint", "paint"]),
    ("Microsoft.ScreenSketch_", &["snippingtool", "snipping tool"]),
    ("Microsoft.WindowsTerminal_", &["wt", "terminal"]),
    ("Microsoft.Windows.Explorer", &["explorer"]),
    ("Microsoft.Windows.ControlPanel", &["control", "control panel"]),
    ("cmd", &["command prompt"]),
    ("regedit", &["registry editor"]),
    ("taskmgr", &["task manager"]),
];

/// Like `score`, but an app also answers to its program ("regedit") and to a few words of its own ("rdp"),
/// because Windows translates the names of its apps. `target` may be empty.
pub fn score_app(query: &str, name: &str, id: &str, target: &str) -> Option<i32> {
    let q: String = query.trim().chars().map(fold).collect();
    let by = |word: &str| {
        // One or two letters are the start of too many things.
        if q == word {
            Some(900)
        } else {
            (q.chars().count() >= 3 && word.starts_with(&q)).then_some(560)
        }
    };
    // Classic programs of Windows have their path as the id: `{folder}\notepad.exe`.
    let path = if target.is_empty() { id } else { target };
    let file = path.rsplit_once('\\').map_or(String::new(), |p| p.1.to_lowercase());
    let program = file.rsplit_once('.').map_or(file.as_str(), |p| p.0);
    // Many apps start through an updater of that name, and nobody looks for an uninstaller by its file.
    let own = !file.is_empty() && program != "update" && !program.starts_with("unins");
    let file = own.then(|| by(program).max((q == file).then_some(900))).flatten();
    let words = WORDS.iter().filter(|(app, _)| *app == program || (app.contains('.') && id.starts_with(app))).flat_map(|w| w.1);
    score(query, name).max(file).max(words.filter_map(|w| by(w)).max())
}

/// `yt lofi` and friends. Returns the label and the address.
pub fn shortcut(query: &str) -> Option<(&'static str, String)> {
    let (key, rest) = query.trim().split_once(' ')?;
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    let (name, base) = match key.to_lowercase().as_str() {
        "yt" => ("YouTube", "https://www.youtube.com/results?search_query="),
        "gh" => ("GitHub", "https://github.com/search?q="),
        "wiki" | "w" => ("Wikipedia", "https://en.wikipedia.org/w/index.php?search="),
        "maps" => ("Google Maps", "https://www.google.com/maps/search/"),
        "so" => ("Stack Overflow", "https://stackoverflow.com/search?q="),
        "crates" => ("crates.io", "https://crates.io/search?q="),
        _ => return None,
    };
    Some((name, format!("{base}{}", encode(rest))))
}

pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// `example.com/x` typed into search is an address, `file.txt` is not.
pub fn as_url(q: &str) -> Option<String> {
    let q = q.trim();
    if q.contains(char::is_whitespace) {
        return None;
    }
    if ["https://", "http://"].iter().any(|s| q.get(..s.len()).is_some_and(|b| b.eq_ignore_ascii_case(s))) {
        return (q.len() > 10).then(|| q.to_string());
    }
    let host = q.split(['/', '?', '#']).next()?;
    let (host, port) = host.split_once(':').unwrap_or((host, "443"));
    let tld = host.rsplit('.').next()?.to_ascii_lowercase();
    let known = ["com", "org", "net", "io", "dev", "pl", "eu", "de", "uk", "app", "ai", "gg", "tv", "me", "co", "gov", "edu", "xyz", "rs"];
    (host.contains('.') && !host.starts_with('.') && !host.contains('@') && port.parse::<u16>().is_ok() && known.contains(&tld.as_str())).then(|| format!("https://{q}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn best<'a>(q: &str, names: &[&'a str]) -> Option<&'a str> {
        names.iter().filter_map(|n| score(q, n).map(|s| (s, *n))).max_by_key(|x| x.0).map(|x| x.1)
    }
    #[test]
    fn apps_answer_to_their_program_and_to_common_words() {
        let system = r"C:\Windows\System32";
        let notepad = ("Bloc-notes", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", String::new());
        let remote = ("Connexion Bureau à distance", "Microsoft.Windows.RemoteDesktop", format!(r"{system}\mstsc.exe"));
        let registry = ("Éditeur du Registre", r"{F38BF404-1D43-42F2-9305-67DE0B28FC23}\regedit.exe", String::new());
        let prompt = ("Invite de commandes", r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\cmd.exe", format!(r"{system}\cmd.exe"));
        let discord = ("Discord", "com.squirrel.Discord.Discord", r"C:\D\Update.exe".to_string());
        let find = |q: &str, a: &(&str, &str, String)| score_app(q, a.0, a.1, &a.2);
        for (q, a) in [
            ("notepad", &notepad),
            ("Notep", &notepad),
            ("bloc", &notepad),
            ("rdp", &remote),
            ("MSTSC", &remote),
            ("mstsc.exe", &remote),
            ("remote desk", &remote),
            ("regedit", &registry),
            ("cmd", &prompt),
        ] {
            assert!(find(q, a).is_some(), "{q}");
        }
        assert_eq!(find("update", &discord), None);
        assert_eq!(find("rdp", &notepad), None);
        assert_eq!(find("microsoft", &notepad), None, "an id is not a name");
        assert_eq!(find("cm", &prompt), None);
        assert_eq!(find("", &prompt), None);
        // The very program comes before one whose name only starts like it, but after one of that name.
        assert!(find("notepad", &notepad) > score("notepad", "Notepad++"));
        assert!(find("notepad", &notepad) < score("notepad", "Notepad"));
    }
    #[test]
    fn ranks() {
        let apps = ["Visual Studio Code", "Discord", "Disk Cleanup", "Microsoft Edge", "Settings", "Źródło", "Paint 3D", "Notepad++", "Steam"];
        assert_eq!(best("disc", &apps), Some("Discord"));
        assert_eq!(best("vsc", &apps), Some("Visual Studio Code"));
        assert_eq!(best("code", &apps), Some("Visual Studio Code"));
        assert_eq!(best("zrodlo", &apps), Some("Źródło"));
        assert_eq!(best("edge mic", &apps), Some("Microsoft Edge"));
        assert_eq!(best("dscrd", &apps), Some("Discord"));
        assert_eq!(best("qqq", &apps), None);
        assert_eq!(best("", &apps), None);
        assert!(score("steam", "Steam") > score("steam", "Steam Support Center"));
    }
    #[test]
    fn accents_need_not_be_typed() {
        for (typed, name) in
            [("priklad", "Příklad"), ("tazky", "Ťažký"), ("dabel", "Ďábel"), ("lubica", "Ľubica"), ("erzsebet furdo", "Erzsébet Fürdő"), ("stiri tari", "Știri Țări"), ("dorde", "Đorđe")]
        {
            assert!(score(typed, name).is_some(), "{typed}");
            assert_eq!(score(typed, name), score(name, name), "{typed}");
        }
    }
    #[test]
    fn urls_and_shortcuts() {
        assert_eq!(as_url("github.com/x").as_deref(), Some("https://github.com/x"));
        assert_eq!(as_url("notes.txt"), None);
        assert_eq!(as_url("hello world.com"), None);
        for q in ["GITHUB.COM", "example.com:8443/x", "example.com?q=a.b", "example.com#top"] {
            assert_eq!(as_url(q), Some(format!("https://{q}")));
        }
        assert_eq!(as_url("HTTPS://Example.com").as_deref(), Some("HTTPS://Example.com"));
        for q in ["ola@example.com", "example.com:x", "example.com:", "example.com:99999", "notes.txt?a.com", ".com:80", "https://"] {
            assert_eq!(as_url(q), None, "{q}");
        }
        assert_eq!(shortcut("yt lo fi").unwrap().1, "https://www.youtube.com/results?search_query=lo%20fi");
        assert_eq!(encode("zażółć"), "za%C5%BC%C3%B3%C5%82%C4%87");
    }
}
