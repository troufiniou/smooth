//! Talks to the process as Smooth does, without the walls that are around it there.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

struct Host {
    child: Child,
    to: ChildStdin,
    lines: Receiver<Value>,
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Host {
    fn new(script: &str) -> Host {
        Host::with(json!({ "main.js": script }), json!({}))
    }
    fn with(files: Value, settings: Value) -> Host {
        let mut child = Command::new(env!("CARGO_BIN_EXE_smooth-host")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let (tx, lines) = channel();
        std::thread::spawn(move || out.lines().map_while(Result::ok).all(|l| tx.send(serde_json::from_str(&l).unwrap()).is_ok()));
        let mut h = Host { to: child.stdin.take().unwrap(), child, lines };
        h.tell(json!({"say": "start", "main": "main.js", "files": files, "settings": settings, "storage": {"n": 5}, "locale": "pl", "version": "1.0.0", "dark": true}));
        h.tell(json!({"say": "see", "views": ["island:a"]}));
        h
    }
    fn tell(&mut self, v: Value) {
        writeln!(self.to, "{v}").unwrap();
    }
    fn hear(&self) -> Value {
        self.lines.recv_timeout(Duration::from_secs(10)).expect("an answer")
    }
    fn silent(&self) -> bool {
        self.lines.recv_timeout(Duration::from_millis(300)).is_err()
    }
    fn click(&mut self, rev: u64, handler: u64) {
        self.tell(json!({"say": "event", "view": "island:a", "rev": rev, "handler": handler}));
    }
}

#[test]
fn a_view_follows_its_clicks() {
    let mut h = Host::new(
        r#"import { island, Row, Text, Button, storage } from "smooth";
        let n = storage.get("n");
        island("a", () => Row({ gap: 4 }, n, n > 5 && Text("more", { color: "accent" }), Button("+", () => { n += 1; })));"#,
    );
    let v = h.hear();
    assert_eq!((&v["say"], &v["view"], &v["rev"]), (&json!("view"), &json!("island:a"), &json!(1)));
    assert_eq!(v["root"], json!({"gap": 4, "type": "row", "children": [{"text": "5", "type": "text"}, {"click": 0, "text": "+", "type": "button"}]}));
    h.click(1, 0);
    let v = h.hear();
    assert_eq!((&v["rev"], &v["root"]["children"][1]["text"]), (&json!(2), &json!("more")));
    // One that comes late still means what was there then.
    h.click(1, 0);
    assert_eq!(h.hear()["root"]["children"][0]["text"], "7");
    h.click(99, 0);
    h.click(3, 44);
    assert!(h.silent());
}
#[test]
fn nothing_is_said_when_nothing_changes() {
    let mut h = Host::new(r#"import { island, Text, every } from "smooth"; let n = 0; every(20, () => { n += 1; }); island("a", () => Text(Math.min(n, 2)));"#);
    assert_eq!(h.hear()["root"]["text"], "1");
    assert_eq!(h.hear()["root"]["text"], "2");
    assert!(h.silent());
    h.tell(json!({"say": "see", "views": []}));
    assert!(h.silent());
}
#[test]
fn it_rests_while_nobody_looks() {
    let mut h = Host::new(r#"import { island, Text, every } from "smooth"; let n = 0; every(20, () => { n += 1; console.log("tick"); }); island("a", () => Text("x"));"#);
    let ticks = |h: &Host| std::iter::from_fn(|| h.lines.recv_timeout(Duration::from_millis(200)).ok().filter(|_| true)).take(5).filter(|v| v["text"] == "tick").count();
    assert!(ticks(&h) >= 4);
    h.tell(json!({"say": "see", "views": []}));
    std::thread::sleep(Duration::from_millis(100));
    while h.lines.try_recv().is_ok() {}
    assert!(h.silent());
    h.tell(json!({"say": "see", "views": ["island:a"]}));
    assert!(ticks(&h) >= 4);
}
#[test]
fn a_loop_without_end_is_stopped_and_the_rest_goes_on() {
    let mut h = Host::new(
        r#"import { island, Row, Button } from "smooth"; let n = 0;
        island("a", () => Row(n, Button("hang", () => { for (;;); }), Button("hog", () => { const a = []; for (;;) a.push("x".repeat(1e5) + a.length); }), Button("+", () => { n += 1; })));"#,
    );
    h.hear();
    for bad in [0, 1] {
        h.click(1, bad);
        assert_eq!(h.hear()["say"], "failed");
    }
    h.click(1, 2);
    assert_eq!(h.hear()["root"]["children"][0]["text"], "1");
}
#[test]
fn promises_without_end_are_stopped_too() {
    let mut h = Host::new(r#"import { island, Button } from "smooth"; const f = () => Promise.resolve().then(f); let n = 0; island("a", () => Button(n, { onClick: () => { n += 1; f(); } }));"#);
    h.hear();
    h.click(1, 0);
    let all: Vec<Value> = (0..3).map(|_| h.hear()).collect();
    assert!(all.iter().any(|v| v["root"]["text"] == "1") && all.iter().any(|v| v["say"] == "failed"), "{all:?}");
}
#[test]
fn a_promise_that_nobody_looked_after_is_told() {
    let h = Host::new(r#"const a = async () => { throw new Error("lost"); }; const b = a(); b.catch(() => {}); a();"#);
    assert!(h.hear()["text"].as_str().unwrap().contains("lost"));
    assert!(h.silent());
}
#[test]
fn mistakes_come_with_their_place() {
    let h = Host::new("import { island } from \"smooth\";\nisland(\"a\", () => nothing.here);\n");
    let v = h.hear();
    assert_eq!(v["say"], "failed");
    assert!(v["text"].as_str().unwrap().contains("main.js:2"), "{v}");
    let v = Host::new("let a = ;").hear();
    assert!(v["text"].as_str().unwrap().contains("main.js:1"), "{v}");
}
#[test]
fn its_own_files_and_no_others() {
    let main = r#"import { island } from "smooth"; import { view } from "./lib/view.js"; island("a", view);"#;
    let h = Host::with(
        json!({"main.js": main, "lib/view.js": "import { word } from '../word.js'; import { Text } from 'smooth'; export const view = () => Text(word);", "word.js": "export const word = 'found';"}),
        json!({}),
    );
    assert_eq!(h.hear()["root"]["text"], "found");
    for bad in ["../main.js", "C:/Windows/win.ini", "fs", "./nothing.js"] {
        assert_eq!(Host::new(&format!("import '{bad}';")).hear()["say"], "failed", "{bad}");
    }
}
#[test]
fn a_question_and_its_answer() {
    let mut h = Host::new(
        r#"import { island, Text } from "smooth"; let t = "…"; island("a", () => Text(t));
        try { const r = await fetch("https://a.de/", { headers: { Accept: "x" } }); t = (await r.json()).name + r.headers.get("X-Left"); } catch (e) { t = e.message; }"#,
    );
    let q = h.hear();
    assert_eq!(q["want"], json!({"do": "fetch", "url": "https://a.de/", "method": "GET", "headers": {"Accept": "x"}}));
    h.tell(json!({"say": "answer", "id": q["id"], "ok": true, "value": {"status": 200, "url": "https://a.de/", "headers": {"x-left": "3"}, "body": "{\"name\":\"n\"}"}}));
    assert_eq!(h.hear()["root"]["text"], "n3");
}
#[test]
fn a_search_gives_only_the_newest() {
    let mut h = Host::new(
        r#"import { search, copy } from "smooth";
        search(async (q) => { await new Promise((r) => setTimeout(r, 80)); return [{ title: q, mark: "x", onClick: () => copy(q) }]; });"#,
    );
    h.tell(json!({"say": "query", "query": 1, "text": "a"}));
    h.tell(json!({"say": "query", "query": 2, "text": "ab"}));
    let v = h.hear();
    assert_eq!((&v["query"], &v["hits"][0]["title"]), (&json!(2), &json!("ab")));
    h.tell(json!({"say": "event", "view": "search", "rev": 2, "handler": 0}));
    assert_eq!(h.hear()["want"], json!({"do": "copy", "text": "ab"}));
    assert!(h.silent());
}
#[test]
fn a_view_in_place_of_another_says_what_it_is_made_from() {
    let mut h = Host::new(r#"import { replace, Column, on } from "smooth"; replace("switcher", (d) => Column((d?.windows ?? []).map((w) => w.title)));"#);
    h.tell(json!({"say": "data", "topic": "switcher", "number": 7, "value": {"windows": [{"title": "one"}]}}));
    h.tell(json!({"say": "see", "views": ["view:switcher"]}));
    let v = h.hear();
    assert_eq!((&v["after"], &v["root"]["children"][0]["text"]), (&json!(7), &json!("one")));
    // The same picture for newer data has to be known as such.
    h.tell(json!({"say": "data", "topic": "switcher", "number": 8, "value": {"windows": [{"title": "one"}]}}));
    assert_eq!(h.hear()["after"], 8);
}
/// Each of them draws everything it has without a mistake, also before there are any data.
#[test]
fn the_ones_that_come_with_smooth_run() {
    let all = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extensions");
    let mut n = 0;
    for d in std::fs::read_dir(all).unwrap().flatten().filter(|d| d.path().join("main.js").exists()) {
        let files: serde_json::Map<String, Value> = std::fs::read_dir(d.path())
            .unwrap()
            .flatten()
            .map(|f| (f.file_name().into_string().unwrap(), f.path()))
            .filter(|f| f.0.ends_with(".js"))
            .map(|(name, p)| (name, std::fs::read_to_string(p).unwrap().into()))
            .collect();
        let main = files["main.js"].as_str().unwrap();
        // Its views, by the calls that make them.
        let views: Vec<String> = [("\nisland(\"", "island:"), ("\npanel(\"", "panel:"), ("\nreplace(\"", "view:")]
            .iter()
            .flat_map(|(call, kind)| main.split(call).skip(1).map(move |r| format!("{kind}{}", r.split('"').next().unwrap())))
            .collect();
        let found = main.contains("\nsearch(");
        let settings = json!({"repository": "a/b", "token": false, "every": "Every 2 minutes", "name": true, "numbers": true, "shown": ""});
        let mut h = Host::with(files.into(), settings);
        h.tell(json!({"say": "data", "topic": "switcher", "number": 1, "value": {"room": [1700, 900], "windows": [], "selected": 0, "query": ""}}));
        h.tell(json!({"say": "see", "views": views}));
        h.tell(json!({"say": "query", "query": 1, "text": "heart"}));
        let mut left = views;
        let mut hits = !found;
        while !left.is_empty() || !hits {
            let v = h.hear();
            assert_ne!(v["say"], "failed", "{:?}: {v}", d.path());
            left.retain(|w| v["view"] != w.as_str());
            hits |= v["hits"].as_array().is_some_and(|a| a.len() == 8 && a[0]["mark"] != "");
            if v["say"] == "ask" {
                h.tell(json!({"say": "answer", "id": v["id"], "ok": false, "value": "not now"}));
            }
        }
        n += 1;
    }
    assert!(n >= 5);
}
