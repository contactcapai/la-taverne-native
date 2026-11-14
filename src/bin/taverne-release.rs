//! Offline native release preparation. No networking, deployment or certificate installation.
#[allow(dead_code)]
#[path = "../updater.rs"]
mod updater;
use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    process::ExitCode,
};
const LIMIT: u64 = 256 * 1024 * 1024;
const MANIFEST_LIMIT: usize = 32768;
const TARGET: &str = "windows-x86_64";
const USAGE:&str="Utilisation :\n  taverne-release keygen PRIVATE_PATH PUBLIC_PATH\n  taverne-release manifest PRIVATE_PATH EXE_PATH HTTPS_URL VERSION NOTES_PATH OUTPUT_JSON\nPréparation locale uniquement ; aucun envoi ni déploiement.";
fn main() -> ExitCode {
    match run(&std::env::args_os().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
fn run(args: &[OsString]) -> Result<(), String> {
    match args.first().and_then(|s| s.to_str()) {
        Some("keygen") if args.len() == 3 => {
            keygen(Path::new(&args[1]), Path::new(&args[2]))?;
            println!("Clés créées dans les fichiers demandés.");
            Ok(())
        }
        Some("manifest") if args.len() == 7 => {
            let url = args[3].to_str().ok_or("Adresse HTTPS invalide")?;
            let version = args[4].to_str().ok_or("Version invalide")?;
            manifest(
                Path::new(&args[1]),
                Path::new(&args[2]),
                url,
                version,
                Path::new(&args[5]),
                Path::new(&args[6]),
            )?;
            println!("Manifeste signé préparé localement.");
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}
fn create_new(path: &Path, private: bool) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(if private { 0o600 } else { 0o644 });
    }
    #[cfg(not(unix))]
    let _ = private;
    options
        .open(path)
        .map_err(|e| format!("Création impossible de {} : {e}", path.display()))
}
fn keygen(private_path: &Path, public_path: &Path) -> Result<(), String> {
    if private_path == public_path {
        return Err("Les fichiers privé et public doivent être distincts".into());
    }
    let mut private = create_new(private_path, true)?;
    let mut public = match create_new(public_path, false) {
        Ok(f) => f,
        Err(e) => {
            drop(private);
            let _ = fs::remove_file(private_path);
            return Err(e);
        }
    };
    let result = (|| {
        let mut seed = [0u8; 32];
        getrandom::getrandom(&mut seed).map_err(|_| "Générateur aléatoire système indisponible")?;
        let key = SigningKey::from_bytes(&seed);
        let private_text = STANDARD.encode(seed);
        seed.fill(0);
        private
            .write_all(private_text.as_bytes())
            .and_then(|_| private.write_all(b"\n"))
            .map_err(|_| "Écriture du fichier privé impossible")?;
        public
            .write_all(STANDARD.encode(key.verifying_key().to_bytes()).as_bytes())
            .and_then(|_| public.write_all(b"\n"))
            .map_err(|_| "Écriture du fichier public impossible")?;
        private
            .sync_all()
            .map_err(|_| "Conservation du fichier privé impossible")?;
        public
            .sync_all()
            .map_err(|_| "Conservation du fichier public impossible")?;
        Ok(())
    })();
    drop(private);
    drop(public);
    if result.is_err() {
        let _ = fs::remove_file(private_path);
        let _ = fs::remove_file(public_path);
    }
    result
}
fn read_text(path: &Path, limit: u64, description: &str) -> Result<String, String> {
    let mut file = File::open(path).map_err(|_| format!("{description} indisponible"))?;
    let mut text = String::new();
    Read::by_ref(&mut file)
        .take(limit + 1)
        .read_to_string(&mut text)
        .map_err(|_| format!("{description} illisible (UTF-8 requis)"))?;
    if text.len() as u64 > limit {
        return Err(format!("{description} trop volumineux"));
    }
    Ok(text)
}
fn https(value: &str) -> Result<String, String> {
    let url = reqwest::Url::parse(value).map_err(|_| "Adresse de téléchargement invalide")?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err("Adresse HTTPS sans identifiants ni fragment requise".into());
    }
    Ok(url.to_string())
}
fn executable_digest(path: &Path) -> Result<(u64, String), String> {
    let mut file = File::open(path).map_err(|_| "Exécutable indisponible")?;
    let initial = file.metadata().map_err(|_| "Exécutable illisible")?;
    if !initial.is_file() || initial.len() == 0 || initial.len() > LIMIT {
        return Err("Exécutable vide ou supérieur à 256 Mio".into());
    }
    let mut size = 0u64;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let n = file
            .read(&mut buffer)
            .map_err(|_| "Lecture de l'exécutable interrompue")?;
        if n == 0 {
            break;
        }
        size += n as u64;
        if size > LIMIT {
            return Err("Exécutable supérieur à 256 Mio".into());
        }
        hash.update(&buffer[..n]);
    }
    let final_info = file.metadata().map_err(|_| "Exécutable illisible")?;
    if size != initial.len()
        || final_info.len() != initial.len()
        || initial.modified().ok() != final_info.modified().ok()
    {
        return Err("Exécutable modifié pendant sa préparation".into());
    }
    Ok((size, format!("{:x}", hash.finalize())))
}
fn manifest(
    private_path: &Path,
    exe_path: &Path,
    url: &str,
    version: &str,
    notes_path: &Path,
    output: &Path,
) -> Result<(), String> {
    let url = https(url)?;
    let version = semver::Version::parse(version)
        .map_err(|_| "Version SemVer invalide")?
        .to_string();
    let notes = read_text(notes_path, 12000, "Notes de version")?;
    let key_text = read_text(private_path, 1024, "Fichier privé")?;
    let seed = STANDARD
        .decode(key_text.trim())
        .map_err(|_| "Fichier privé Base64 invalide")?;
    let mut seed: [u8; 32] = seed
        .try_into()
        .map_err(|_| "Le fichier privé doit contenir une graine de 32 octets")?;
    let key = SigningKey::from_bytes(&seed);
    seed.fill(0);
    let (size, sha256) = executable_digest(exe_path)?;
    let release = updater::Release {
        version,
        target: TARGET.into(),
        url,
        sha256,
        size,
        notes,
    };
    let payload =
        serde_json::to_string(&release).map_err(|_| "Préparation du manifeste impossible")?;
    if payload.len() > MANIFEST_LIMIT {
        return Err("Manifeste trop volumineux".into());
    }
    let signed = updater::SignedManifest {
        signature: STANDARD.encode(key.sign(payload.as_bytes()).to_bytes()),
        payload,
    };
    let mut bytes =
        serde_json::to_vec_pretty(&signed).map_err(|_| "Préparation du manifeste impossible")?;
    bytes.push(b'\n');
    if bytes.len() > MANIFEST_LIMIT {
        return Err("Manifeste signé trop volumineux".into());
    }
    let mut file = create_new(output, false)?;
    let result = file.write_all(&bytes).and_then(|_| file.sync_all());
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(output);
        return Err("Écriture du manifeste impossible".into());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir()
                .join(format!("taverne-release-fixture-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn path(&self, name: &str) -> std::path::PathBuf {
            self.0.join(name)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            if let (Ok(target), Ok(root)) =
                (self.0.canonicalize(), std::env::temp_dir().canonicalize())
            {
                if target.parent() == Some(root.as_path())
                    && target.file_name().is_some_and(|n| {
                        n.to_string_lossy().starts_with("taverne-release-fixture-")
                    })
                {
                    let _ = fs::remove_dir_all(target);
                }
            }
        }
    }
    #[test]
    fn keygen_signs_exact_payload_and_updater_accepts_it() {
        let fixture = Fixture::new();
        let private = fixture.path("private.seed");
        let public = fixture.path("public.txt");
        keygen(&private, &public).unwrap();
        let private_bytes = STANDARD
            .decode(fs::read_to_string(&private).unwrap().trim())
            .unwrap();
        assert_eq!(private_bytes.len(), 32);
        let key = SigningKey::from_bytes(private_bytes.as_slice().try_into().unwrap());
        assert_eq!(
            STANDARD.encode(key.verifying_key().to_bytes()),
            fs::read_to_string(&public).unwrap().trim()
        );
        let exe = fixture.path("native.exe");
        fs::write(&exe, b"MZnative-fixture").unwrap();
        let notes = fixture.path("notes.txt");
        fs::write(&notes, "Essai local\nVoix et stéréo — \"natif\".").unwrap();
        let output = fixture.path("native.json");
        manifest(
            &private,
            &exe,
            "https://updates.example.invalid/native.exe",
            "0.2.1",
            &notes,
            &output,
        )
        .unwrap();
        let signed: updater::SignedManifest =
            serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
        let config = updater::UpdateConfig {
            manifest_url: "https://updates.example.invalid/native.json".into(),
            public_key_base64: fs::read_to_string(&public).unwrap().trim().into(),
            current_version: "0.2.0".into(),
            target: TARGET.into(),
        };
        let verified = updater::verify_manifest(&config, &signed).unwrap().unwrap();
        assert_eq!(
            verified.release().notes,
            "Essai local\nVoix et stéréo — \"natif\"."
        );
        updater::verify_download(verified.release(), b"MZnative-fixture").unwrap();
        assert!(updater::verify_download(verified.release(), b"MZtamper").is_err());
        let mut tampered = signed;
        tampered.payload = tampered.payload.replace("0.2.1", "9.0.0");
        assert!(updater::verify_manifest(&config, &tampered).is_err());
    }
    #[test]
    fn never_clobbers_existing_private_public_or_manifest() {
        let f = Fixture::new();
        let private = f.path("private");
        let public = f.path("public");
        fs::write(&private, b"keep-private").unwrap();
        assert!(keygen(&private, &public).is_err());
        assert_eq!(fs::read(&private).unwrap(), b"keep-private");
        assert!(!public.exists());
        fs::remove_file(&private).unwrap();
        fs::write(&public, b"keep-public").unwrap();
        assert!(keygen(&private, &public).is_err());
        assert!(!private.exists());
        assert_eq!(fs::read(&public).unwrap(), b"keep-public");
        fs::remove_file(&public).unwrap();
        keygen(&private, &public).unwrap();
        let exe = f.path("native.exe");
        fs::write(&exe, b"MZfixture").unwrap();
        let notes = f.path("notes");
        fs::write(&notes, "Natif").unwrap();
        let output = f.path("manifest");
        fs::write(&output, b"keep-manifest").unwrap();
        assert!(manifest(
            &private,
            &exe,
            "https://example.invalid/native.exe",
            "0.2.1",
            &notes,
            &output
        )
        .is_err());
        assert_eq!(fs::read(output).unwrap(), b"keep-manifest");
    }
    #[test]
    fn rejects_http_invalid_urls_versions_and_seed_without_network() {
        for url in [
            "http://example.invalid/native.exe",
            "https://user:password@example.invalid/native.exe",
            "https://example.invalid/native.exe#fragment",
            "file:///native.exe",
        ] {
            assert!(https(url).is_err());
        }
        let f = Fixture::new();
        let private = f.path("private");
        let public = f.path("public");
        keygen(&private, &public).unwrap();
        let exe = f.path("native.exe");
        fs::write(&exe, b"MZfixture").unwrap();
        let notes = f.path("notes");
        fs::write(&notes, "Natif").unwrap();
        let output = f.path("manifest");
        assert!(manifest(
            &private,
            &exe,
            "http://example.invalid/native.exe",
            "0.2.1",
            &notes,
            &output
        )
        .is_err());
        assert!(!output.exists());
        assert!(manifest(
            &private,
            &exe,
            "https://example.invalid/native.exe",
            "bad-version",
            &notes,
            &output
        )
        .is_err());
        assert!(!output.exists());
        fs::write(&private, "never-a-real-key").unwrap();
        assert!(manifest(
            &private,
            &exe,
            "https://example.invalid/native.exe",
            "0.2.1",
            &notes,
            &output
        )
        .is_err());
        assert!(!output.exists());
    }
    #[test]
    fn rejects_empty_executable_oversized_notes_and_same_key_paths() {
        let f = Fixture::new();
        let private = f.path("private");
        let public = f.path("public");
        assert!(keygen(&private, &private).is_err());
        assert!(!private.exists());
        keygen(&private, &public).unwrap();
        let exe = f.path("native.exe");
        fs::write(&exe, []).unwrap();
        let notes = f.path("notes");
        fs::write(&notes, "Natif").unwrap();
        let output = f.path("manifest");
        assert!(manifest(
            &private,
            &exe,
            "https://example.invalid/native.exe",
            "0.2.1",
            &notes,
            &output
        )
        .is_err());
        fs::write(&exe, b"MZfixture").unwrap();
        fs::write(&notes, "x".repeat(12001)).unwrap();
        assert!(manifest(
            &private,
            &exe,
            "https://example.invalid/native.exe",
            "0.2.1",
            &notes,
            &output
        )
        .is_err());
        assert!(!output.exists());
    }
    #[test]
    fn envelope_size_is_checked_after_json_escaping() {
        let f = Fixture::new();
        let private = f.path("private");
        let public = f.path("public");
        keygen(&private, &public).unwrap();
        let exe = f.path("native.exe");
        fs::write(&exe, b"MZfixture").unwrap();
        let notes = f.path("notes");
        fs::write(&notes, "\\".repeat(12000)).unwrap();
        let output = f.path("manifest");
        assert!(manifest(
            &private,
            &exe,
            "https://example.invalid/native.exe",
            "0.2.1",
            &notes,
            &output
        )
        .unwrap_err()
        .contains("volumineux"));
        assert!(!output.exists());
    }
}
