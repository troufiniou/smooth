//! Calls in Discord, as far as the sound tells: when one goes on, and what was muted for it.
//!
//! Discord tells other programs nothing about a call unless its makers have approved them. But whoever is in one has the
//! microphone open, and Windows knows that.

/// The name of the program if it is Discord, in any of its versions.
pub fn caller(exe: &str) -> Option<&'static str> {
    let file = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
    [("discord.exe", "Discord"), ("discordptb.exe", "Discord PTB"), ("discordcanary.exe", "Discord Canary")].into_iter().find(|c| file.eq_ignore_ascii_case(c.0)).map(|c| c.1)
}

/// How long neither the microphone nor the sound may be open before a call is over. Changing a device closes them for a moment.
const PAUSE: u64 = 2500;

/// Whether a call goes on. All times in milliseconds, on any clock that only goes forward.
#[derive(Debug, Default)]
pub struct Line {
    since: Option<u64>,
    heard: u64,
    leaving: bool,
}
impl Line {
    /// What is open right now. Only the microphone begins a call: every message makes a sound. But it may close during one,
    /// while somebody only listens. Returns since when there has been a call.
    pub fn look(&mut self, now: u64, microphone: bool, sound: bool) -> Option<u64> {
        if microphone || sound && self.since.is_some() && !self.leaving {
            self.heard = now;
            self.since.get_or_insert(now);
        } else if self.leaving || now.saturating_sub(self.heard) >= PAUSE {
            *self = Line::default();
        }
        self.since
    }
    /// It was hung up, so the sound Discord makes at the end does not count.
    pub fn leave(&mut self, leaving: bool) {
        self.leaving = leaving;
    }
}

/// What was muted here. Windows remembers that for a program even after it has ended, so it has to be taken back, or nobody
/// would hear its user in the next call.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Muted {
    pub microphone: bool,
    pub sound: bool,
}
impl Muted {
    pub fn any(self) -> bool {
        self.microphone || self.sound
    }
    /// For a file, with the process it was done to.
    pub fn write(self, process: u32) -> String {
        format!("{process} {} {}", self.microphone as u8, self.sound as u8)
    }
    pub fn read(text: &str) -> Option<(u32, Muted)> {
        let v: Vec<u32> = text.split_whitespace().map(|n| n.parse().ok()).collect::<Option<_>>()?;
        let &[process, microphone, sound] = &v[..] else { return None };
        Some((process, Muted { microphone: microphone != 0, sound: sound != 0 }))
    }
}

/// How full a meter is, in so many steps. Voices are far below the loudest there is, so it goes by decibels.
pub fn steps(peak: f32, of: u8) -> u8 {
    const FAINT: f32 = -50.0;
    let db = 20.0 * peak.clamp(0.0, 1.0).max(1e-6).log10();
    ((1.0 - db / FAINT).clamp(0.0, 1.0) * of as f32).round() as u8
}

/// What the button that leaves a call is called, in the languages of Discord. It may speak another one than Windows. Left out are
/// those where the button to log out has the same name.
const LEAVE: &[&str] = &[
    "Disconnect",
    "Leave Call",
    "Trennen",
    "Verbindung trennen",
    "Anruf verlassen",
    "Déconnecter",
    "Se déconnecter",
    "Quitter l'appel",
    "Desconectar",
    "Desconectarse",
    "Salir de la llamada",
    "Sair da chamada",
    "Disconnetti",
    "Disconnettiti",
    "Abbandona chiamata",
    "Verbinding verbreken",
    "Rozłącz",
    "Rozłącz się",
    "Отключиться",
    "Отключить",
    "Від'єднатися",
    "Від'єднати",
    "Відключитися",
    "Bağlantıyı Kes",
    "切断",
    "通話を切断",
    "연결 끊기",
    "断开连接",
    "断开",
    "中斷連線",
    "中斷連接",
    "Koppla från",
    "Koppla ned",
    "Frakobl",
    "Afbryd",
    "Afbryd forbindelsen",
    "Koble fra",
    "Katkaise yhteys",
    "Odpojit",
    "Odpojit se",
    "Kapcsolat bontása",
    "Lecsatlakozás",
    "Deconectează-te",
    "Прекъсване на връзката",
    "Ngắt kết nối",
    "ตัดการเชื่อมต่อ",
    "डिस्कनेक्ट करें",
    "डिस्कनेक्ट",
    "Prekini vezu",
    "Atsijungti",
    "Atsijungti nuo skambučio",
];
/// Whether a button with that name leaves the call.
pub fn leaves(name: &str) -> bool {
    let plain = |s: &str| s.trim().replace(['\u{2019}', '\u{2bc}'], "'").to_lowercase();
    let name = plain(name);
    LEAVE.iter().any(|l| plain(l) == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_discord_calls() {
        assert_eq!(caller(r"C:\Users\a\AppData\Local\Discord\app-1.0.9200\Discord.exe"), Some("Discord"));
        assert_eq!(caller(r"C:\L\DiscordCanary\app-1\DISCORDCANARY.exe"), Some("Discord Canary"));
        assert_eq!([r"C:\Discord\Update.exe", r"C:\x\NotDiscord.exe", "", "Microsoft.Teams"].map(caller), [None; 4]);
    }
    #[test]
    fn a_call_begins_with_the_microphone_and_ends_when_all_is_closed() {
        let mut l = Line::default();
        assert_eq!(l.look(0, false, true), None, "a message came in");
        assert_eq!(l.look(1000, true, true), Some(1000));
        // The microphone is off in Discord itself, and somebody talks.
        assert_eq!(l.look(60_000, false, true), Some(1000));
        // Another device.
        assert_eq!(l.look(61_000, false, false), Some(1000));
        assert_eq!(l.look(62_000, true, true), Some(1000));
        assert_eq!(l.look(63_000, false, false), Some(1000));
        assert_eq!(l.look(64_500, false, false), None);
        assert_eq!(l.look(65_000, false, true), None);
        assert_eq!(l.look(70_000, true, false), Some(70_000), "a new one counts from its own start");
    }
    #[test]
    fn hanging_up_does_not_wait_for_the_sound() {
        let mut l = Line::default();
        l.look(0, true, true);
        l.leave(true);
        assert_eq!(l.look(500, true, true), Some(0), "not yet");
        assert_eq!(l.look(1000, false, true), None);
        assert_eq!(l.look(1200, false, true), None);
        // The next one is like any other.
        l.look(2000, true, true);
        assert_eq!(l.look(3000, false, true), Some(2000));
    }
    #[test]
    fn what_was_muted_is_written_down() {
        let m = Muted { microphone: true, sound: false };
        assert_eq!(Muted::read(&m.write(4711)), Some((4711, m)));
        assert_eq!(["", "1 2", "a 1 0", "1 1 0 0"].map(Muted::read), [None; 4]);
    }
    #[test]
    fn a_voice_fills_a_good_part_of_the_meter() {
        assert_eq!((steps(0.0, 30), steps(0.001, 30), steps(1.0, 30), steps(7.0, 30)), (0, 0, 30, 30));
        assert!((10..25).contains(&steps(0.1, 30)));
    }
    #[test]
    fn the_button_to_leave_in_many_languages() {
        for name in ["Disconnect", " disconnect ", "Se déconnecter", "Verbindung trennen", "Від’єднатися"] {
            assert!(leaves(name), "{name}");
        }
        for name in ["", "Mute", "Log Out", "Déconnexion", "Abmelden", "Disconnect Account"] {
            assert!(!leaves(name), "{name}");
        }
    }
}
