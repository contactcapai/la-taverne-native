//! The signed client carries its own helper, so moving only the client cannot
//! permanently break updates. No extra executable is downloaded from the network.
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

const HELPER: &[u8] = include_bytes!("../assets/update-helper/taverne-update-helper.exe");
const HELPER_NAME: &str = "taverne-update-helper.exe";

pub fn ensure(client: &Path) -> Result<PathBuf, String> {
    if client.file_name().and_then(|name| name.to_str()) != Some("la-taverne-native.exe")
        || !client.is_file()
    {
        return Err(
            "Sélectionnez le programme la-taverne-native.exe de votre installation.".into(),
        );
    }
    let directory = client.parent().ok_or("Dossier du client introuvable")?;
    let helper = directory.join(HELPER_NAME);
    match fs::symlink_metadata(&helper) {
        Ok(metadata) => {
            if !metadata.file_type().is_file() {
                return Err(
                    "Le chemin de l'assistant est occupé par un dossier ou un lien.".into(),
                );
            }
            if metadata.len() == HELPER.len() as u64 {
                let mut bytes = Vec::with_capacity(HELPER.len());
                fs::File::open(&helper)
                    .and_then(|file| file.take(HELPER.len() as u64 + 1).read_to_end(&mut bytes))
                    .map_err(|error| format!("Lecture de l'assistant impossible : {error}"))?;
                if bytes == HELPER {
                    return Ok(helper);
                }
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("Accès à l'assistant impossible : {error}")),
    }

    // Write next to the client and rename only once every embedded byte is saved.
    // Failure leaves the existing helper and the client untouched.
    let temporary = directory.join(format!(".taverne-helper-{}.pending", uuid::Uuid::new_v4()));
    let result = (|| -> std::io::Result<()> {
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        output.write_all(HELPER)?;
        output.sync_all()?;
        drop(output);
        fs::rename(&temporary, &helper)
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&temporary);
        return Err(format!(
            "Impossible de préparer l'assistant dans {} : {error}. Vérifiez que ce dossier est accessible en écriture et que l'antivirus n'a pas bloqué le fichier, puis réessayez.",
            directory.display()
        ));
    }
    Ok(helper)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Installation(PathBuf);
    impl Installation {
        fn new() -> Self {
            let root =
                std::env::temp_dir().join(format!("taverne-helper-test-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(&root).unwrap();
            fs::write(root.join("la-taverne-native.exe"), b"unchanged client").unwrap();
            fs::write(root.join("client.json"), b"unchanged profile").unwrap();
            Self(root)
        }
        fn client(&self) -> PathBuf {
            self.0.join("la-taverne-native.exe")
        }
    }
    impl Drop for Installation {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn restores_missing_helper_without_changing_client_or_profile() {
        let installation = Installation::new();
        let helper = ensure(&installation.client()).unwrap();
        assert_eq!(fs::read(helper).unwrap(), HELPER);
        assert_eq!(
            fs::read(installation.client()).unwrap(),
            b"unchanged client"
        );
        assert_eq!(
            fs::read(installation.0.join("client.json")).unwrap(),
            b"unchanged profile"
        );
        assert!(HELPER.starts_with(b"MZ"));
    }

    #[test]
    fn repairs_corrupt_helper_but_preserves_matching_helper() {
        let installation = Installation::new();
        let helper = installation.0.join(HELPER_NAME);
        let mut corrupted = HELPER.to_vec();
        corrupted[0] ^= 1;
        fs::write(&helper, corrupted).unwrap();
        ensure(&installation.client()).unwrap();
        assert_eq!(fs::read(&helper).unwrap(), HELPER);
        let modified = fs::metadata(&helper).unwrap().modified().unwrap();
        ensure(&installation.client()).unwrap();
        assert_eq!(fs::metadata(&helper).unwrap().modified().unwrap(), modified);
    }

    #[test]
    fn refuses_invalid_client_and_occupied_helper_path() {
        let installation = Installation::new();
        assert!(ensure(&installation.0.join("missing.exe")).is_err());
        let helper = installation.0.join(HELPER_NAME);
        fs::create_dir(&helper).unwrap();
        assert!(ensure(&installation.client()).is_err());
        assert!(helper.is_dir());
        assert_eq!(
            fs::read(installation.client()).unwrap(),
            b"unchanged client"
        );
    }

    #[cfg(windows)]
    #[test]
    fn locked_helper_failure_preserves_existing_files_and_cleans_temporary() {
        use std::os::windows::fs::OpenOptionsExt;
        let installation = Installation::new();
        let helper = installation.0.join(HELPER_NAME);
        fs::write(&helper, b"old helper").unwrap();
        let locked = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&helper)
            .unwrap();
        assert!(ensure(&installation.client()).is_err());
        assert_eq!(fs::read(&helper).unwrap(), b"old helper");
        assert_eq!(fs::read_dir(&installation.0).unwrap().count(), 3);
        drop(locked);
        ensure(&installation.client()).unwrap();
    }
}
