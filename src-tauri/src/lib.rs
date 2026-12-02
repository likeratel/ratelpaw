mod browsers;
#[cfg(target_os = "macos")]
mod bundle_plist;
mod clipboard;
mod commands;
mod error;
mod geometry;
mod input_source;
mod launcher;
mod locale;
mod panel;
mod permission_window;
mod platform;
mod preferences;
mod quicklink;
mod scripts;
mod settings;
mod settings_commands;
mod settings_window;
mod shortcuts;
mod state;
mod store;
mod task;
mod translator;
mod tray;
mod web_search;
mod window;

use std::sync::Arc;

use tauri::{
    http::{Response, StatusCode},
    App, AppHandle, Manager, RunEvent, WindowEvent,
};

use crate::{
    clipboard::{scheme as clipboard_scheme, store::Store as ClipboardStore, ClipboardHistory},
    launcher::{
        address::Addresses,
        apps::{AppIndex, Apps},
        bookmarks::Bookmarks,
        builtin::BuiltinCommands,
        calculator::Calculator,
        files::Files,
        icons::{self, IconCache},
        quicklinks::Quicklinks,
        scripts::Scripts,
        system_settings::SystemSettings,
        translate::Translate,
        usage::Usage,
        web::WebSearch,
        window_commands::WindowCommands,
        Provider, Registry,
    },
    scripts::RunningScripts,
    settings::{Settings, ShortcutAction},
    shortcuts::ShortcutRegistry,
    state::AppState,
    store::LoadOutcome,
};

const AUTOSTART_ARGUMENT: &str = "--autostart";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let result = tauri::Builder::default()
        // Must be first so a second launch exits before other plugins start.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            on_second_instance(app)
        }))
        .plugin(log_plugin())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg(AUTOSTART_ARGUMENT)
                .build(),
        )
        .plugin(shortcuts::plugin())
        // Used by the core only (`settings_commands`); no capability lets
        // the web UI call it.
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol(icons::SCHEME, |context, request, responder| {
            let app = context.app_handle().clone();
            let path = request.uri().path().to_owned();
            // Rendering an icon touches the disk and AppKit: off the main thread.
            tauri::async_runtime::spawn_blocking(move || {
                let response = match app.try_state::<IconCache>() {
                    Some(cache) => cache.respond(&path),
                    None => {
                        let mut response = Response::new(Vec::new());
                        *response.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
                        response
                    }
                };
                responder.respond(response);
            });
        })
        .register_asynchronous_uri_scheme_protocol(
            clipboard_scheme::SCHEME,
            |context, request, responder| {
                let app = context.app_handle().clone();
                let path = request.uri().path().to_owned();
                // Reads SQLite: off the main thread.
                tauri::async_runtime::spawn_blocking(move || {
                    let history = app.try_state::<Arc<ClipboardHistory>>();
                    let history = history.as_ref().map(|history| history.as_ref());
                    responder.respond(clipboard_scheme::respond(history, &path));
                });
            },
        )
        .setup(|app| {
            setup(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::Focused(false) = event {
                if panel::is_panel(window.label()) {
                    panel::hide_after_blur(window.app_handle(), window);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::search,
            commands::run_result,
            commands::reveal_result,
            commands::hide_panel,
            commands::save_settings,
            commands::open_settings,
            commands::quit_app,
            commands::list_input_sources,
            commands::accessibility_status,
            commands::open_accessibility_settings,
            commands::close_permission_window,
            commands::bookmark_access_status,
            commands::open_full_disk_access_settings,
            commands::restart_app,
            clipboard::commands::clipboard_list,
            clipboard::commands::clipboard_copy,
            clipboard::commands::clipboard_delete,
            clipboard::commands::clipboard_clear,
            clipboard::commands::set_clipboard_recording,
            settings_commands::choose_script_folder,
            settings_commands::choose_excluded_app,
            settings_commands::open_script_folder,
        ])
        .build(tauri::generate_context!());
    match result {
        Ok(app) => app.run(keep_running_without_windows),
        Err(error) => {
            eprintln!("RatelPaw could not start: {error}");
            std::process::exit(1);
        }
    }
}

/// Closing the settings window must not quit a tray app. An explicit quit
/// carries an exit code and passes. On macOS, opening the running app again
/// from Finder or Spotlight arrives as `Reopen`, not as a second instance.
fn keep_running_without_windows(app: &AppHandle, event: RunEvent) {
    match event {
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        // Quit, restart and the tray's Quit all end here, on the main
        // thread, before the process exits or restarts.
        RunEvent::Exit => input_source::restore_before_exit(app),
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => on_second_instance(app),
        _ => {}
    }
}

fn log_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_log::Builder::new()
        .level(log::LevelFilter::Info)
        .targets([
            tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
            tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir { file_name: None }),
        ])
        .build()
}

fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    // No Dock icon; the bundle's Info.plist also sets LSUIElement.
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    let settings_path = store::settings_path(&app.path().app_config_dir()?);
    let (settings, trusted, dropped_quicklinks) = load_settings(&settings_path);
    let shortcuts = settings.shortcuts.clone();
    let history = Arc::new(build_clipboard_history(app, &settings, trusted)?);
    let (registry, icons) = build_launcher(app, &settings)?;
    let state = AppState::new(settings_path, settings, trusted);
    state.set_dropped_quicklinks(dropped_quicklinks);
    app.manage(state);
    history.watch();
    app.manage(history);
    app.manage(ShortcutRegistry::default());
    app.manage(window::WindowMemory::default());
    app.manage(RunningScripts::default());
    app.manage(input_source::InputSourceState::default());
    // The app index is built in the background; searches work meanwhile.
    registry.refresh_in_background(true);
    app.manage(registry);
    app.manage(icons);
    tray::build(app)?;
    panel::create(app)?;
    if shortcuts::register_at_launch(app.handle(), &shortcuts) {
        // Without the panel's shortcut the user needs to see why.
        open_settings(app.handle(), "Opening settings for a shortcut problem");
    }
    Ok(())
}

/// The result providers: built-in commands, window commands, apps, script
/// commands, quicklinks, translation, the calculator, web addresses, browser bookmarks,
/// files and (after all of them) web search. The script, quicklink and web search providers are
/// also managed on their own, so saving settings can update them. Bookmarks
/// too, for the bookmark access notice; the first time they are read, a
/// refusal (macOS: no Full Disk Access) opens that notice.
fn build_launcher(
    app: &App,
    settings: &Settings,
) -> Result<(Registry, IconCache), Box<dyn std::error::Error>> {
    let paths = app.path();
    let home = paths.home_dir().ok();
    let user_folders = [
        paths.desktop_dir(),
        paths.document_dir(),
        paths.download_dir(),
    ]
    .into_iter()
    .filter_map(Result::ok)
    .collect();
    let app_index = Arc::new(AppIndex::default());
    let default_scripts = paths.app_data_dir()?.join(scripts::DEFAULT_FOLDER_NAME);
    scripts::create_default_folder(&default_scripts);
    let shared_roots = shared_folders(paths.download_dir().ok(), home.as_deref());
    let script_provider = Arc::new(
        Scripts::new(default_scripts, settings.scripts.folder.as_deref())
            .with_shared_roots(shared_roots),
    );
    let quicklinks = Arc::new(Quicklinks::new(settings.quicklinks.clone()));
    let translate =
        Arc::new(Translate::new(settings.translator).yielding_to(Arc::clone(&quicklinks)));
    let usage = Arc::new(Usage::load(&paths.app_data_dir()?));
    let web = Arc::new(WebSearch::for_platform(
        settings.web_search.clone(),
        Arc::clone(&usage),
    ));
    let bookmarks = Arc::new(Bookmarks::for_platform(home.clone()));
    let handle = app.handle().clone();
    bookmarks.on_first_read(Box::new(move |blocked| {
        if blocked {
            task::dispatch("Opening the bookmark access notice", async move {
                permission_window::open_bookmarks_at_launch(&handle).await
            });
        }
    }));
    let mut providers: Vec<Arc<dyn Provider>> = vec![
        Arc::new(BuiltinCommands),
        Arc::new(WindowCommands),
        Arc::new(Apps::for_platform(Arc::clone(&app_index), home.clone())),
        Arc::new(SystemSettings::for_platform()),
        Arc::clone(&script_provider) as Arc<dyn Provider>,
        Arc::clone(&quicklinks) as Arc<dyn Provider>,
        Arc::clone(&translate) as Arc<dyn Provider>,
        Arc::new(Calculator),
        Arc::new(Addresses::new()),
        Arc::clone(&bookmarks) as Arc<dyn Provider>,
    ];
    app.manage(script_provider);
    app.manage(quicklinks);
    app.manage(translate);
    if let Some(files) = Files::for_platform(home, user_folders) {
        providers.push(Arc::new(files));
    }
    providers.push(Arc::clone(&web) as Arc<dyn Provider>);
    let registry = Registry::with_usage(providers, usage)?;
    let icons = IconCache::for_platform(paths.app_cache_dir()?.join("icons"), app_index)
        .with_source(Arc::clone(&web) as Arc<dyn icons::IconSource>)
        .with_source(Arc::clone(&bookmarks) as Arc<dyn icons::IconSource>);
    app.manage(web);
    // The bookmark access notice checks access through it.
    app.manage(bookmarks);
    Ok((registry, icons))
}

/// Folders where files arrive that the user did not write on this
/// computer: Downloads, the folder every account shares, and folders a sync
/// service fills from other devices and shared folders (iCloud Drive, the
/// File Provider folders of Google Drive, OneDrive and others, Dropbox).
fn shared_folders(
    downloads: Option<std::path::PathBuf>,
    home: Option<&std::path::Path>,
) -> Vec<std::path::PathBuf> {
    let mut folders: Vec<std::path::PathBuf> = downloads.into_iter().collect();
    if let Some(home) = home {
        folders.push(home.join("Dropbox"));
        #[cfg(target_os = "macos")]
        folders.extend([
            home.join("Library").join("Mobile Documents"),
            home.join("Library").join("CloudStorage"),
        ]);
    }
    #[cfg(target_os = "macos")]
    folders.push("/Users/Shared".into());
    #[cfg(windows)]
    folders.extend(
        [
            "PUBLIC",
            "OneDrive",
            "OneDriveConsumer",
            "OneDriveCommercial",
        ]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(std::path::PathBuf::from),
    );
    folders
}

/// Opens the history database in the app data dir. If it cannot be opened
/// (damaged, no disk space) the app still starts; the panel reports the
/// history as unavailable and the file is left alone for the user.
fn build_clipboard_history(
    app: &App,
    settings: &Settings,
    retention_trusted: bool,
) -> Result<ClipboardHistory, Box<dyn std::error::Error>> {
    let directory = app.path().app_data_dir()?;
    let store = match ClipboardStore::open(&directory) {
        Ok(store) => Some(store),
        Err(error) => {
            log::error!("Clipboard history could not be opened: {error}");
            None
        }
    };
    Ok(ClipboardHistory::new(
        store,
        clipboard::system(),
        settings.clipboard.clone(),
        retention_trusted,
    ))
}

/// The settings, whether they are the user's (rather than defaults
/// standing in for a file that could not be used), and how many stored
/// quicklinks had to be left out.
fn load_settings(path: &std::path::Path) -> (Settings, bool, usize) {
    let (settings, outcome) = store::load(path);
    let trusted = matches!(
        outcome,
        LoadOutcome::Loaded | LoadOutcome::LoadedWithoutQuicklinks(_) | LoadOutcome::Missing
    );
    let mut dropped_quicklinks = 0;
    match outcome {
        LoadOutcome::Loaded => log::info!("Settings loaded."),
        LoadOutcome::LoadedWithoutQuicklinks(positions) => {
            // Positions only: a link's URL can hold private text.
            log::warn!(
                "Settings loaded without {} quicklinks that could not be used (positions {positions:?}).",
                positions.len()
            );
            dropped_quicklinks = positions.len();
        }
        LoadOutcome::Missing => log::info!("No settings file yet; using defaults."),
        LoadOutcome::Unreadable(reason) => {
            log::error!("Settings could not be read, using defaults: {reason}")
        }
        LoadOutcome::Corrupt(reason) => {
            log::error!("Settings file is damaged, using defaults: {reason}")
        }
        LoadOutcome::Invalid(reason) => {
            log::error!("Settings are out of range, using defaults: {reason}")
        }
    }
    (settings, trusted, dropped_quicklinks)
}

fn open_settings(app: &AppHandle, context: &'static str) {
    let app = app.clone();
    task::dispatch(context, async move { settings_window::open(&app).await });
}

/// A second launch shows the panel, or Settings while the panel's shortcut
/// is taken so the user sees why the shortcut does nothing.
fn on_second_instance(app: &AppHandle) {
    let unavailable = app.state::<ShortcutRegistry>().unavailable();
    if !unavailable.contains(&ShortcutAction::TogglePanel) {
        let app = app.clone();
        task::dispatch("Opening the panel for a second launch", async move {
            panel::show(&app).await
        });
    } else {
        open_settings(app, "Opening settings for a second launch");
    }
}
