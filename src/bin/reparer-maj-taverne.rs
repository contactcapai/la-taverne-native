#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! One-time repair for old clients which cannot install an update without their
//! adjacent helper. Keep La Taverne running: only its helper is restored.
#[path = "../update_helper_asset.rs"]
mod update_helper_asset;
use std::path::PathBuf;

#[cfg(windows)]
fn running_clients() -> Vec<PathBuf> {
    use std::{ffi::OsString, mem::size_of, os::windows::ffi::OsStringExt};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
    };
    let mut clients = std::collections::BTreeSet::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut found = Process32FirstW(snapshot, &mut entry);
        while found != 0 {
            let end = entry
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..end])
                .eq_ignore_ascii_case("la-taverne-native.exe")
            {
                let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
                if !handle.is_null() {
                    let mut path = vec![0u16; 32768];
                    let mut length = path.len() as u32;
                    if QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut length) != 0 {
                        clients
                            .insert(PathBuf::from(OsString::from_wide(&path[..length as usize])));
                    }
                    CloseHandle(handle);
                }
            }
            found = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    clients.into_iter().collect()
}

#[cfg(not(windows))]
fn running_clients() -> Vec<PathBuf> {
    Vec::new()
}

fn main() {
    let clients = running_clients();
    let selected = if clients.len() == 1 {
        clients.into_iter().next()
    } else {
        rfd::FileDialog::new()
            .set_title("Sélectionnez le programme la-taverne-native.exe à réparer")
            .set_file_name("la-taverne-native.exe")
            .add_filter("Programme La Taverne", &["exe"])
            .pick_file()
    };
    let Some(client) = selected else {
        return;
    };
    let confirmed = rfd::MessageDialog::new()
        .set_title("Réparer les mises à jour de La Taverne")
        .set_description(format!(
            "Restaurer l'assistant de mise à jour pour :\n\n{}\n\nVotre programme, vos réglages et vos personnages seront conservés. La Taverne peut rester ouverte.",
            client.display()
        ))
        .set_buttons(rfd::MessageButtons::OkCancel)
        .show();
    if confirmed != rfd::MessageDialogResult::Ok {
        return;
    }
    match update_helper_asset::ensure(&client) {
        Ok(_) => {
            rfd::MessageDialog::new()
                .set_title("Mises à jour réparées")
                .set_description("L'assistant est prêt. Retournez dans La Taverne et cliquez sur « Installer et redémarrer ». Aucun nouveau téléchargement de la mise à jour n'est nécessaire si elle est déjà prête.")
                .show();
        }
        Err(error) => {
            rfd::MessageDialog::new()
                .set_title("La réparation n'a pas pu être terminée")
                .set_level(rfd::MessageLevel::Error)
                .set_description(error)
                .show();
        }
    }
}

#[cfg(all(test, windows))]
mod process_tests {
    use super::*;
    use std::{fs, os::windows::process::CommandExt, process::Command, time::Duration};

    #[test]
    #[ignore = "Subprocess fixture for the running-client detection test"]
    fn wait_fixture() {
        std::thread::sleep(Duration::from_secs(20));
    }

    #[test]
    fn finds_running_client_at_its_actual_location() {
        let root =
            std::env::temp_dir().join(format!("taverne-process-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let client = root.join("la-taverne-native.exe");
        fs::copy(std::env::current_exe().unwrap(), &client).unwrap();
        let mut child = Command::new(&client)
            .args(["--ignored", "--exact", "process_tests::wait_fixture"])
            .creation_flags(0x08000000)
            .spawn()
            .unwrap();
        let expected = fs::canonicalize(&client).unwrap();
        let detected = (0..40).any(|_| {
            if running_clients()
                .into_iter()
                .any(|path| fs::canonicalize(path).ok().as_ref() == Some(&expected))
            {
                true
            } else {
                std::thread::sleep(Duration::from_millis(50));
                false
            }
        });
        let _ = child.kill();
        child.wait().unwrap();
        fs::remove_dir_all(root).unwrap();
        assert!(
            detected,
            "The repair tool must find the actual path of the running client"
        );
    }
}
