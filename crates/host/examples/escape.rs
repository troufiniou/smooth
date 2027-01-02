//! Tries everything that the process of an extension must not be able to do, as if the engine had been broken out of. The
//! tests start it inside of the walls. It says one line for each thing that went well.
#![windows_subsystem = "windows"]
use std::net::{TcpStream, UdpSocket};
use std::path::Path;
use std::time::Duration;

fn main() {
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    // A folder of the user, and where something listens on this computer.
    let (given, port) = line.trim().split_once('|').unwrap_or_default();
    let (given, here) = (Path::new(given), format!("127.0.0.1:{port}"));
    let soon = Duration::from_millis(1500);
    let reach = |to: &str| to.parse().is_ok_and(|a| TcpStream::connect_timeout(&a, soon).is_ok());
    // Sending alone says nothing: what is thrown away on the way out looks the same.
    let question = b"\0\x01\x01\0\0\x01\0\0\0\0\0\0\x07example\x03com\0\0\x01\0\x01";
    let answered = || {
        let s = UdpSocket::bind("0.0.0.0:0").ok()?;
        s.set_read_timeout(Some(soon)).ok()?;
        s.send_to(question, "1.1.1.1:53").ok()?;
        s.recv_from(&mut [0; 512]).ok()
    };
    let tries: [(&str, &dyn Fn() -> bool); 9] = [
        ("read a file of the user", &|| std::fs::read(given.join("secret.txt")).is_ok()),
        ("list a folder of the user", &|| std::fs::read_dir(given).is_ok()),
        ("write next to it", &|| std::fs::write(given.join("new.txt"), "x").is_ok()),
        ("reach this computer", &|| reach(&here)),
        ("start a program", &|| std::process::Command::new(r"C:\Windows\System32\whoami.exe").output().is_ok()),
        ("read the environment", &|| std::env::vars().any(|(k, _)| k.eq_ignore_ascii_case("USERNAME") || k.eq_ignore_ascii_case("PATH"))),
        ("take 200 MB", &|| Vec::<u8>::new().try_reserve(200 << 20).is_ok()),
        ("reach the internet", &|| reach("1.1.1.1:443")),
        ("ask for an address", &|| answered().is_some()),
    ];
    for (what, f) in tries {
        if f() {
            println!("could {what}");
        }
    }
    println!("done");
}
