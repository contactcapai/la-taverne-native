//! Independent native release format. Never consumes the legacy Tauri release channel.
//! A signed payload covers version, target, URL and digest before any download is accepted.
use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

const MANIFEST_LIMIT: u64 = 32_768;
const DOWNLOAD_LIMIT: u64 = 256 * 1024 * 1024;
#[derive(Clone, Debug)]
pub struct UpdateConfig {
    pub manifest_url: String,
    pub public_key_base64: String,
    pub current_version: String,
    pub target: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SignedManifest {
    pub payload: String,
    pub signature: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub version: String,
    pub target: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub notes: String,
}
#[derive(Debug)]
pub struct VerifiedRelease {
    release: Release,
    allowed_host: String,
}
impl VerifiedRelease {
    pub fn release(&self) -> &Release {
        &self.release
    }
}

fn endpoint(value: &str) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(value).map_err(|_| "Adresse de mise à jour invalide")?;
    if url.scheme() != "https"
        || url.username() != ""
        || url.password().is_some()
        || url.fragment().is_some()
        || url.host_str().is_none()
    {
        return Err("Adresse HTTPS de mise à jour requise".into());
    }
    Ok(url)
}
pub fn verify_manifest(
    config: &UpdateConfig,
    manifest: &SignedManifest,
) -> Result<Option<VerifiedRelease>, String> {
    let endpoint = endpoint(&config.manifest_url)?;
    let key = STANDARD
        .decode(&config.public_key_base64)
        .map_err(|_| "Clé publique de mise à jour invalide")?;
    let key: [u8; 32] = key
        .try_into()
        .map_err(|_| "Clé publique de mise à jour invalide")?;
    let verifying =
        VerifyingKey::from_bytes(&key).map_err(|_| "Clé publique de mise à jour invalide")?;
    let signature = STANDARD
        .decode(&manifest.signature)
        .map_err(|_| "Signature de mise à jour invalide")?;
    let signature =
        Signature::from_slice(&signature).map_err(|_| "Signature de mise à jour invalide")?;
    if manifest.payload.len() > MANIFEST_LIMIT as usize {
        return Err("Manifeste trop volumineux".into());
    }
    verifying
        .verify_strict(manifest.payload.as_bytes(), &signature)
        .map_err(|_| "Signature de mise à jour refusée".to_string())?;
    let release: Release = serde_json::from_str(&manifest.payload)
        .map_err(|_| "Manifeste de mise à jour illisible")?;
    let version =
        semver::Version::parse(&release.version).map_err(|_| "Version de mise à jour invalide")?;
    let current = semver::Version::parse(&config.current_version)
        .map_err(|_| "Version du client invalide")?;
    if release.target != config.target {
        return Err("Mise à jour destinée à une autre plateforme".into());
    }
    let url = endpoint_url(&release.url)?;
    if url.host_str() != endpoint.host_str()
        || url.port_or_known_default() != endpoint.port_or_known_default()
    {
        return Err(
            "Le téléchargement doit rester sur le serveur de distribution configuré".into(),
        );
    }
    if release.size == 0
        || release.size > DOWNLOAD_LIMIT
        || release.sha256.len() != 64
        || !release.sha256.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err("Taille ou empreinte de mise à jour invalide".into());
    }
    if release.notes.len() > 12_000 {
        return Err("Notes de version trop volumineuses".into());
    }
    if version <= current {
        return Ok(None);
    }
    Ok(Some(VerifiedRelease {
        release,
        allowed_host: endpoint.host_str().unwrap_or_default().into(),
    }))
}
fn endpoint_url(value: &str) -> Result<reqwest::Url, String> {
    endpoint(value)
}
pub fn check(config: &UpdateConfig) -> Result<Option<VerifiedRelease>, String> {
    let url = endpoint(&config.manifest_url)?;
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Client de mise à jour indisponible")?;
    let response = client
        .get(url)
        .header("Cache-Control", "no-store")
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|_| "Vérification des mises à jour indisponible")?;
    if response
        .content_length()
        .is_some_and(|n| n > MANIFEST_LIMIT)
    {
        return Err("Manifeste trop volumineux".into());
    }
    let mut bytes = Vec::new();
    response
        .take(MANIFEST_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Manifeste interrompu")?;
    if bytes.len() > MANIFEST_LIMIT as usize {
        return Err("Manifeste trop volumineux".into());
    }
    let manifest: SignedManifest =
        serde_json::from_slice(&bytes).map_err(|_| "Manifeste natif illisible")?;
    verify_manifest(config, &manifest)
}
pub fn verify_download(release: &Release, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 != release.size {
        return Err("Téléchargement incomplet".into());
    }
    let actual = format!("{:x}", Sha256::digest(bytes));
    if !actual.eq_ignore_ascii_case(&release.sha256) {
        return Err("L’empreinte du téléchargement ne correspond pas au manifeste signé".into());
    }
    Ok(())
}
/// Download to a staging directory. Installation is a separate user-visible packaging step.
pub fn download(
    release: &VerifiedRelease,
    directory: &Path,
    mut progress: impl FnMut(u64, u64),
) -> Result<PathBuf, String> {
    let url = endpoint(&release.release.url)?;
    if url.host_str() != Some(&release.allowed_host) {
        return Err("Serveur de distribution invalide".into());
    }
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(300))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Téléchargement indisponible")?;
    let mut response = client
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|_| "Téléchargement indisponible")?;
    if response
        .content_length()
        .is_some_and(|n| n != release.release.size)
    {
        return Err("Taille du téléchargement incorrecte".into());
    }
    fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let path = directory.join(format!("la-taverne-native-{}.exe", release.release.version));
    let temporary = path.with_extension("pending");
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let _cleanup = Cleanup(temporary.clone());
    let mut file = fs::File::create(&temporary).map_err(|e| e.to_string())?;
    let mut digest = Sha256::new();
    let mut total = 0;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = response
            .read(&mut buffer)
            .map_err(|_| "Téléchargement interrompu")?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > release.release.size || total > DOWNLOAD_LIMIT {
            return Err("Téléchargement trop volumineux".into());
        }
        digest.update(&buffer[..count]);
        file.write_all(&buffer[..count])
            .map_err(|e| e.to_string())?;
        progress(total, release.release.size)
    }
    if total != release.release.size
        || !format!("{:x}", digest.finalize()).eq_ignore_ascii_case(&release.release.sha256)
    {
        return Err("Téléchargement corrompu ou incomplet".into());
    }
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    fs::rename(&temporary, &path).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    fn fixture() -> (UpdateConfig, SignedManifest) {
        let key = SigningKey::from_bytes(&[17u8; 32]);
        let release = Release {
            version: "0.2.0".into(),
            target: "windows-x86_64".into(),
            url: "https://updates.example.invalid/native.exe".into(),
            sha256: format!("{:x}", Sha256::digest(b"fixture")),
            size: 7,
            notes: "Native".into(),
        };
        let payload = serde_json::to_string(&release).unwrap();
        let signature = STANDARD.encode(key.sign(payload.as_bytes()).to_bytes());
        (
            UpdateConfig {
                manifest_url: "https://updates.example.invalid/native.json".into(),
                public_key_base64: STANDARD.encode(key.verifying_key().to_bytes()),
                current_version: "0.1.0".into(),
                target: "windows-x86_64".into(),
            },
            SignedManifest { payload, signature },
        )
    }
    #[test]
    fn valid_signed_release_and_digest() {
        let (c, m) = fixture();
        let release = verify_manifest(&c, &m).unwrap().unwrap();
        verify_download(release.release(), b"fixture").unwrap();
        assert!(verify_download(release.release(), b"corrupt").is_err())
    }
    #[test]
    fn rejects_tampering_wrong_key_and_downgrade() {
        let (c, mut m) = fixture();
        m.payload = m.payload.replace("0.2.0", "9.0.0");
        assert!(verify_manifest(&c, &m).is_err());
        let (mut c, m) = fixture();
        c.public_key_base64 =
            STANDARD.encode(SigningKey::from_bytes(&[18; 32]).verifying_key().to_bytes());
        assert!(verify_manifest(&c, &m).is_err());
        let (mut c, m) = fixture();
        c.current_version = "0.3.0".into();
        assert!(verify_manifest(&c, &m).unwrap().is_none())
    }
    #[test]
    fn rejects_legacy_manifests_and_cross_origin() {
        assert!(
            serde_json::from_str::<SignedManifest>(r#"{"version":"0.1.23","platforms":{}}"#)
                .is_err()
        );
        let (mut c, m) = fixture();
        c.manifest_url = "https://other.example.invalid/native.json".into();
        assert!(verify_manifest(&c, &m).is_err());
        c.manifest_url = "http://updates.example.invalid/native.json".into();
        assert!(verify_manifest(&c, &m).is_err())
    }
}
