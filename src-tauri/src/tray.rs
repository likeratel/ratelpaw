//! Menu bar / system tray icon and its menu.

use tauri::{
    image::Image,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    App, AppHandle, Manager, Wry,
};

use crate::{launcher::Locale, locale::Text, panel, settings_window, state::AppState, task};

pub const TRAY_ID: &str = "ratelpaw-tray";
const TOOLTIP: &str = "ratelpaw";
const MENU_OPEN: &str = "open-panel";
const MENU_SETTINGS: &str = "open-settings";
const MENU_QUIT: &str = "quit";

/// Black glyph with alpha, used as a macOS template image so it follows the
/// menu bar appearance. Other platforms use the colour app icon.
#[cfg(target_os = "macos")]
const MENU_BAR_TEMPLATE_ICON: &[u8] = include_bytes!("../icons/tray@2x.png");

/// The menu's items, kept to retitle them when the language changes.
struct TrayItems([(MenuItem<Wry>, Text); 3]);

/// Builds the tray icon with its menu in the language of the settings
/// (`Settings.language`); `set_language` follows later changes.
pub fn build(app: &App) -> tauri::Result<()> {
    let language = app.state::<AppState>().locale();
    let item =
        |id: &str, text: Text| MenuItem::with_id(app, id, text.get(language), true, None::<&str>);
    let open = item(MENU_OPEN, Text::OpenPanel)?;
    let settings = item(MENU_SETTINGS, Text::Settings)?;
    let quit = item(MENU_QUIT, Text::Quit)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(TOOLTIP)
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(handle_menu_event);
    if let Some(icon) = tray_icon(app)? {
        tray = tray.icon(icon).icon_as_template(cfg!(target_os = "macos"));
    }
    tray.build(app)?;
    app.manage(TrayItems([
        (open, Text::OpenPanel),
        (settings, Text::Settings),
        (quit, Text::Quit),
    ]));
    Ok(())
}

/// Retitles the menu's items in `locale`.
pub fn set_language(app: &AppHandle, locale: Locale) {
    let Some(items) = app.try_state::<TrayItems>() else {
        return;
    };
    for (item, text) in &items.0 {
        if let Err(error) = item.set_text(text.get(locale)) {
            log::warn!("A menu item could not be retitled: {error}");
        }
    }
}

fn tray_icon(app: &App) -> tauri::Result<Option<Image<'static>>> {
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        Image::from_bytes(MENU_BAR_TEMPLATE_ICON).map(Some)
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(app
            .default_window_icon()
            .map(|icon| icon.clone().to_owned()))
    }
}

fn handle_menu_event(app: &AppHandle, event: MenuEvent) {
    let app = app.clone();
    match event.id().as_ref() {
        MENU_OPEN => task::dispatch("Opening the panel", async move { panel::show(&app).await }),
        MENU_SETTINGS => task::dispatch("Opening settings", async move {
            settings_window::open(&app).await
        }),
        MENU_QUIT => app.exit(0),
        _ => {}
    }
}
