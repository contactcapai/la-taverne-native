//! Read-only production-channel probe using the same verifier/downloader as the client.
#[allow(dead_code)]
#[path = "../src/updater.rs"]
mod updater;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = std::path::PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("output directory required")?,
    );
    let mut results = Vec::new();
    let mut download = None;
    for current in [
        "0.2.1", "0.2.2", "0.2.3", "0.2.4", "0.2.5", "0.2.6", "0.2.7",
    ] {
        let config = updater::UpdateConfig {
            manifest_url: "https://taverne-native.esportdessacres.fr/updates/native.json".into(),
            public_key_base64: include_str!("../distribution-native/public-key.txt")
                .trim()
                .into(),
            current_version: current.into(),
            target: "windows-x86_64".into(),
        };
        let release = updater::check(&config)?;
        results.push(serde_json::json!({"client":current, "offered": release.as_ref().map(|r| &r.release().version)}));
        if current == "0.2.4" {
            download = release;
        }
    }
    let release = download.ok_or("No update offered to 0.2.4")?;
    if release.release().version != "0.2.7"
        || release.release().size != 81412096
        || release.release().sha256
            != "e53cb5258a8291bb5df08bb54ba17c7ccc1b4e80f9168eab70f5b2a2392bd155"
    {
        return Err("Published release differs from the tested 0.2.7".into());
    }
    let executable = updater::download(&release, &directory, |_, _| {})?;
    let report = serde_json::json!({
        "checkedAtUtc": chrono::Utc::now().to_rfc3339(),
        "signature":"valid against existing client public key",
        "detection":results,
        "download":executable,
        "bytes": release.release().size,
        "sha256":release.release().sha256,
        "downloadVerifiedBy":"production updater::download",
        "installationTested":false,
    });
    let text = serde_json::to_string_pretty(&report)?;
    std::fs::write(directory.join("verification.json"), &text)?;
    println!("{text}");
    Ok(())
}
