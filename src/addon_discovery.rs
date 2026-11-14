//! Bounded discovery inside the selected WoW installation only; never follows junctions.
use std::path::{Path, PathBuf};
pub fn discover(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let root = [folder.join("_forever_/WTF/Account"), folder.join("WTF/Account")]
        .into_iter().find(|p| p.is_dir())
        .ok_or("Choisis le dossier World of Warcraft ou _forever_. Connecte-toi une fois au jeu si nécessaire.")?;
    let mut budget = 10000;
    let mut paths = vec![];
    for account in dirs(&root, &mut budget)? {
        for realm in dirs(&account, &mut budget)? {
            for character in dirs(&realm, &mut budget)? {
                let saved = character.join("SavedVariables");
                if saved.symlink_metadata().is_ok_and(|m| !regular_dir(&m)) {
                    continue;
                }
                let path = saved.join("LaTaverne.lua");
                if path
                    .symlink_metadata()
                    .is_ok_and(|m| m.is_file() && !reparse(&m))
                {
                    paths.push(path);
                    if paths.len() > 20 {
                        return Err("Plus de 20 personnages détectés. Utilise l'import individuel dans les réglages.".into());
                    }
                }
            }
        }
    }
    paths.sort();
    Ok(paths)
}
fn reparse(m: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.file_type().is_symlink()
    }
}
fn regular_dir(m: &std::fs::Metadata) -> bool {
    m.is_dir() && !reparse(m)
}
fn dirs(path: &Path, budget: &mut usize) -> Result<Vec<PathBuf>, String> {
    let mut result = vec![];
    for entry in
        std::fs::read_dir(path).map_err(|_| "Le dossier du jeu n'est pas accessible en lecture.")?
    {
        if *budget == 0 {
            return Err("Trop de dossiers. Choisis directement le client _forever_.".into());
        }
        *budget -= 1;
        let entry = entry.map_err(|_| "Impossible de lire un dossier du jeu.")?;
        if entry
            .path()
            .symlink_metadata()
            .is_ok_and(|m| regular_dir(&m))
        {
            result.push(entry.path());
        }
    }
    result.sort();
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addon_discovery_finds_only_character_exports() {
        let root = std::env::temp_dir().join(format!("taverne-discovery-{}", uuid::Uuid::new_v4()));
        let export = root
            .join("_forever_/WTF/Account/ACCOUNT/93/Groki-Schlingue/SavedVariables/LaTaverne.lua");
        std::fs::create_dir_all(export.parent().unwrap()).unwrap();
        std::fs::write(&export, b"fixture").unwrap();
        let unrelated = root.join("_forever_/Interface/AddOns/LaTaverne/LaTaverne.lua");
        std::fs::create_dir_all(unrelated.parent().unwrap()).unwrap();
        std::fs::write(unrelated, b"code").unwrap();
        assert_eq!(discover(&root).unwrap(), vec![export.clone()]);
        assert_eq!(discover(&root.join("_forever_")).unwrap(), vec![export]);
        assert!(discover(&root.join("missing")).is_err());
        // Only remove the unique directory created by this test.
        std::fs::remove_dir_all(root).unwrap();
    }
}
