// Fixed, app-specific credential. Never enumerate or read any other credentials.
#[cfg(windows)]
mod native {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_NOT_FOUND};
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };
    const TARGET: &str = "fr.association.lataverne/native/isolated";
    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(Some(0)).collect()
    }

    pub fn validate(code: &str) -> Result<(), String> {
        if code.trim().is_empty() || code.len() > 256 || code.contains('\0') {
            return Err("Code du groupe invalide.".into());
        }
        Ok(())
    }
    fn write_at(target: &str, code: &str) -> Result<(), String> {
        validate(code)?;
        let mut target = wide(target);
        let mut username = wide("La Taverne");
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            CredentialBlobSize: code.len() as u32,
            CredentialBlob: code.as_ptr() as *mut u8,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: username.as_mut_ptr(),
            ..Default::default()
        };
        // Buffers remain valid for the duration of the synchronous Windows call.
        if unsafe { CredWriteW(&credential, 0) } == 0 {
            return Err("Windows n’a pas pu mémoriser le code du groupe.".into());
        }
        Ok(())
    }
    struct OwnedCredential(*mut CREDENTIALW);
    impl Drop for OwnedCredential {
        fn drop(&mut self) {
            unsafe { CredFree(self.0.cast()) };
        }
    }
    fn read_at(target: &str) -> Result<Option<String>, String> {
        let target = wide(target);
        let mut pointer = std::ptr::null_mut();
        if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut pointer) } == 0 {
            return if unsafe { GetLastError() } == ERROR_NOT_FOUND {
                Ok(None)
            } else {
                Err("Windows n’a pas pu lire le code mémorisé.".into())
            };
        }
        if pointer.is_null() {
            return Err("Code mémorisé illisible.".into());
        }
        let owned = OwnedCredential(pointer);
        let credential = unsafe { &*owned.0 };
        if credential.CredentialBlobSize == 0
            || credential.CredentialBlobSize > 256
            || credential.CredentialBlob.is_null()
        {
            return Err("Code mémorisé illisible.".into());
        }
        let bytes = unsafe {
            std::slice::from_raw_parts(
                credential.CredentialBlob,
                credential.CredentialBlobSize as usize,
            )
        };
        let code =
            std::str::from_utf8(bytes).map_err(|_| "Code mémorisé illisible.".to_string())?;
        validate(code)?;
        Ok(Some(code.to_owned()))
    }
    fn delete_at(target: &str) -> Result<(), String> {
        let target = wide(target);
        if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0
            && unsafe { GetLastError() } != ERROR_NOT_FOUND
        {
            return Err("Windows n’a pas pu oublier le code mémorisé.".into());
        }
        Ok(())
    }
    pub fn load() -> Result<Option<String>, String> {
        read_at(TARGET)
    }
    pub fn save(code: &str) -> Result<(), String> {
        write_at(TARGET, code.trim())
    }
    pub fn forget() -> Result<(), String> {
        delete_at(TARGET)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn rejects_invalid_codes() {
            assert!(validate("").is_err());
            assert!(validate("a\0b").is_err());
            assert!(validate(&"a".repeat(257)).is_err());
            assert!(validate("synthetic-test-code").is_ok());
        }
        #[test]
        #[ignore = "isolated Windows Credential Manager integration test"]
        fn isolated_credential_roundtrip() {
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let target = format!(
                "fr.association.lataverne/TEST-{}-{}",
                std::process::id(),
                nonce
            );
            struct Cleanup(String);
            impl Drop for Cleanup {
                fn drop(&mut self) {
                    let _ = delete_at(&self.0);
                }
            }
            let _cleanup = Cleanup(target.clone());
            assert!(read_at(&target).unwrap().is_none());
            write_at(&target, "synthetic-test-code").unwrap();
            assert!(read_at(&target).unwrap().as_deref() == Some("synthetic-test-code"));
            write_at(&target, "synthetic-updated-code").unwrap();
            assert!(read_at(&target).unwrap().as_deref() == Some("synthetic-updated-code"));
            delete_at(&target).unwrap();
            assert!(read_at(&target).unwrap().is_none());
            delete_at(&target).unwrap();
        }
    }
}

#[cfg(windows)]
pub use native::{forget, load, save};

#[cfg(not(windows))]
pub fn load() -> Result<Option<String>, String> {
    Ok(None)
}
#[cfg(not(windows))]
pub fn save(_: &str) -> Result<(), String> {
    Err("Connexion mémorisée disponible sous Windows uniquement.".into())
}
#[cfg(not(windows))]
pub fn forget() -> Result<(), String> {
    Ok(())
}
