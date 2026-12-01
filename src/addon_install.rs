//! Install the bundled addon only, preserving the previous directory for rollback.
use std::{
    fs,
    path::{Path, PathBuf},
};
const FILES: [(&str, &[u8]); 6] = [
    (
        "LaTaverne.toc",
        include_bytes!("../addon/LaTaverne/LaTaverne.toc"),
    ),
    (
        "LaTaverne.lua",
        include_bytes!("../addon/LaTaverne/LaTaverne.lua"),
    ),
    (
        "Sections.lua",
        include_bytes!("../addon/LaTaverne/Sections.lua"),
    ),
    (
        "Interface.lua",
        include_bytes!("../addon/LaTaverne/Interface.lua"),
    ),
    (
        "DungeonBridge.lua",
        include_bytes!("../addon/LaTaverne/DungeonBridge.lua"),
    ),
    (
        "Economy.lua",
        include_bytes!("../addon/LaTaverne/Economy.lua"),
    ),
];
fn checked(path: &Path) -> Result<(), String> {
    for parent in path.ancestors() {
        match fs::symlink_metadata(parent) {
            Ok(m) => {
                #[cfg(windows)]
                let link = {
                    use std::os::windows::fs::MetadataExt;
                    m.file_attributes() & 0x400 != 0
                };
                #[cfg(not(windows))]
                let link = m.file_type().is_symlink();
                if link {
                    return Err("Choisissez un dossier WoW réel, sans lien ni jonction.".into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Dossier inaccessible : {e}")),
        }
    }
    Ok(())
}
/// Said when the game is running. The interface recognises it to wait for the game to close.
pub const GAME_OPEN: &str = "Fermez WoW avant de mettre à jour l’addon, puis réessayez.";
pub fn install(folder: &Path) -> Result<PathBuf, String> {
    install_checked(folder, game_closed)
}
pub fn game_is_closed() -> bool {
    game_closed().is_ok()
}
fn version_of(toc: &[u8]) -> Option<String> {
    String::from_utf8_lossy(toc)
        .lines()
        .find_map(|line| line.trim().strip_prefix("## Version:"))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty() && v.len() <= 32 && !v.chars().any(char::is_control))
}
/// Version of the addon shipped inside the application.
pub fn bundled_version() -> String {
    version_of(FILES[0].1).unwrap_or_default()
}
/// Version of the addon found in the game folder (`World of Warcraft` or `_forever_`), if any.
pub fn installed_version(folder: &Path) -> Option<String> {
    use std::io::Read;
    let client = if folder.join("_forever_").is_dir() {
        folder.join("_forever_")
    } else {
        folder.to_path_buf()
    };
    let mut bytes = Vec::new();
    fs::File::open(client.join("Interface/AddOns/LaTaverne/LaTaverne.toc"))
        .ok()?
        .take(8192)
        .read_to_end(&mut bytes)
        .ok()?;
    version_of(&bytes)
}
/// True when the installed addon is older than the bundled one (or cannot be compared).
pub fn outdated(installed: &str, bundled: &str) -> bool {
    match (
        semver::Version::parse(installed),
        semver::Version::parse(bundled),
    ) {
        (Ok(installed), Ok(bundled)) => installed < bundled,
        _ => installed != bundled,
    }
}
#[cfg(windows)]
fn game_closed() -> Result<(), String> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
    };
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if handle == INVALID_HANDLE_VALUE {
            return Err(
                "Impossible de vérifier si WoW est fermé. Réessayez après avoir quitté le jeu."
                    .into(),
            );
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut valid = Process32FirstW(handle, &mut entry);
        if valid == 0 {
            CloseHandle(handle);
            return Err("Vérification des processus indisponible.".into());
        }
        while valid != 0 {
            let end = entry
                .szExeFile
                .iter()
                .position(|v| *v == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]).to_lowercase();
            if ["wow.exe", "wowclassic.exe", "wowb.exe"].contains(&name.as_str()) {
                CloseHandle(handle);
                return Err(GAME_OPEN.into());
            }
            valid = Process32NextW(handle, &mut entry);
        }
        CloseHandle(handle);
    }
    Ok(())
}
#[cfg(not(windows))]
fn game_closed() -> Result<(), String> {
    Ok(())
}
fn install_checked(
    folder: &Path,
    guard: impl Fn() -> Result<(), String>,
) -> Result<PathBuf, String> {
    if !folder.is_absolute() {
        return Err("Choisissez le dossier complet de WoW.".into());
    }
    checked(folder)?;
    let client = if folder.join("_forever_").is_dir() {
        folder.join("_forever_")
    } else {
        folder.to_path_buf()
    };
    checked(&client)?;
    if client
        .file_name()
        .is_none_or(|name| !name.to_string_lossy().eq_ignore_ascii_case("_forever_"))
        || !client.join("Wow.exe").is_file()
        || !client.join("Interface").is_dir()
    {
        return Err(
            "Choisissez World of Warcraft ou _forever_ contenant Wow.exe et Interface.".into(),
        );
    }
    let addons = client.join("Interface/AddOns");
    let target = addons.join("LaTaverne");
    checked(&target)?;
    if target.exists() && !target.is_dir() {
        return Err("LaTaverne existe mais n'est pas un dossier.".into());
    }
    if FILES
        .iter()
        .all(|(name, bytes)| fs::read(target.join(name)).is_ok_and(|b| b == *bytes))
    {
        return Ok(client);
    }
    guard()?;
    let work = client
        .join("Interface/LaTaverneBackups")
        .join(uuid::Uuid::new_v4().to_string());
    checked(&work)?;
    let stage = work.join("new");
    let previous = work.join("previous");
    let result = (|| -> std::io::Result<()> {
        fs::create_dir_all(&stage)?;
        for (name, bytes) in FILES {
            fs::write(stage.join(name), bytes)?;
        }
        fs::create_dir_all(&addons)?;
        guard().map_err(std::io::Error::other)?;
        let existing = target.exists();
        if existing {
            fs::rename(&target, &previous)?;
        }
        if let Err(e) = fs::rename(&stage, &target) {
            if existing {
                fs::rename(&previous, &target).map_err(|rollback| {
                    std::io::Error::other(format!(
                        "{e}; restauration impossible ({rollback}). Sauvegarde : {}",
                        previous.display()
                    ))
                })?;
            }
            return Err(e);
        }
        Ok(())
    })();
    result.map_err(|e| {
        format!("Installation impossible : {e}. Fermez WoW et vérifiez l'accès au dossier.")
    })?;
    Ok(client)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn install(folder: &Path) -> Result<PathBuf, String> {
        super::install_checked(folder, || Ok(()))
    }
    #[test]
    fn versions_are_read_and_compared() {
        // The bundled addon always carries a readable version.
        assert!(semver::Version::parse(&bundled_version()).is_ok());
        // Read-only look at a real game folder, when one is named:
        // TAVERNE_WOW_FOLDER="D:\World of Warcraft" cargo test versions_are_read -- --nocapture
        if let Ok(folder) = std::env::var("TAVERNE_WOW_FOLDER") {
            let installed = installed_version(Path::new(&folder));
            println!(
                "dossier réel : addon installé {installed:?}, inclus {}, à mettre à jour : {:?}, jeu fermé : {}",
                bundled_version(),
                installed.as_deref().map(|v| outdated(v, &bundled_version())),
                game_is_closed()
            );
        }
        assert_eq!(version_of(b"## Interface: 16001\r\n## Version: 0.3.0\r\n"), Some("0.3.0".into()));
        assert_eq!(version_of(b"## Title: La Taverne\n"), None);
        assert!(outdated("0.3.0", "0.5.3"));
        assert!(outdated("0.4.0", "0.10.0"), "numeric, not alphabetical");
        assert!(!outdated("0.5.3", "0.5.3"));
        assert!(!outdated("0.6.0", "0.5.3"));
        assert!(outdated("inconnue", "0.5.3"));
        let root = std::env::temp_dir().join(format!("taverne-version-{}", uuid::Uuid::new_v4()));
        let client = root.join("_forever_");
        assert_eq!(installed_version(&root), None);
        fs::create_dir_all(client.join("Interface/AddOns")).unwrap();
        fs::write(client.join("Wow.exe"), b"fixture").unwrap();
        install(&root).unwrap();
        // Found from the game root as well as from the client folder.
        assert_eq!(installed_version(&root), Some(bundled_version()));
        assert_eq!(installed_version(&client), Some(bundled_version()));
        fs::write(
            client.join("Interface/AddOns/LaTaverne/LaTaverne.toc"),
            b"## Interface: 16001\n## Version: 0.3.0\n",
        )
        .unwrap();
        assert_eq!(installed_version(&client), Some("0.3.0".into()));
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn installs_updates_and_keeps_saves_and_other_addons() {
        let root = std::env::temp_dir().join(format!("taverne-install-{}", uuid::Uuid::new_v4()));
        let client = root.join("_forever_");
        fs::create_dir_all(client.join("Interface/AddOns/Other")).unwrap();
        fs::create_dir_all(client.join("WTF")).unwrap();
        fs::write(client.join("Wow.exe"), b"fixture").unwrap();
        fs::write(client.join("WTF/save"), b"private").unwrap();
        fs::write(client.join("Interface/AddOns/Other/file"), b"other").unwrap();
        assert!(super::install_checked(&root, || Err("game running".into())).is_err());
        assert!(!client.join("Interface/AddOns/LaTaverne").exists());
        assert_eq!(install(&root).unwrap(), client);
        assert_eq!(install(&client).unwrap(), client);
        assert!(!client
            .join("Interface/LaTaverneBackups")
            .read_dir()
            .unwrap()
            .any(|e| e.unwrap().path().join("previous").exists()));
        fs::write(
            client.join("Interface/AddOns/LaTaverne/LaTaverne.lua"),
            b"old",
        )
        .unwrap();
        install(&client).unwrap();
        assert!(client
            .join("Interface/LaTaverneBackups")
            .read_dir()
            .unwrap()
            .any(
                |e| fs::read(e.unwrap().path().join("previous/LaTaverne.lua"))
                    .is_ok_and(|b| b == b"old")
            ));
        for (name, bytes) in FILES {
            assert_eq!(
                fs::read(client.join("Interface/AddOns/LaTaverne").join(name)).unwrap(),
                bytes
            );
        }
        assert_eq!(fs::read(client.join("WTF/save")).unwrap(), b"private");
        assert_eq!(
            fs::read(client.join("Interface/AddOns/Other/file")).unwrap(),
            b"other"
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn rejects_invalid_targets_without_writing() {
        assert!(install(Path::new("relative")).is_err());
        let root = std::env::temp_dir().join(format!("taverne-invalid-{}", uuid::Uuid::new_v4()));
        assert!(install(&root).is_err());
        assert!(!root.exists());
    }
}
