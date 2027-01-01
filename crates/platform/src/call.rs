//! The call in Discord: how long it has gone on, its sound, and the way out of it.
//!
//! Everything about the sound is between us and Windows, which has a volume for what each program plays and records. Only
//! hanging up needs Discord itself: its own button is pressed, the way a screen reader does it.
use crate::audio::{controls_of, devices, enumerator, prefer, Control, Device};
use crate::util::{data_dir, foreground, process_path, read, run, take, thread};
use crate::{wins, Post};
use smooth_core::call::{caller, leaves, steps, Line, Muted};
use std::path::PathBuf;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::{E_ACCESSDENIED, HWND};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// How many steps the meters have.
pub const STEPS: u8 = 30;

/// A call as it is right now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    /// The path of the program.
    pub exe: String,
    pub name: &'static str,
    pub seconds: i64,
    pub muted: Muted,
    /// How loud it is here and there, while somebody looks.
    pub you: u8,
    pub others: u8,
    /// Those there are. Kept up to date while somebody looks.
    pub microphones: Vec<Device>,
    pub outputs: Vec<Device>,
    /// The ids of those the call uses.
    pub microphone: String,
    pub output: String,
    /// Discord has been told to use a certain device, so it does not follow Windows.
    pub stubborn: bool,
    /// The button to hang up has been pressed.
    pub leaving: bool,
}
pub enum News {
    /// It has begun, or something about it has changed; `None`: it is over.
    Call(Option<Now>),
    /// This program would not hang up.
    Stuck(String),
}
pub enum Cmd {
    /// These programs use a microphone now.
    Recording(Vec<String>),
    /// Somebody looks at the panel.
    Watch(bool),
    Microphone(bool),
    Sound(bool),
    /// Speak into that one, or listen on that one.
    Use(String),
    HangUp,
    /// Whether the button was found and pressed.
    Pressed(bool),
    /// Nobody wants to know about calls any more.
    Forget,
    /// The program ends. Unless it starts again right away, what was muted is given back. Answers when that is done.
    Stop(bool, Sender<()>),
}

/// What was muted, for the next start: this one may end at any time.
fn note() -> PathBuf {
    data_dir().join("call.txt")
}
fn write_down(process: u32, m: Muted) {
    let _ = if m.any() { std::fs::write(note(), m.write(process)) } else { std::fs::remove_file(note()) };
}

/// The sound of one program on one device.
struct Voice {
    device: String,
    input: bool,
    /// Stays the same for as long as it is open.
    key: String,
    control: Control,
}
impl Voice {
    fn open(&self) -> bool {
        unsafe { self.control.0.GetState().is_ok_and(|s| s == AudioSessionStateActive) }
    }
    fn muted(&self) -> bool {
        unsafe { self.control.1.GetMute().is_ok_and(|m| m.as_bool()) }
    }
    fn mute(&self, on: bool) -> bool {
        unsafe { self.control.1.SetMute(on, std::ptr::null()).is_ok() }
    }
    fn peak(&self) -> f32 {
        unsafe { self.control.0.cast::<IAudioMeterInformation>().and_then(|m| m.GetPeakValue()).unwrap_or(0.0) }
    }
}

struct Call {
    exe: String,
    voices: Vec<Voice>,
    /// Those that were there at the last look.
    known: Vec<String>,
    ours: Muted,
    process: u32,
}
impl Call {
    fn of(&self, input: bool) -> impl Iterator<Item = &Voice> {
        self.voices.iter().filter(move |v| v.input == input)
    }
    fn is_open(&self, input: bool) -> bool {
        self.of(input).any(Voice::open)
    }
    /// The one that is in use. Those on other devices are left from before.
    fn current(&self, input: bool) -> Option<&Voice> {
        self.of(input).find(|v| v.open()).or_else(|| self.of(input).next())
    }
    fn is_muted(&self, input: bool) -> bool {
        self.current(input).map_or(if input { self.ours.microphone } else { self.ours.sound }, Voice::muted)
    }
    fn mute(&mut self, input: bool, on: bool) {
        // First of all in the file: after this the program may end on any line.
        *(if input { &mut self.ours.microphone } else { &mut self.ours.sound }) = on;
        if on {
            write_down(self.process, self.ours);
        }
        for v in self.of(input) {
            v.mute(on);
        }
        if !on {
            write_down(self.process, self.ours);
        }
    }
    /// See what the program has open by now.
    fn look(&mut self, e: &IMMDeviceEnumerator, refused: &mut Vec<String>) {
        self.voices = [eCapture, eRender].into_iter().flat_map(|flow| voices(e, flow, &self.exe, refused)).collect();
        if let Some(p) = self.current(true).or(self.current(false)).and_then(|v| unsafe { v.control.0.GetProcessId().ok() }) {
            self.process = p;
        }
        for v in &self.voices {
            let ours = if v.input { self.ours.microphone } else { self.ours.sound };
            // On another device it would be loud again.
            if ours && !self.known.contains(&v.key) {
                v.mute(true);
            }
        }
        self.known = self.voices.iter().map(|v| v.key.clone()).collect();
        // Whoever has turned it on elsewhere means that.
        let now =
            Muted { microphone: self.ours.microphone && (self.of(true).next().is_none() || self.is_muted(true)), sound: self.ours.sound && (self.of(false).next().is_none() || self.is_muted(false)) };
        if now != self.ours {
            self.ours = now;
            write_down(self.process, now);
        }
    }
    /// Let them be heard again. What nobody is there for any more is left to the next call.
    fn give_back(&self, what: Muted) -> Muted {
        let back = |input| self.of(input).filter(|v| v.mute(false)).count() > 0;
        Muted { microphone: what.microphone && !back(true), sound: what.sound && !back(false) }
    }
}

fn voices(e: &IMMDeviceEnumerator, flow: EDataFlow, exe: &str, refused: &mut Vec<String>) -> Vec<Voice> {
    let mut out = vec![];
    unsafe {
        let Ok(all) = e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else { return out };
        for d in (0..all.GetCount().unwrap_or(0)).filter_map(|i| all.Item(i).ok()) {
            let Ok(device) = d.GetId().map(take) else { continue };
            // Some security programs ask the user each time, see `Ears`.
            if refused.contains(&device) {
                continue;
            }
            match d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) {
                Ok(m) => {
                    for control in controls_of(&m).unwrap_or_default().into_iter().filter(|c| c.2 == exe) {
                        let key = control.0.GetSessionInstanceIdentifier().map(take).unwrap_or_default();
                        out.push(Voice { device: device.clone(), input: flow == eCapture, key, control });
                    }
                }
                Err(e) if e.code() == E_ACCESSDENIED => refused.push(device),
                Err(_) => {}
            }
        }
    }
    out
}

/// Sleeps until Discord uses a microphone. Runs until the sender is dropped.
pub fn start(post: Post<News>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    thread("call", move || {
        let Ok(e) = enumerator() else { return };
        let start = Instant::now();
        let clock = || start.elapsed().as_millis() as u64;
        // What an earlier call has left muted, and the process it was. Without one it is to be given back in any case.
        let mut left = read(note()).and_then(|t| Muted::read(&t));
        let (mut call, mut line) = (None::<Call>, Line::default());
        let (mut watch, mut refused) = (false, vec![]);
        let mut last = None::<Now>;
        // When the devices were looked at, when another one was chosen, and until when hanging up may take.
        let (mut looked, mut chosen, mut until) = (0, 0, None::<u64>);
        loop {
            let pause = match &call {
                None => None,
                Some(_) if watch => Some(Duration::from_millis(125)),
                Some(_) => Some(Duration::from_millis(1000)),
            };
            let next = match pause {
                None => match rx.recv() {
                    Ok(c) => Some(c),
                    Err(_) => return,
                },
                Some(p) => match rx.recv_timeout(p) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(_) => return,
                },
            };
            let now = clock();
            // Right after another device was chosen it must not take a second until that one is muted as well.
            let mut anew = now.saturating_sub(looked) >= 1000 || chosen > 0 && now.saturating_sub(chosen) < 4000;
            match next {
                Some(Cmd::Recording(all)) => {
                    anew = true;
                    if call.is_none() {
                        call = all.into_iter().find(|exe| caller(exe).is_some()).map(|exe| Call { exe, voices: vec![], known: vec![], ours: Muted::default(), process: 0 });
                        if let Some(c) = &mut call {
                            line = Line::default();
                            c.look(&e, &mut refused);
                            match left.take() {
                                // This program has started again during the call.
                                Some((process, m)) if process == c.process => c.ours = m,
                                Some((_, m)) => {
                                    c.give_back(m);
                                    write_down(0, Muted::default());
                                }
                                None => {}
                            }
                        }
                    }
                }
                Some(Cmd::Watch(on)) => (watch, anew) = (on, on),
                Some(Cmd::Microphone(on)) => call.iter_mut().for_each(|c| c.mute(true, on)),
                Some(Cmd::Sound(on)) => call.iter_mut().for_each(|c| c.mute(false, on)),
                Some(Cmd::Use(id)) => {
                    prefer(&id);
                    (chosen, anew) = (now, true);
                }
                Some(Cmd::HangUp) => {
                    if let Some(c) = call.as_ref().filter(|_| until.is_none()) {
                        // Until the button is found. The thread answers long before that.
                        until = Some(now + 20_000);
                        let (exe, own) = (c.exe.clone(), own.clone());
                        thread("hang up", move || drop(own.send(Cmd::Pressed(hang_up(&exe).unwrap_or(false)))));
                    }
                }
                Some(Cmd::Pressed(yes)) => {
                    if until.is_some() {
                        line.leave(yes);
                        until = Some(if yes { now + 5000 } else { now });
                    }
                }
                Some(Cmd::Forget) => {
                    line = Line::default();
                    if let Some(c) = call.take() {
                        let rest = c.give_back(c.ours);
                        write_down(0, rest);
                        left = rest.any().then_some((0, rest));
                    }
                    (last, until) = (None, None);
                    post(News::Call(None));
                }
                Some(Cmd::Stop(again, done)) => {
                    if let Some(c) = call.as_ref().filter(|c| c.ours.any() && !again) {
                        write_down(0, c.give_back(c.ours));
                    }
                    let _ = done.send(());
                    return;
                }
                None => {}
            }
            let Some(c) = &mut call else { continue };
            if anew {
                c.look(&e, &mut refused);
                looked = now;
            }
            let Some(since) = line.look(now, c.is_open(true), c.is_open(false)) else {
                if c.ours.any() {
                    let rest = c.give_back(c.ours);
                    write_down(0, rest);
                    left = rest.any().then_some((0, rest));
                }
                (call, until) = (None, None);
                if last.take().is_some() {
                    post(News::Call(None));
                }
                continue;
            };
            if until.is_some_and(|t| t <= now) {
                until = None;
                line.leave(false);
                post(News::Stuck(c.exe.clone()));
            }
            let mut n = Now {
                name: caller(&c.exe).unwrap_or_default(),
                exe: c.exe.clone(),
                seconds: (now - since) as i64 / 1000,
                muted: Muted { microphone: c.is_muted(true), sound: c.is_muted(false) },
                leaving: until.is_some(),
                ..Default::default()
            };
            let used = |input| c.current(input).map(|v| v.device.clone()).unwrap_or_default();
            (n.microphone, n.output) = (used(true), used(false));
            if watch {
                let level = |input, muted: bool| if muted { 0 } else { c.of(input).filter(|v| v.open()).map(|v| steps(v.peak(), STEPS)).max().unwrap_or(0) };
                (n.you, n.others) = (level(true, n.muted.microphone), level(false, n.muted.sound));
            }
            match last.as_ref().filter(|_| !(watch && anew)) {
                Some(l) => (n.microphones, n.outputs, n.stubborn) = (l.microphones.clone(), l.outputs.clone(), l.stubborn),
                None => {
                    n.microphones = devices(&e, eCapture).unwrap_or_default();
                    n.outputs = devices(&e, eRender).unwrap_or_default();
                    // It takes a moment to change over.
                    n.stubborn = now.saturating_sub(chosen.max(since)) > 4000 && (strays(&e, eCapture, &n.microphone) || strays(&e, eRender, &n.output));
                }
            }
            if last.as_ref() != Some(&n) {
                last = Some(n.clone());
                post(News::Call(Some(n)));
            }
        }
    });
    tx
}
/// Whether that device is none of those Windows would choose.
fn strays(e: &IMMDeviceEnumerator, flow: EDataFlow, device: &str) -> bool {
    let usual = |role| unsafe { e.GetDefaultAudioEndpoint(flow, role).and_then(|d| d.GetId()).map(take).unwrap_or_default() };
    !device.is_empty() && ![eConsole, eCommunications].into_iter().any(|r| usual(r) == device)
}

/// The button of Discord that leaves the call, if its page says that it is there.
fn way_out(a: &IUIAutomation, exe: &str) -> Result<Option<IUIAutomationElement>> {
    unsafe {
        let buttons = a.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ButtonControlTypeId.0))?;
        let names = a.CreateCacheRequest()?;
        names.AddProperty(UIA_NamePropertyId)?;
        names.AddProperty(UIA_BoundingRectanglePropertyId)?;
        let mut best: Option<(i32, IUIAutomationElement)> = None;
        for w in windows_of(exe) {
            let Ok(all) = a.ElementFromHandle(w).and_then(|root| root.FindAllBuildCache(TreeScope_Descendants, &buttons, &names)) else { continue };
            for b in (0..all.Length().unwrap_or(0)).filter_map(|i| all.GetElement(i).ok()) {
                if b.CachedName().is_ok_and(|n| leaves(&n.to_string())) {
                    // Linked accounts in the settings have such a button as well. That of the call is at the bottom.
                    let at = b.CachedBoundingRectangle().map_or(0, |r| r.bottom);
                    if best.as_ref().is_none_or(|b| at > b.0) {
                        best = Some((at, b));
                    }
                }
            }
        }
        Ok(best.map(|(_, b)| b))
    }
}
fn windows_of(exe: &str) -> Vec<HWND> {
    wins::all().into_iter().filter(|w| wins::class(*w).starts_with("Chrome_WidgetWin") && process_path(wins::pid(*w)).as_deref() == Some(exe)).collect()
}

/// A window that was made visible, and where it was before.
enum Shown {
    Minimized(HWND),
    /// Behind this one.
    Behind(HWND, HWND),
}
impl Shown {
    fn back(self) {
        unsafe {
            match self {
                Shown::Minimized(w) => wins::minimize(w.0 as isize),
                Shown::Behind(w, above) => drop(SetWindowPos(w, Some(above), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS)),
            }
        }
    }
}
/// Discord says what is on its page only once the page has been seen: not while it is minimized, covered by another window
/// or in the notification area. So it is shown for a moment.
fn show(exe: &str) -> Vec<Shown> {
    let real = |w: &HWND| unsafe { IsWindowVisible(*w).as_bool() && GetWindow(*w, GW_OWNER).is_err() } && !wins::title(w.0 as isize).is_empty();
    let all: Vec<HWND> = windows_of(exe).into_iter().filter(real).collect();
    if all.is_empty() {
        // It only has an icon. Started again it opens its window.
        run(exe, "", false);
    }
    let place = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    all.into_iter()
        .filter_map(|w| unsafe {
            if IsIconic(w).as_bool() {
                let _ = ShowWindowAsync(w, SW_RESTORE);
                return Some(Shown::Minimized(w));
            }
            let topmost = |w| GetWindowLongPtrW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
            if topmost(w) {
                return None;
            }
            let above = GetWindow(w, GW_HWNDPREV).ok().filter(|above| !topmost(*above));
            // Something in the background gets above the window in use only this way.
            let _ = SetWindowPos(w, Some(HWND_TOPMOST), 0, 0, 0, 0, place);
            let _ = SetWindowPos(w, Some(HWND_NOTOPMOST), 0, 0, 0, 0, place);
            // That alone does not make it look again at whether it is covered. Another window in use does.
            foreground(w);
            above.map(|above| Shown::Behind(w, above))
        })
        .collect()
}

/// Press the button of Discord that leaves the call.
fn hang_up(exe: &str) -> Result<bool> {
    unsafe {
        let a: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_ALL)?;
        if let Ok(a) = a.cast::<IUIAutomation2>() {
            let _ = a.SetConnectionTimeout(2000);
            // Its page has thousands of parts, and the first look at them takes a while.
            let _ = a.SetTransactionTimeout(5000);
        }
        let begun = Instant::now();
        let front = HWND(wins::foreground() as _);
        let mut shown: Option<Vec<Shown>> = None;
        while begun.elapsed() < Duration::from_secs(10) {
            if let Some(b) = way_out(&a, exe)? {
                let done = b.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke();
                if done.is_ok() && shown.as_ref().is_some_and(|s| !s.is_empty()) {
                    // Not before the page has dealt with it.
                    std::thread::sleep(Duration::from_millis(500));
                    shown.take().into_iter().flatten().for_each(Shown::back);
                    if IsWindow(Some(front)).as_bool() && !IsIconic(front).as_bool() {
                        foreground(front);
                    }
                }
                return done.map(|()| true);
            }
            // The first look only makes it put together what is on its page.
            if shown.is_none() && begun.elapsed() > Duration::from_millis(900) {
                shown = Some(show(exe));
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        Ok(false)
    }
}
