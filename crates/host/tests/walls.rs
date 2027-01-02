//! The process inside of its walls. What tries to get out is an example, which `--test walls` alone does not build again.
use smooth_platform::jail::{self, Heard, Jail};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

const NAME: &str = "smooth.test";

fn start(exe: &Path, name: &str) -> (Jail, Receiver<Heard>) {
    let (tx, rx) = channel();
    let j = Jail::new(exe, name, move |h| {
        let _ = tx.send(h);
    });
    (j.unwrap(), rx)
}
fn host() -> PathBuf {
    env!("CARGO_BIN_EXE_smooth-host").into()
}
fn wait(rx: &Receiver<Heard>) -> Heard {
    rx.recv_timeout(Duration::from_secs(15)).expect("something from the other side")
}

#[test]
fn nothing_gets_through() {
    let exe = host().parent().unwrap().join("examples").join("escape.exe");
    let dir = std::env::temp_dir().join("smooth-walls");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("secret.txt"), "x").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let line = format!("{}|{}\n", dir.display(), listener.local_addr().unwrap().port());
    // Without the walls all of it works. Otherwise this would prove nothing. Only a computer may be offline.
    let mut free = Command::new(&exe).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    free.stdin.take().unwrap().write_all(line.as_bytes()).unwrap();
    let all = String::from_utf8(free.wait_with_output().unwrap().stdout).unwrap();
    assert!(all.lines().filter(|l| l.starts_with("could")).count() >= 7, "{all}");

    let (j, rx) = start(&exe, NAME);
    assert!(j.say(line));
    let mut could = vec![];
    loop {
        match wait(&rx) {
            Heard::Line(l) if l == "done" => break,
            Heard::Line(l) => could.push(l),
            Heard::Ended(c) => panic!("ended with {c:#x} after {could:?}"),
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(could.is_empty(), "{could:?}");
}
#[test]
fn a_script_runs_inside() {
    let (j, rx) = start(&host(), NAME);
    let script = r#"import { island, Text } from 'smooth'; island('a', () => Text('hi'));"#;
    let begin = serde_json::json!({"say": "start", "main": "m.js", "files": {"m.js": script}, "settings": {}, "storage": {}, "locale": "en", "version": "1", "dark": true});
    assert!(j.say(format!("{begin}\n{{\"say\":\"see\",\"views\":[\"island:a\"]}}\n")));
    assert!(matches!(wait(&rx), Heard::Line(l) if l.contains("\"hi\"")));
    assert!(j.costs().1 < 16 << 20);
    // Without us it is gone.
    drop(j);
    assert!(matches!(wait(&rx), Heard::Ended(_)));
}
#[test]
fn a_line_without_end_is_the_end() {
    let (j, rx) = start(&host(), NAME);
    let begin = serde_json::json!({"say": "start", "main": "m.js", "files": {"m.js": "console.log('x'.repeat(2e6));"}, "settings": {}, "storage": {}, "locale": "en", "version": "1", "dark": true});
    j.say(format!("{begin}\n"));
    assert!(matches!(wait(&rx), Heard::Ended(_)));
}
#[test]
fn who_says_too_much_has_to_wait() {
    let (j, rx) = start(&host(), NAME);
    let begin = serde_json::json!({"say": "start", "main": "m.js", "files": {"m.js": "setInterval(() => { for (let i = 0; i < 1000; i++) console.log('x'); }, 16);"}, "settings": {}, "storage": {}, "locale": "en", "version": "1", "dark": true});
    j.say(format!("{begin}\n"));
    let (t, mut n) = (Instant::now(), 0);
    while t.elapsed() < Duration::from_secs(3) {
        assert!(matches!(wait(&rx), Heard::Line(_)));
        n += 1;
    }
    assert!((200..1300).contains(&n), "{n} lines");
}
/// From a folder of the user that programs in containers have no rights in, as where Smooth is installed.
#[test]
fn it_starts_from_a_private_folder() {
    let dir = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("smooth-walls-private");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("host.exe");
    std::fs::copy(host(), &exe).unwrap();
    let (j, rx) = start(&exe, "smooth.test-private");
    j.say("{\"say\":\"start\",\"main\":\"m.js\",\"files\":{\"m.js\":\"console.log('up')\"}}\n".into());
    let first = wait(&rx);
    drop(j);
    std::thread::sleep(Duration::from_millis(300));
    let _ = std::fs::remove_dir_all(&dir);
    jail::forget("smooth.test-private");
    assert!(matches!(first, Heard::Line(ref l) if l.contains("up")), "{}", if let Heard::Ended(c) = first { format!("{c:#x}") } else { "another line".into() });
}
