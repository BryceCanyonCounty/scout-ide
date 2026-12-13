//! Cloud model API keys, kept in Windows Credential Manager.
//!
//! Windows encrypts each saved credential with DPAPI (AES-256), using a key derived from the
//! user's Windows sign-in, so only this Windows account on this computer can read it. A key is
//! never written in plain text to Scout's files, settings, logs or git.
//!
//! Credential Manager refuses new entries once it holds too much (game launchers can leave
//! hundreds of sign-in tokens there; Windows then answers "not enough memory"). The key is
//! then sealed with the same DPAPI protection and kept in a file under
//! `%LOCALAPPDATA%\scout-ide\keys`, which only this Windows account on this computer can open. AES-256 keeps its strength
//! against quantum computers (Grover's search only halves it, to 128-bit); the quantum risk is
//! to public-key cryptography, which plays no part in keeping a secret at rest.
//!
//! The backend reads a saved key only when it calls that provider, so after the user saves it the
//! key never goes back into the web page.

use anyhow::{bail, Result};

/// Providers that can have a saved key, as the settings page names them.
pub const PROVIDERS: [&str; 5] = ["anthropic", "openai", "openrouter", "gemini", "custom"];

/// Windows takes at most 2,560 bytes in one saved credential.
const MAX_KEY_BYTES: usize = 2560;

fn check_provider(provider: &str) -> Result<()> {
    if !PROVIDERS.contains(&provider) {
        bail!("Unknown provider: {}", provider.chars().take(32).collect::<String>());
    }
    Ok(())
}

fn check_key(key: &str) -> Result<()> {
    if key.is_empty() {
        bail!("The key is empty.");
    }
    if key.len() > MAX_KEY_BYTES {
        bail!("That key is too long to be an API key.");
    }
    if key.chars().any(|c| c.is_whitespace() || c.is_control()) {
        bail!("API keys have no spaces or line breaks. Copy the key again.");
    }
    Ok(())
}

fn target(provider: &str) -> String {
    format!("Scout IDE/api-key/{provider}")
}

/// Saves (or replaces) the key for `provider`.
pub fn save(provider: &str, key: &str) -> Result<()> {
    check_provider(provider)?;
    let key = key.trim();
    check_key(key)?;
    store::write(&target(provider), key)
}

/// The saved key for `provider`, if there is one.
pub fn load(provider: &str) -> Option<String> {
    check_provider(provider).ok()?;
    store::read(&target(provider)).filter(|k| check_key(k).is_ok())
}

/// Removes the saved key for `provider`. Removing a key that is not there is fine.
pub fn forget(provider: &str) -> Result<()> {
    check_provider(provider)?;
    store::delete(&target(provider))
}

/// Which providers have a saved key. Never the keys themselves.
pub fn saved_providers() -> Vec<String> {
    PROVIDERS
        .iter()
        .filter(|p| store::read(&target(p)).is_some())
        .map(|p| p.to_string())
        .collect()
}

/// The key to call `provider` with: the one the caller sent, or else the saved one.
pub fn key_for(provider: &str, sent: Option<String>) -> Option<String> {
    sent.filter(|k| !k.trim().is_empty()).or_else(|| load(provider))
}

#[cfg(windows)]
pub(crate) mod store {
    use anyhow::{bail, Context, Result};
    use std::path::PathBuf;
    use std::ptr;
    use windows_sys::Win32::Foundation::{GetLastError, LocalFree, ERROR_NOT_FOUND};
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    /// Mixed into every sealed file, so a plain DPAPI call without it cannot open the file. It is
    /// not a secret (it is in the app itself), so a program that runs as this user and knows it
    /// still could: DPAPI keeps the key from other Windows accounts and other computers.
    const ENTROPY: &[u8] = b"Scout IDE saved API key v1";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn write(target: &str, secret: &str) -> Result<()> {
        match cred_write(target, secret) {
            Ok(()) => {
                // A key saved before Credential Manager had room again must not linger.
                if let Some(path) = sealed_path(target) {
                    let _ = std::fs::remove_file(path);
                }
                Ok(())
            }
            Err(cred_err) => {
                // Credential Manager is full or unavailable: seal the key in a file instead,
                // and drop any older copy there so it cannot shadow the new one.
                let _ = cred_delete(target);
                sealed_write(target, secret)
                    .with_context(|| format!("{cred_err} Saving it to an encrypted file did not work either"))
            }
        }
    }

    pub fn read(target: &str) -> Option<String> {
        cred_read(target).or_else(|| sealed_read(target))
    }

    pub fn delete(target: &str) -> Result<()> {
        if let Some(path) = sealed_path(target) {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => bail!("Could not remove the saved key file ({e})."),
            }
        }
        cred_delete(target)
    }

    fn cred_write(target: &str, secret: &str) -> Result<()> {
        let mut name = wide(target);
        let mut user = wide("Scout IDE");
        let mut blob = secret.as_bytes().to_vec();
        let cred = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            Comment: ptr::null_mut(),
            LastWritten: unsafe { std::mem::zeroed() },
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            // This computer only: it never roams to other computers with the Windows profile.
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: ptr::null_mut(),
            TargetAlias: ptr::null_mut(),
            UserName: user.as_mut_ptr(),
        };
        // SAFETY: every pointer in `cred` points into a buffer that lives until after the call.
        let ok = unsafe { CredWriteW(&cred, 0) };
        blob.iter_mut().for_each(|b| *b = 0);
        if ok == 0 {
            bail!("Windows Credential Manager could not save the key (error {}).", unsafe { GetLastError() });
        }
        Ok(())
    }

    fn cred_read(target: &str) -> Option<String> {
        let name = wide(target);
        let mut found: *mut CREDENTIALW = ptr::null_mut();
        // SAFETY: `name` is NUL-terminated; on success Windows hands back memory freed below.
        let ok = unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) };
        if ok == 0 || found.is_null() {
            return None;
        }
        // SAFETY: `found` came from a successful CredReadW and is freed exactly once.
        unsafe {
            let cred = &*found;
            let bytes = if cred.CredentialBlob.is_null() {
                &[][..]
            } else {
                std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize)
            };
            let text = String::from_utf8(bytes.to_vec()).ok();
            CredFree(found as *const _);
            text
        }
    }

    fn cred_delete(target: &str) -> Result<()> {
        let name = wide(target);
        // SAFETY: `name` is NUL-terminated and lives for the call.
        let ok = unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err != ERROR_NOT_FOUND {
                bail!("Windows could not remove the key (error {err}).");
            }
        }
        Ok(())
    }

    /// `%LOCALAPPDATA%\scout-ide\keys\Scout_IDE_api-key_openrouter.sealed`
    fn sealed_path(target: &str) -> Option<PathBuf> {
        let base = std::env::var_os("LOCALAPPDATA")?;
        let name: String = target
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
            .collect();
        Some(PathBuf::from(base).join("scout-ide").join("keys").join(format!("{name}.sealed")))
    }

    fn sealed_write(target: &str, secret: &str) -> Result<()> {
        let path = sealed_path(target).context("Windows did not say where app data goes")?;
        let sealed = seal(secret.as_bytes())?;
        let dir = path.parent().context("no folder for the key file")?;
        std::fs::create_dir_all(dir)?;
        // Write beside it, then swap in, so a crash never leaves half a key.
        let temp = path.with_extension("sealed.tmp");
        std::fs::write(&temp, &sealed)?;
        std::fs::rename(&temp, &path)?;
        Ok(())
    }

    fn sealed_read(target: &str) -> Option<String> {
        let sealed = std::fs::read(sealed_path(target)?).ok()?;
        let mut plain = unseal(&sealed)?;
        let text = String::from_utf8(plain.clone()).ok();
        plain.iter_mut().for_each(|b| *b = 0);
        text
    }

    fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as *mut u8 }
    }

    /// Takes the bytes Windows allocated for a DPAPI result and frees them.
    fn take(out: CRYPT_INTEGER_BLOB, wipe: bool) -> Vec<u8> {
        if out.pbData.is_null() {
            return Vec::new();
        }
        // SAFETY: on success DPAPI hands back `cbData` bytes at `pbData`, allocated with
        // LocalAlloc; they are copied, optionally wiped, and freed exactly once.
        unsafe {
            let bytes = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
            let copy = bytes.to_vec();
            if wipe {
                bytes.iter_mut().for_each(|b| *b = 0);
            }
            LocalFree(out.pbData as _);
            copy
        }
    }

    /// DPAPI-encrypts `plain` for this Windows account on this computer.
    pub(crate) fn seal(plain: &[u8]) -> Result<Vec<u8>> {
        let (input, entropy) = (blob(plain), blob(ENTROPY));
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: ptr::null_mut() };
        // SAFETY: the input blobs point at live slices; Windows only reads them.
        let ok = unsafe {
            CryptProtectData(&input, ptr::null(), &entropy, ptr::null(), ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        };
        if ok == 0 {
            bail!("Windows could not encrypt the key (error {}).", unsafe { GetLastError() });
        }
        Ok(take(out, false))
    }

    pub(crate) fn unseal(sealed: &[u8]) -> Option<Vec<u8>> {
        let (input, entropy) = (blob(sealed), blob(ENTROPY));
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: ptr::null_mut() };
        // SAFETY: as in `seal`.
        let ok = unsafe {
            CryptUnprotectData(&input, ptr::null_mut(), &entropy, ptr::null(), ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        };
        (ok != 0).then(|| take(out, true))
    }

    #[cfg(test)]
    pub(super) fn sealed_only_write(target: &str, secret: &str) -> Result<()> {
        sealed_write(target, secret)
    }
}

#[cfg(not(windows))]
mod store {
    use anyhow::{bail, Result};

    pub fn write(_target: &str, _secret: &str) -> Result<()> {
        bail!("Saving keys is only available on Windows for now.")
    }

    pub fn read(_target: &str) -> Option<String> {
        None
    }

    pub fn delete(_target: &str) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_what_is_not_a_key_or_a_provider() {
        assert!(save("not-a-provider", "sk-123").is_err());
        assert!(save("openai", "").is_err());
        assert!(save("openai", "sk 123").is_err());
        assert!(save("openai", "sk-1\n23").is_err());
        assert!(save("openai", &"x".repeat(MAX_KEY_BYTES + 1)).is_err());
        assert!(load("../../etc").is_none());
    }

    #[test]
    fn a_key_the_caller_sends_wins_over_the_saved_one() {
        assert_eq!(key_for("not-a-provider", Some("typed".into())).as_deref(), Some("typed"));
        assert_eq!(key_for("not-a-provider", Some("  ".into())), None);
        assert_eq!(key_for("not-a-provider", None), None);
    }

    #[cfg(windows)]
    #[test]
    fn saves_reads_and_forgets_in_credential_manager() {
        let t = format!("Scout IDE/test/{}", std::process::id());
        store::write(&t, "sk-test-123").unwrap();
        assert_eq!(store::read(&t).as_deref(), Some("sk-test-123"));
        store::write(&t, "sk-test-456").unwrap();
        assert_eq!(store::read(&t).as_deref(), Some("sk-test-456"));
        store::delete(&t).unwrap();
        assert_eq!(store::read(&t), None);
        // Removing it again is not an error.
        store::delete(&t).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_sealed_key_is_unreadable_on_disk_and_only_this_app_opens_it() {
        let sealed = store::seal(b"sk-or-secret-value").unwrap();
        assert!(!sealed.windows(6).any(|w| w == b"secret"), "the key must not be stored in plain text");
        assert_eq!(store::unseal(&sealed).as_deref(), Some(&b"sk-or-secret-value"[..]));
        let mut tampered = sealed.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xff;
        assert_eq!(store::unseal(&tampered), None);
    }

    #[cfg(windows)]
    #[test]
    fn a_key_in_the_sealed_file_is_found_and_forgotten() {
        let t = format!("Scout IDE/test-sealed/{}", std::process::id());
        store::sealed_only_write(&t, "sk-sealed-1").unwrap();
        assert_eq!(store::read(&t).as_deref(), Some("sk-sealed-1"));
        store::delete(&t).unwrap();
        assert_eq!(store::read(&t), None);
    }
}
