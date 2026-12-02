//! Commands only the settings window uses: choosing the script folder and
//! an app to exclude from clipboard history with the system's file dialog,
//! and showing the script folder in Finder or Explorer.
//!
//! The dialogs run in the core, so the web UI never gets the dialog
//! plugin's own commands (no capability grants them) and cannot browse the
//! disk; it only receives the one folder or app the user picked.

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use tauri::{AppHandle, Manager, Window};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};

use crate::{
    commands::require_settings_window,
    error::{IpcError, IpcResult, INVALID_ARGUMENT, OPEN_FAILED},
    launcher::scripts::Scripts,
    locale::Text,
    platform,
    settings::{excluded_app_well_formed, ScriptSettings},
};

/// One dialog at a time: a second click while one is open does nothing.
static DIALOG_OPEN: AtomicBool = AtomicBool::new(false);

struct DialogTurn;

impl DialogTurn {
    fn take() -> Option<Self> {
        DIALOG_OPEN
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self)
    }
}

impl Drop for DialogTurn {
    fn drop(&mut self) {
        DIALOG_OPEN.store(false, Ordering::Release);
    }
}

#[derive(Clone, Copy)]
enum Pick {
    Folder,
    File,
}

/// Shows `dialog` attached to the settings window and waits for the user.
/// `None` when they cancelled.
async fn pick(dialog: FileDialogBuilder<tauri::Wry>, kind: Pick) -> IpcResult<Option<PathBuf>> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let answer = move |path: Option<FilePath>| {
        // The receiver is gone only if the command was dropped.
        let _ = sender.send(path);
    };
    match kind {
        Pick::Folder => dialog.pick_folder(answer),
        Pick::File => dialog.pick_file(answer),
    }
    let picked = receiver.await.map_err(|error| {
        log::error!("The file dialog ended without an answer: {error}");
        IpcError::new(OPEN_FAILED, "The file dialog could not be shown.")
    })?;
    picked
        .map(|path| {
            path.into_path().map_err(|error| {
                log::error!("The file dialog answered with something that is not a path: {error}");
                IpcError::new(OPEN_FAILED, "The file dialog could not be shown.")
            })
        })
        .transpose()
}

fn dialog_for(app: &AppHandle, window: &Window, title: Text) -> FileDialogBuilder<tauri::Wry> {
    app.dialog()
        .file()
        .set_parent(window)
        .set_title(title.get(app.state::<crate::state::AppState>().locale()))
}

/// The folder as `Settings.scripts.folder` holds it, if it can be one.
fn script_folder_setting(folder: PathBuf) -> IpcResult<String> {
    let unusable = || {
        IpcError::new(
            INVALID_ARGUMENT,
            "That folder can't be used: its path is too long or holds characters RatelPaw doesn't accept.",
        )
    };
    let folder = folder
        .into_os_string()
        .into_string()
        .map_err(|_| unusable())?;
    ScriptSettings {
        folder: Some(folder.clone()),
    }
    .validate()
    .map_err(|_| unusable())?;
    Ok(folder)
}

/// Lets the user pick the script folder; answers with it (not saved yet:
/// the form saves it with the rest), or null when they cancelled.
#[tauri::command]
pub async fn choose_script_folder(app: AppHandle, window: Window) -> IpcResult<Option<String>> {
    require_settings_window(&window)?;
    let picked = {
        let Some(_turn) = DialogTurn::take() else {
            return Ok(None);
        };
        let current = app.state::<std::sync::Arc<Scripts>>().folder();
        let mut dialog =
            dialog_for(&app, &window, Text::ChooseScriptFolder).set_can_create_directories(true);
        if current.is_dir() {
            dialog = dialog.set_directory(current);
        }
        // The turn ends with the dialog, before anything else is done.
        pick(dialog, Pick::Folder).await?
    };
    match picked {
        Some(folder) => script_folder_setting(folder).map(Some),
        None => Ok(None),
    }
}

/// Why a picked file cannot be excluded.
#[derive(Debug, Eq, PartialEq)]
enum AppIdentityError {
    /// macOS: not an app bundle, or its `Info.plist` names no bundle id.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    NoBundleId,
    /// The name is not one `excludedApps` accepts.
    Unusable,
}

/// What `excludedApps` holds for the app at `path`: its bundle id on macOS
/// (read from `Contents/Info.plist`, at most `MAX_PLIST_BYTES`), its
/// executable's file name elsewhere. A bundle id must be reverse-DNS
/// characters only (`is_bundle_id`), an executable name end in `.exe`
/// (`is_executable_name`); both must fit the list (`excluded_app_well_formed`).
fn app_identity(path: &Path) -> Result<String, AppIdentityError> {
    #[cfg(target_os = "macos")]
    let (identity, fits) = {
        let info = crate::bundle_plist::read(&path.join("Contents").join("Info.plist"))
            .ok_or(AppIdentityError::NoBundleId)?;
        let identity = info
            .as_dictionary()
            .and_then(|info| info.get("CFBundleIdentifier"))
            .and_then(plist::Value::as_string)
            .map(str::to_owned)
            .ok_or(AppIdentityError::NoBundleId)?;
        let fits = crate::settings::is_bundle_id(&identity);
        (identity, fits)
    };
    #[cfg(not(target_os = "macos"))]
    let (identity, fits) = {
        let identity = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
            .ok_or(AppIdentityError::Unusable)?;
        let fits = crate::settings::is_executable_name(&identity);
        (identity, fits)
    };
    if fits && excluded_app_well_formed(&identity) {
        Ok(identity)
    } else {
        Err(AppIdentityError::Unusable)
    }
}

/// Lets the user pick an app (macOS `.app`, Windows `.exe`); answers with
/// what `excludedApps` should hold for it, or null when they cancelled.
#[tauri::command]
pub async fn choose_excluded_app(app: AppHandle, window: Window) -> IpcResult<Option<String>> {
    require_settings_window(&window)?;
    let picked = {
        let Some(_turn) = DialogTurn::take() else {
            return Ok(None);
        };
        let dialog = dialog_for(&app, &window, Text::ChooseApp);
        #[cfg(target_os = "macos")]
        let dialog = dialog
            .add_filter("App", &["app"])
            .set_directory("/Applications");
        #[cfg(not(target_os = "macos"))]
        let dialog = dialog.add_filter("App", &["exe"]);
        // The turn ends with the dialog, so reading the app (below) can
        // never keep another dialog from opening.
        pick(dialog, Pick::File).await?
    };
    let Some(path) = picked else {
        return Ok(None);
    };
    let identity = tauri::async_runtime::spawn_blocking(move || app_identity(&path))
        .await
        .map_err(|error| {
            log::error!("Reading the chosen app failed: {error}");
            IpcError::new(OPEN_FAILED, "The app could not be read.")
        })?;
    match identity {
        Ok(identity) => Ok(Some(identity)),
        Err(AppIdentityError::NoBundleId) => Err(IpcError::new(
            INVALID_ARGUMENT,
            "That isn't an app with a bundle identifier.",
        )),
        Err(AppIdentityError::Unusable) => Err(IpcError::new(
            INVALID_ARGUMENT,
            "That app's name can't be used in the list.",
        )),
    }
}

/// Shows the script folder in use in Finder (selected in its parent, with
/// `open -R`) or Explorer (`explorer.exe <folder>`), never by opening it
/// with its default handler: a folder named `….app` would be launched.
#[tauri::command]
pub async fn open_script_folder(app: AppHandle, window: Window) -> IpcResult<()> {
    require_settings_window(&window)?;
    let folder = app.state::<std::sync::Arc<Scripts>>().folder();
    let opened = tauri::async_runtime::spawn_blocking(move || {
        if folder.is_dir() {
            platform::show_folder(&folder)
        } else {
            Err(std::io::Error::from(std::io::ErrorKind::NotFound))
        }
    })
    .await;
    match opened {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => Err(IpcError::new(
            OPEN_FAILED,
            "The script folder doesn't exist.",
        )),
        Ok(Err(error)) => {
            log::error!("The script folder could not be opened: {error}");
            Err(IpcError::new(
                OPEN_FAILED,
                "The script folder could not be opened.",
            ))
        }
        Err(error) => {
            log::error!("The script folder could not be opened: {error}");
            Err(IpcError::new(
                OPEN_FAILED,
                "The script folder could not be opened.",
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_folder_must_be_a_usable_setting() {
        let folder = std::env::temp_dir();
        assert_eq!(
            script_folder_setting(folder.clone()).unwrap(),
            folder.to_string_lossy()
        );
        let relative = script_folder_setting(PathBuf::from("scripts")).unwrap_err();
        assert_eq!(relative.code, INVALID_ARGUMENT);
        let long = std::env::temp_dir().join("a".repeat(2000));
        assert_eq!(
            script_folder_setting(long).unwrap_err().code,
            INVALID_ARGUMENT
        );
        let control = std::env::temp_dir().join("line\nbreak");
        assert_eq!(
            script_folder_setting(control).unwrap_err().code,
            INVALID_ARGUMENT
        );
    }

    #[test]
    fn one_dialog_at_a_time() {
        let first = DialogTurn::take().expect("no dialog is open");
        assert!(DialogTurn::take().is_none());
        drop(first);
        assert!(DialogTurn::take().is_some());
    }

    #[cfg(target_os = "macos")]
    fn bundle(info: &str) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let contents = root.path().join("Contents");
        std::fs::create_dir_all(&contents).unwrap();
        std::fs::write(contents.join("Info.plist"), info).unwrap();
        root
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_app_bundle_is_excluded_by_its_bundle_id() {
        let app = bundle(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.example.Vault</string>
</dict></plist>"#,
        );
        assert_eq!(app_identity(app.path()).unwrap(), "com.example.Vault");
        let nameless = bundle(r#"<?xml version="1.0"?><plist version="1.0"><dict/></plist>"#);
        assert_eq!(
            app_identity(nameless.path()),
            Err(AppIdentityError::NoBundleId)
        );
        let spaced = bundle(
            r#"<?xml version="1.0"?><plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string> com.example </string></dict></plist>"#,
        );
        assert_eq!(app_identity(spaced.path()), Err(AppIdentityError::Unusable));
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(
            app_identity(folder.path()),
            Err(AppIdentityError::NoBundleId)
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_bundle_id_must_be_reverse_dns_characters() {
        for id in [
            "com.example/Vault",
            "com.example Vault",
            "com.\u{202e}example",
        ] {
            let app = bundle(&format!(
                r#"<?xml version="1.0"?><plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{id}</string></dict></plist>"#
            ));
            assert_eq!(
                app_identity(app.path()),
                Err(AppIdentityError::Unusable),
                "{id}"
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_info_plist_that_is_not_a_small_file_is_not_read() {
        let folder_plist = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder_plist.path().join("Contents").join("Info.plist")).unwrap();
        assert_eq!(
            app_identity(folder_plist.path()),
            Err(AppIdentityError::NoBundleId)
        );
        let large = tempfile::tempdir().unwrap();
        let contents = large.path().join("Contents");
        std::fs::create_dir_all(&contents).unwrap();
        std::fs::File::create(contents.join("Info.plist"))
            .unwrap()
            .set_len(crate::bundle_plist::MAX_PLIST_BYTES + 1)
            .unwrap();
        assert_eq!(
            app_identity(large.path()),
            Err(AppIdentityError::NoBundleId)
        );
    }

    #[cfg(windows)]
    #[test]
    fn an_executable_is_excluded_by_its_file_name() {
        assert_eq!(
            app_identity(Path::new(r"C:\Program Files\Vault\Vault.exe")).unwrap(),
            "Vault.exe"
        );
        assert_eq!(
            app_identity(Path::new(r"C:\Tools\vault.cmd")),
            Err(AppIdentityError::Unusable)
        );
    }
}
