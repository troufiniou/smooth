//! The walls around the process of an extension: an app container without a single right, a job that ends it together with us,
//! and two pipes. It cannot open files of the user, reach the network, draw, or start anything.
use crate::util;
use smooth_core::ext::said::LONGEST;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Isolation::*;
use windows::Win32::Security::{FreeSid, PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::*;

/// The engine itself stops at half of this.
const MEMORY: usize = 64 << 20;
/// From `winnt.h`: no window or drawing calls, no code made while running, and no old hooks that load a library into it.
const NO_WIN32K: u64 = 1 << 28;
const NO_EXTENSION_POINTS: u64 = 1 << 32;
const NO_DYNAMIC_CODE: u64 = 1 << 36;
/// What it may say in a second before it has to wait. Alone on a pipe it could keep us busy.
const LINES: u32 = 240;
const BYTES: usize = 8 << 20;

pub enum Heard {
    Line(String),
    /// It is gone, with this exit code.
    Ended(u32),
}

pub struct Jail {
    to: SyncSender<String>,
    process: OwnedHandle,
    /// Closing it ends the process.
    _job: OwnedHandle,
}
impl Jail {
    /// `hear` is called on a thread of its own.
    pub fn new(exe: &Path, name: &str, hear: impl Fn(Heard) + Send + 'static) -> Result<Jail> {
        let (process, job, out, mut to) = unsafe { spawn(exe, name)? };
        let (tx, lines) = sync_channel::<String>(256);
        util::thread("ext-write", move || {
            for l in lines {
                if to.write_all(l.as_bytes()).is_err() {
                    break;
                }
            }
        });
        let watched = process.try_clone().map_err(|_| Error::from_thread())?;
        util::thread("ext-read", move || {
            read(out, &hear);
            let mut code = 0;
            unsafe {
                let h = HANDLE(watched.as_raw_handle());
                // It said too much in one go, or closed its end and stayed.
                if WaitForSingleObject(h, 500) != WAIT_OBJECT_0 {
                    let _ = TerminateProcess(h, 1);
                    WaitForSingleObject(h, 2000);
                }
                let _ = GetExitCodeProcess(h, &mut code);
            }
            hear(Heard::Ended(code));
        });
        Ok(Jail { to: tx, process, _job: job })
    }
    /// A line for it. `false`: it has not listened for so long that no more fits.
    pub fn say(&self, line: String) -> bool {
        self.to.try_send(line).is_ok()
    }
    /// How long it has worked so far, and how much memory it has for itself.
    pub fn costs(&self) -> (Duration, usize) {
        use windows::Win32::System::ProcessStatus::*;
        let h = HANDLE(self.process.as_raw_handle());
        let (mut made, mut ended, mut kernel, mut user) = Default::default();
        let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
        unsafe {
            let _ = GetProcessTimes(h, &mut made, &mut ended, &mut kernel, &mut user);
            let _ = GetProcessMemoryInfo(h, &mut m as *mut _ as _, size_of_val(&m) as u32);
        }
        let ticks = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) * 100;
        (Duration::from_nanos(ticks(kernel) + ticks(user)), m.PrivateUsage)
    }
}

fn read(out: File, hear: &dyn Fn(Heard)) {
    let mut out = BufReader::with_capacity(1 << 16, out);
    let (mut since, mut lines, mut bytes) = (Instant::now(), 0, 0);
    loop {
        let mut line = vec![];
        match out.by_ref().take(LONGEST as u64 + 1).read_until(b'\n', &mut line) {
            Ok(1..) if line.ends_with(b"\n") => {}
            _ => return,
        }
        (lines, bytes) = (lines + 1, bytes + line.len());
        hear(Heard::Line(String::from_utf8_lossy(&line).trim_end().to_string()));
        if since.elapsed() >= Duration::from_secs(1) {
            (since, lines, bytes) = (Instant::now(), 0, 0);
        } else if lines >= LINES || bytes >= BYTES {
            // The pipe fills up, and then it stands still until we go on.
            std::thread::sleep(Duration::from_secs(1).saturating_sub(since.elapsed()));
        }
    }
}

/// The name Windows knows a container by; it may have 64 letters.
fn container(name: &str) -> HSTRING {
    HSTRING::from(format!("Smooth.Extension.{}", &util::sha256(name.as_bytes())[..32]))
}
/// Take away what Windows keeps for a container. For an extension that is removed.
pub fn forget(name: &str) {
    unsafe {
        let _ = DeleteAppContainerProfile(&container(name));
    }
}

/// Let every container read and run this file.
unsafe fn lend(exe: &HSTRING) -> bool {
    use windows::Win32::Security::Authorization::*;
    use windows::Win32::Security::*;
    use windows::Win32::Storage::FileSystem::{FILE_GENERIC_EXECUTE, FILE_GENERIC_READ};
    let Ok(all) = sid_of(w!("S-1-15-2-1")) else { return false };
    let (mut old, mut sd, mut new) = (std::ptr::null_mut(), PSECURITY_DESCRIPTOR::default(), std::ptr::null_mut());
    if GetNamedSecurityInfoW(exe, SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, None, None, Some(&mut old), None, &mut sd).is_err() {
        return false;
    }
    let who = TRUSTEE_W { TrusteeForm: TRUSTEE_IS_SID, ptstrName: PWSTR(all.0 as _), ..Default::default() };
    let entry = EXPLICIT_ACCESS_W { grfAccessPermissions: (FILE_GENERIC_READ | FILE_GENERIC_EXECUTE).0, grfAccessMode: GRANT_ACCESS, grfInheritance: NO_INHERITANCE, Trustee: who };
    let done = SetEntriesInAclW(Some(&[entry]), Some(old), &mut new).is_ok() && SetNamedSecurityInfoW(exe, SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, None, None, Some(new), None).is_ok();
    for p in [sd.0, new as _, all.0] {
        LocalFree(Some(HLOCAL(p)));
    }
    done
}
unsafe fn sid_of(text: PCWSTR) -> Result<PSID> {
    let mut s = PSID::default();
    windows::Win32::Security::Authorization::ConvertStringSidToSidW(text, &mut s)?;
    Ok(s)
}

struct Sid(PSID);
impl Drop for Sid {
    fn drop(&mut self) {
        unsafe {
            FreeSid(self.0);
        }
    }
}
/// What the process gets besides its name.
struct Attributes {
    list: LPPROC_THREAD_ATTRIBUTE_LIST,
    _room: Vec<u64>,
}
impl Attributes {
    unsafe fn new(n: u32) -> Result<Attributes> {
        let mut size = 0;
        let _ = InitializeProcThreadAttributeList(None, n, None, &mut size);
        let mut room = vec![0u64; size.div_ceil(8)];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(room.as_mut_ptr() as _);
        InitializeProcThreadAttributeList(Some(list), n, None, &mut size)?;
        Ok(Attributes { list, _room: room })
    }
    /// `value` has to live as long as the list.
    unsafe fn add<T: ?Sized>(&self, what: u32, value: &T) -> Result<()> {
        UpdateProcThreadAttribute(self.list, 0, what as usize, Some(value as *const T as _), size_of_val(value), None, None)
    }
}
impl Drop for Attributes {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.list) }
    }
}
/// Our end, and the one for the other process.
unsafe fn pipe(they_read: bool) -> Result<(OwnedHandle, OwnedHandle)> {
    let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, bInheritHandle: true.into(), ..Default::default() };
    let (mut r, mut w) = Default::default();
    CreatePipe(&mut r, &mut w, Some(&sa), 1 << 16)?;
    let (ours, theirs) = if they_read { (w, r) } else { (r, w) };
    SetHandleInformation(ours, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0))?;
    Ok((OwnedHandle::from_raw_handle(ours.0), OwnedHandle::from_raw_handle(theirs.0)))
}

unsafe fn spawn(exe: &Path, name: &str) -> Result<(OwnedHandle, OwnedHandle, File, File)> {
    let name = container(name);
    // Windows gets confused when a container is made and asked for at the same time.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    // It is there from the last time, mostly.
    let sid = CreateAppContainerProfile(&name, &name, w!("An extension of Smooth"), None).or_else(|_| DeriveAppContainerSidFromAppContainerName(&name))?;
    let sid = Sid(sid);
    let (to, their_in) = pipe(true)?;
    let (out, their_out) = pipe(false)?;
    let handles = [HANDLE(their_in.as_raw_handle()), HANDLE(their_out.as_raw_handle())];
    let rights = SECURITY_CAPABILITIES { AppContainerSid: sid.0, ..Default::default() };
    let (no_children, walls) = (1u32, NO_WIN32K | NO_EXTENSION_POINTS | NO_DYNAMIC_CODE);
    let list = Attributes::new(4)?;
    list.add(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &handles)?;
    list.add(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &rights)?;
    list.add(PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, &no_children)?;
    list.add(PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY, &walls)?;
    let mut si = STARTUPINFOEXW { lpAttributeList: list.list, ..Default::default() };
    si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    (si.StartupInfo.hStdInput, si.StartupInfo.hStdOutput) = (handles[0], handles[1]);

    // Without the environment of the user: people keep passwords there. Windows only insists on the one place that it then
    // replaces by the folder of the container.
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let local = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| system.clone());
    let env: Vec<u16> = format!("LOCALAPPDATA={local}\0SystemRoot={system}\0\0").encode_utf16().collect();
    let mut line: Vec<u16> = format!("\"{}\"\0", exe.display()).encode_utf16().collect();
    let flags = EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT;
    let mut pi = PROCESS_INFORMATION::default();
    let (exe, system) = (HSTRING::from(exe), HSTRING::from(system));
    let mut go = || CreateProcessW(&exe, Some(PWSTR(line.as_mut_ptr())), None, None, true, flags, Some(env.as_ptr() as _), &system, &si.StartupInfo, &mut pi);
    // In a folder of the user even the program itself is something that a container may not read.
    go().or_else(|e| if e.code() == ERROR_ACCESS_DENIED.to_hresult() && lend(&exe) { go() } else { Err(e) })?;
    let (process, thread) = (OwnedHandle::from_raw_handle(pi.hProcess.0), OwnedHandle::from_raw_handle(pi.hThread.0));

    let confine = || -> Result<OwnedHandle> {
        let job = OwnedHandle::from_raw_handle(CreateJobObjectW(None, None)?.0);
        let mut l = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        l.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        l.BasicLimitInformation.ActiveProcessLimit = 1;
        l.ProcessMemoryLimit = MEMORY;
        let h = HANDLE(job.as_raw_handle());
        SetInformationJobObject(h, JobObjectExtendedLimitInformation, &l as *const _ as _, size_of_val(&l) as u32)?;
        AssignProcessToJobObject(h, pi.hProcess)?;
        Ok(job)
    };
    let job = confine().inspect_err(|_| {
        let _ = TerminateProcess(pi.hProcess, 1);
    })?;
    ResumeThread(HANDLE(thread.as_raw_handle()));
    Ok((process, job, File::from(out), File::from(to)))
}
