#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Native portable update helper. It only replaces the client adjacent to this helper.
#[path = "../model.rs"]
mod model;
#[path = "../protocol.rs"]
mod protocol;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
};
const LIMIT: u64 = 256 * 1024 * 1024;
fn checked_digest(path: &Path, size: u64, expected: &str) -> Result<(), String> {
    if size == 0
        || size > LIMIT
        || expected.len() != 64
        || !expected.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err("Empreinte ou taille invalide".into());
    }
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() != size {
        return Err("Taille du fichier incorrecte".into());
    }
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let count = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    if !format!("{:x}", hasher.finalize()).eq_ignore_ascii_case(expected) {
        return Err("Empreinte du fichier incorrecte".into());
    }
    Ok(())
}
fn validate_paths(
    helper: &Path,
    target: &Path,
    staged: &Path,
    updates: &Path,
) -> Result<(PathBuf, PathBuf), String> {
    let helper = fs::canonicalize(helper).map_err(|e| e.to_string())?;
    let target = fs::canonicalize(target).map_err(|e| e.to_string())?;
    let staged = fs::canonicalize(staged).map_err(|e| e.to_string())?;
    let updates = fs::canonicalize(updates).map_err(|e| e.to_string())?;
    if target.file_name().and_then(|s| s.to_str()) != Some("la-taverne-native.exe")
        || target.parent() != helper.parent()
    {
        return Err("Le client doit être adjacent à son assistant de mise à jour".into());
    }
    if !staged.starts_with(&updates)
        || staged == target
        || !staged.is_file()
        || staged.extension().and_then(|s| s.to_str()) != Some("exe")
    {
        return Err("Le fichier préparé doit être dans le dossier natif de mises à jour".into());
    }
    Ok((target, staged))
}
#[cfg(windows)]
fn wait_parent(pid: u32) -> Result<(), String> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_INVALID_PARAMETER, WAIT_OBJECT_0},
        System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
    };
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        return if unsafe { GetLastError() } == ERROR_INVALID_PARAMETER {
            Ok(())
        } else {
            Err("Impossible d’attendre la fermeture du client".into())
        };
    }
    let status = unsafe { WaitForSingleObject(handle, 30_000) };
    unsafe { CloseHandle(handle) };
    if status == WAIT_OBJECT_0 {
        Ok(())
    } else {
        Err("Le client ne s’est pas fermé en trente secondes".into())
    }
}
#[cfg(not(windows))]
fn wait_parent(_: u32) -> Result<(), String> {
    Err("Cet assistant de distribution cible Windows".into())
}
fn replace(target: &Path, staged: &Path, size: u64, digest: &str) -> Result<PathBuf, String> {
    checked_digest(staged, size, digest)?;
    let pending = target.with_extension("exe.update.pending");
    let backup = target.with_extension("exe.previous");
    let result = (|| {
        let mut input = fs::File::open(staged).map_err(|e| e.to_string())?;
        let mut output = fs::File::create(&pending).map_err(|e| e.to_string())?;
        std::io::copy(&mut input, &mut output).map_err(|e| e.to_string())?;
        output
            .flush()
            .and_then(|_| output.sync_all())
            .map_err(|e| e.to_string())?;
        drop(output);
        checked_digest(&pending, size, digest)?;
        if backup.exists() {
            fs::remove_file(&backup).map_err(|e| e.to_string())?
        }
        fs::rename(target, &backup).map_err(|e| e.to_string())?;
        if let Err(error) = fs::rename(&pending, target) {
            let restored = fs::rename(&backup, target);
            return Err(format!(
                "Remplacement refusé : {error}; restauration : {}",
                if restored.is_ok() {
                    "réussie"
                } else {
                    "à effectuer depuis .previous"
                }
            ));
        }
        Ok(backup)
    })();
    if result.is_err() {
        let _ = fs::remove_file(pending);
    }
    result
}
fn restart(path: &Path) -> Result<(), String> {
    let mut cmd = Command::new(path);
    cmd.current_dir(path.parent().ok_or("Dossier du client introuvable")?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    // Missing runtime DLLs and most immediate startup failures surface before this grace period.
    std::thread::sleep(std::time::Duration::from_secs(2));
    match child.try_wait().map_err(|e| e.to_string())? {
        Some(status) if !status.success() => {
            Err(format!("Le client s’est arrêté au démarrage ({status})"))
        }
        _ => Ok(()),
    }
}
fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 5 {
        return Err("Arguments de mise à jour incomplets".into());
    }
    let target = PathBuf::from(&args[0]);
    let staged = PathBuf::from(&args[1]);
    let digest = args[2].to_str().ok_or("Empreinte invalide")?;
    let size = args[3]
        .to_str()
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or("Taille invalide")?;
    let parent = args[4]
        .to_str()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|pid| *pid != std::process::id() && *pid > 0)
        .ok_or("Processus parent invalide")?;
    let helper = std::env::current_exe().map_err(|e| e.to_string())?;
    let (target, staged) = validate_paths(
        &helper,
        &target,
        &staged,
        &model::data_dir().join("updates"),
    )?;
    checked_digest(&staged, size, digest)?;
    wait_parent(parent)?;
    let backup = replace(&target, &staged, size, digest)?;
    if let Err(error) = restart(&target) {
        let failed = target.with_extension("exe.failed");
        let _ = fs::remove_file(&failed);
        fs::rename(&target, &failed).map_err(|e| {
            format!("Redémarrage refusé : {error}; déplacement version en échec : {e}")
        })?;
        fs::rename(&backup, &target).map_err(|e| format!("Restauration manuelle requise : {e}"))?;
        restart(&target)
            .map_err(|e| format!("Ancienne version restaurée mais non démarrée : {e}"))?;
        return Err(format!(
            "Nouvelle version refusée au démarrage ; ancienne version restaurée : {error}"
        ));
    }
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        let directory = model::data_dir().join("updates");
        let _ = fs::create_dir_all(&directory);
        let _ = fs::write(directory.join("last-update-error.txt"), &error);
        eprintln!("Mise à jour native : {error}");
        std::process::exit(1)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("taverne-update-fixture-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("updates")).unwrap();
        root
    }
    #[test]
    fn replaces_only_verified_bytes_and_keeps_previous() {
        let root = fixture();
        let target = root.join("la-taverne-native.exe");
        let staged = root.join("updates/new.exe");
        fs::write(&target, b"old fixture").unwrap();
        fs::write(&staged, b"new fixture").unwrap();
        let digest = format!("{:x}", Sha256::digest(b"new fixture"));
        let backup = replace(&target, &staged, 11, &digest).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new fixture");
        assert_eq!(fs::read(backup).unwrap(), b"old fixture");
        assert!(replace(&target, &staged, 11, &"0".repeat(64)).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"new fixture");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn rejects_other_targets_and_staging_outside_updates() {
        let root = fixture();
        let helper = root.join("taverne-update-helper.exe");
        let target = root.join("la-taverne-native.exe");
        let staged = root.join("updates/new.exe");
        for p in [&helper, &target, &staged] {
            fs::write(p, b"fixture").unwrap()
        }
        assert!(validate_paths(&helper, &target, &staged, &root.join("updates")).is_ok());
        assert!(validate_paths(&helper, &target, &helper, &root.join("updates")).is_err());
        let other = root.join("other.exe");
        fs::write(&other, b"fixture").unwrap();
        assert!(validate_paths(&helper, &other, &staged, &root.join("updates")).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
