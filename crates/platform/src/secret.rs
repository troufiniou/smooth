//! Keys to servers of the user's own. Windows keeps them, encrypted for this user, in its Credential Manager;
//! our own files can be read by anybody who gets a copy of them.
use windows::core::*;
use windows::Win32::Security::Credentials::*;

/// The key to qui.
pub const QUI: &str = "Smooth/qui";

pub fn save(name: &str, key: &str) -> Result<()> {
    let (mut target, mut user) = (wide(name), wide("API key"));
    let mut blob = key.as_bytes().to_vec();
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        UserName: PWSTR(user.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        // On this computer only: it does not roam with the account.
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: what the pointers lead to lives until the end of this function, and Windows copies it.
    unsafe { CredWriteW(&c, 0) }
}
pub fn load(name: &str) -> Option<String> {
    let mut c: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: on success Windows gives one credential, whole, which is ours to free.
    unsafe {
        CredReadW(&HSTRING::from(name), CRED_TYPE_GENERIC, None, &mut c).ok()?;
        let (at, n) = ((*c).CredentialBlob, (*c).CredentialBlobSize as usize);
        let key = if at.is_null() { vec![] } else { std::slice::from_raw_parts(at, n).to_vec() };
        CredFree(c as _);
        String::from_utf8(key).ok().filter(|k| !k.is_empty())
    }
}
pub fn forget(name: &str) {
    unsafe {
        let _ = CredDeleteW(&HSTRING::from(name), CRED_TYPE_GENERIC, None);
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kept_and_forgotten() {
        let name = format!("Smooth/test-{}", std::process::id());
        assert_eq!(load(&name), None);
        save(&name, "abc").unwrap();
        save(&name, "def").unwrap();
        assert_eq!(load(&name).as_deref(), Some("def"));
        forget(&name);
        assert_eq!(load(&name), None);
    }
}
