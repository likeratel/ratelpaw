//! What running a result does. Every side effect a result can have is a
//! variant here and is carried out by `execute`, so it can be reviewed in one
//! place. Variants must use OS APIs or argument lists, never a shell command
//! string.

use std::{path::PathBuf, sync::Arc, time::Duration};

use tauri::{AppHandle, Manager};

use crate::{
    browsers::Browser,
    clipboard::ClipboardHistory,
    error::{IpcError, IpcResult, CLIPBOARD_FAILED, OPEN_FAILED},
    panel::{self, FocusReturn, PanelMode},
    permission_window::{self, Notice},
    platform, quicklink,
    scripts::{self, ScriptCall, ScriptOutput},
    settings_window,
    window::{self, WindowCommand},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Action {
    OpenSettings,
    Restart,
    Quit,
    /// Opens an app, shortcut or file with its default handler.
    Open(PathBuf),
    /// Shows the item selected in Finder or Explorer.
    Reveal(PathBuf),
    /// Switches the panel to clipboard history; the panel stays open.
    ShowClipboardHistory,
    /// Switches the panel to file mode; the panel stays open.
    ShowFileSearch,
    /// Arranges the focused window of the app that was in front before the
    /// panel opened. Hides the panel itself (see `window::run_from_panel`).
    Window(WindowCommand),
    /// Runs a script from the script folder; decides about the panel itself
    /// (see `scripts::run_from_panel`).
    Script(ScriptCall),
    /// A quicklink before its query is known; `bind` turns it into `OpenUrl`.
    Quicklink {
        name: String,
        template: String,
    },
    /// Opens a checked `http`, `https` or `mailto` URL in its default app.
    OpenUrl(String),
    /// A web search: the URL the core built when the item was shown, opened
    /// in `browser`, or with the system's default when that is None (the
    /// default browser could not be determined).
    WebSearch {
        url: String,
        browser: Option<Browser>,
    },
    /// Opens a system settings pane: one of the fixed URIs of
    /// `system_settings` (`x-apple.systempreferences:` or `ms-settings:`),
    /// handed to the OS opener, never to a browser.
    OpenSystemSettings(&'static str),
    /// Starts the screen saver shortly after the panel hides (see
    /// `SCREEN_SAVER_DELAY`).
    StartScreenSaver,
    /// Puts text on the clipboard (a calculation's result); nothing is
    /// pasted, so the user pastes it wherever they want.
    CopyText(String),
    /// Opens the bookmark access notice (macOS: how to turn on Full Disk
    /// Access), which takes the focus.
    OpenBookmarkAccessNotice,
}

impl Action {
    /// Whether the app that was in front before the panel opened gets the
    /// focus back when the panel hides for this action.
    pub fn focus_after(&self) -> FocusReturn {
        match self {
            // Another window takes the focus: settings, the opened app,
            // Finder or Explorer.
            Self::OpenSettings
            | Self::Open(_)
            | Self::Reveal(_)
            | Self::Quicklink { .. }
            | Self::OpenUrl(_)
            | Self::OpenSystemSettings(_)
            | Self::WebSearch { .. }
            | Self::OpenBookmarkAccessNotice => FocusReturn::Keep,
            // The screen saver is not a window to type into: the previous
            // app gets the keys back, under the screen saver and after it.
            Self::StartScreenSaver
            | Self::Restart
            | Self::Quit
            | Self::ShowClipboardHistory
            | Self::ShowFileSearch
            | Self::Window(_)
            | Self::Script(_)
            | Self::CopyText(_) => FocusReturn::Restore,
        }
    }

    /// Whether the panel stays open after running this action.
    pub fn keeps_panel_open(&self) -> bool {
        matches!(self, Self::ShowClipboardHistory | Self::ShowFileSearch)
    }

    /// Whether `execute` hides the panel itself (and gives the previous app
    /// the focus back), so the caller must not hide it again: by then the
    /// user may have opened it anew.
    pub fn hides_panel_itself(&self) -> bool {
        matches!(self, Self::Window(_) | Self::Script(_))
    }

    /// The secondary action ("Show in Finder/Explorer"), if this has one.
    pub fn reveal(&self) -> Option<Self> {
        match self {
            Self::Open(path) => Some(Self::Reveal(path.clone())),
            Self::Script(call) => Some(Self::Reveal(call.path())),
            _ => None,
        }
    }

    /// This action run with `argument` (the text typed in the panel's
    /// argument field, or after a quicklink's keyword). A script takes one
    /// if its header declares it; a quicklink with `{query}` needs one, and
    /// one without takes none; nothing else takes an argument.
    pub fn bind(self, argument: Option<String>) -> Result<Self, String> {
        match (self, argument) {
            (Self::Script(call), argument) if call.takes_argument => {
                Ok(Self::Script(ScriptCall { argument, ..call }))
            }
            (Self::Quicklink { template, .. }, argument) => {
                let needs_query = template.contains(quicklink::QUERY_PLACEHOLDER);
                let query = match (needs_query, argument) {
                    (true, Some(query)) if !query.trim().is_empty() => Some(query),
                    (true, _) => return Err("This quicklink needs a query.".into()),
                    (false, None) => None,
                    (false, Some(_)) => return Err("This quicklink takes no query.".into()),
                };
                quicklink::build_url(&template, query.as_deref()).map(Self::OpenUrl)
            }
            (action, None) => Ok(action),
            (_, Some(_)) => Err("This result takes no argument.".into()),
        }
    }
}

/// Carries out `action` while the panel is still open; the caller hides it
/// afterwards, so a failure can be shown in the panel. An action that needs
/// the previous app in front (arranging its window) hides it first, and
/// shows it again if it fails (`hides_panel_itself`). An output-mode script
/// answers with its output.
pub async fn execute(app: &AppHandle, action: &Action) -> IpcResult<Option<ScriptOutput>> {
    let done = match action {
        Action::Script(call) => return scripts::run_from_panel(app, call).await,
        Action::OpenSettings => settings_window::open(app).await,
        Action::Restart => {
            log::info!("Restarting at the user's request.");
            // Exits through the event loop first, so plugins (single
            // instance) clean up before the new process starts.
            app.request_restart();
            Ok(())
        }
        Action::Quit => {
            log::info!("Quitting at the user's request.");
            app.exit(0);
            Ok(())
        }
        Action::Open(path) => {
            let path = path.clone();
            run_blocking("The item could not be opened", move || {
                platform::open_path(&path)
            })
            .await
        }
        Action::ShowClipboardHistory => {
            panel::request_mode(app, PanelMode::Clipboard).await;
            Ok(())
        }
        Action::ShowFileSearch => {
            panel::request_mode(app, PanelMode::Files).await;
            Ok(())
        }
        Action::Window(command) => window::run_from_panel(app, *command).await,
        Action::Reveal(path) => {
            let path = path.clone();
            run_blocking("The item could not be shown in its folder", move || {
                platform::reveal_path(&path)
            })
            .await
        }
        Action::OpenUrl(url) => open_url(url).await,
        Action::OpenSystemSettings(target) => {
            let target = *target;
            run_blocking("The settings could not be opened", move || {
                platform::open_url(target)
            })
            .await
        }
        Action::WebSearch { url, browser } => open_web_search(url, browser.as_ref()).await,
        Action::StartScreenSaver => {
            // Checked while the panel can still say what is missing.
            run_blocking(
                "No screen saver is available",
                platform::screen_saver_available,
            )
            .await?;
            start_screen_saver_later();
            Ok(())
        }
        Action::CopyText(text) => copy_text(app, text).await,
        Action::OpenBookmarkAccessNotice => permission_window::open(app, Notice::Bookmarks).await,
        Action::Quicklink { name, .. } => {
            log::error!("Quicklink {name} was run without being bound to its query.");
            Err(IpcError::new(OPEN_FAILED, "The link could not be opened."))
        }
    };
    done.map(|()| None)
}

/// How long the screen saver waits to start. The panel hides as soon as
/// `execute` returns; the wait lets the Enter key that ran the command come
/// back up first, so releasing it does not end the screen saver at once.
const SCREEN_SAVER_DELAY: Duration = Duration::from_millis(500);

/// Starts the screen saver in the background after `SCREEN_SAVER_DELAY`.
/// By then the panel is gone, so a failure can only be logged.
fn start_screen_saver_later() {
    tauri::async_runtime::spawn(async {
        tokio::time::sleep(SCREEN_SAVER_DELAY).await;
        // `run_blocking` logs the failure; there is no panel left to show it.
        let _ = run_blocking(
            "The screen saver could not be started",
            platform::start_screen_saver,
        )
        .await;
    });
}

/// Checked when it was built; checked again right before the OS gets it,
/// so no other kind of URL can reach the OS from here.
async fn open_url(url: &str) -> IpcResult<()> {
    let url = quicklink::checked_url(url).map_err(|reason| {
        log::error!("A URL was refused: {reason}");
        IpcError::new(OPEN_FAILED, "The link could not be opened.")
    })?;
    run_blocking("The link could not be opened", move || {
        platform::open_url(&url)
    })
    .await
}

/// A web search URL is an `http` or `https` link, checked again before the
/// OS gets it; it opens in the chosen browser, or the default one.
async fn open_web_search(url: &str, browser: Option<&Browser>) -> IpcResult<()> {
    let refused = |reason: String| {
        log::error!("A web search URL was refused: {reason}");
        IpcError::new(OPEN_FAILED, "The search could not be opened.")
    };
    let url = quicklink::checked_url(url).map_err(refused)?;
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(refused("not a web link".into()));
    }
    let summary = "The search could not be opened";
    match browser.cloned() {
        Some(browser) => run_blocking(summary, move || platform::open_url_in(&url, &browser)).await,
        None => run_blocking(summary, move || platform::open_url(&url)).await,
    }
}

/// Writes the clipboard through the clipboard history's system, off the
/// async runtime. The history records it like any other copy.
async fn copy_text(app: &AppHandle, text: &str) -> IpcResult<()> {
    let history = Arc::clone(&app.state::<Arc<ClipboardHistory>>());
    let text = text.to_owned();
    let written = tauri::async_runtime::spawn_blocking(move || history.write_text(&text)).await;
    match written {
        Ok(Ok(())) => Ok(()),
        // `write_text` logged the detail.
        Ok(Err(_)) => Err(IpcError::new(
            CLIPBOARD_FAILED,
            "The result could not be copied.",
        )),
        Err(error) => {
            log::error!("The result could not be copied: {error}");
            Err(IpcError::new(
                CLIPBOARD_FAILED,
                "The result could not be copied.",
            ))
        }
    }
}

/// Runs an OS call off the async runtime. The detail (which may hold a
/// path) is logged; the user sees `summary`.
async fn run_blocking(
    summary: &'static str,
    task: impl FnOnce() -> std::io::Result<()> + Send + 'static,
) -> IpcResult<()> {
    let outcome = tauri::async_runtime::spawn_blocking(task).await;
    let failure = match outcome {
        Ok(Ok(())) => return Ok(()),
        Ok(Err(error)) => error.to_string(),
        Err(error) => error.to_string(),
    };
    log::error!("{summary}: {failure}");
    Err(IpcError::new(OPEN_FAILED, format!("{summary}.")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_hands_focus_to_the_new_window() {
        assert_eq!(Action::OpenSettings.focus_after(), FocusReturn::Keep);
        assert_eq!(Action::Quit.focus_after(), FocusReturn::Restore);
        assert_eq!(Action::Restart.focus_after(), FocusReturn::Restore);
        assert_eq!(
            Action::OpenBookmarkAccessNotice.focus_after(),
            FocusReturn::Keep
        );
        let open = Action::Open(PathBuf::from("/Applications/Safari.app"));
        assert_eq!(open.focus_after(), FocusReturn::Keep);
        assert_eq!(
            open.reveal().map(|reveal| reveal.focus_after()),
            Some(FocusReturn::Keep)
        );
    }

    #[test]
    fn only_mode_switches_keep_the_panel_open() {
        for switch in [Action::ShowClipboardHistory, Action::ShowFileSearch] {
            assert!(switch.keeps_panel_open(), "{switch:?}");
            assert!(!switch.hides_panel_itself(), "{switch:?}");
            assert_eq!(switch.reveal(), None);
        }
        let window = Action::Window(WindowCommand::LeftHalf);
        assert!(!window.keeps_panel_open());
        assert!(window.hides_panel_itself());
        assert_eq!(window.reveal(), None);
        assert!(!Action::ShowClipboardHistory.hides_panel_itself());
        for action in [
            Action::OpenSettings,
            Action::Quit,
            Action::Restart,
            Action::Open(PathBuf::from("/Applications/Safari.app")),
        ] {
            assert!(!action.keeps_panel_open(), "{action:?}");
        }
    }

    fn script(takes_argument: bool) -> ScriptCall {
        ScriptCall {
            folder: PathBuf::from("/Users/me/scripts"),
            file_name: "hello.sh".into(),
            title: "Hello".into(),
            mode: scripts::header::Mode::Output,
            timeout: std::time::Duration::from_secs(30),
            takes_argument,
            argument: None,
        }
    }

    fn quicklink(template: &str) -> Action {
        Action::Quicklink {
            name: "Search".into(),
            template: template.into(),
        }
    }

    #[test]
    fn binds_arguments_only_where_they_belong() {
        let bound = Action::Script(script(true))
            .bind(Some("world".into()))
            .unwrap();
        assert_eq!(
            bound,
            Action::Script(ScriptCall {
                argument: Some("world".into()),
                ..script(true)
            })
        );
        assert_eq!(
            Action::Script(script(true)).bind(None),
            Ok(Action::Script(script(true)))
        );
        assert!(Action::Script(script(false))
            .bind(Some("x".into()))
            .is_err());
        assert_eq!(
            Action::Script(script(false)).bind(None),
            Ok(Action::Script(script(false)))
        );
        assert!(Action::Quit.bind(Some("x".into())).is_err());
        assert_eq!(Action::Quit.bind(None), Ok(Action::Quit));
    }

    #[test]
    fn a_quicklink_becomes_a_checked_url() {
        let search = quicklink("https://example.com/search?q={query}");
        assert_eq!(
            search.clone().bind(Some("a b&c".into())),
            Ok(Action::OpenUrl(
                "https://example.com/search?q=a%20b%26c".into()
            ))
        );
        assert!(search.clone().bind(None).is_err());
        assert!(search.bind(Some("  ".into())).is_err());
        let plain = quicklink("https://example.com/inbox");
        assert_eq!(
            plain.clone().bind(None),
            Ok(Action::OpenUrl("https://example.com/inbox".into()))
        );
        assert!(plain.bind(Some("x".into())).is_err());
        // A template that slipped past validation is still refused.
        assert!(quicklink("javascript:alert(1)").bind(None).is_err());
        let opened = Action::OpenUrl("https://example.com".into());
        assert_eq!(opened.focus_after(), FocusReturn::Keep);
        assert_eq!(opened.reveal(), None);
    }

    #[test]
    fn a_web_search_takes_no_argument_and_hands_focus_to_the_browser() {
        let search = Action::WebSearch {
            url: "https://www.google.com/search?q=rust".into(),
            browser: None,
        };
        assert_eq!(search.focus_after(), FocusReturn::Keep);
        assert_eq!(search.reveal(), None);
        assert!(!search.keeps_panel_open());
        assert!(!search.hides_panel_itself());
        assert_eq!(search.clone().bind(None), Ok(search.clone()));
        // The query was bound when the item was shown; nothing replaces it.
        assert!(search.bind(Some("other".into())).is_err());
    }

    #[test]
    fn the_screen_saver_gives_the_focus_back_and_closes_the_panel() {
        let action = Action::StartScreenSaver;
        assert_eq!(action.focus_after(), FocusReturn::Restore);
        assert!(!action.keeps_panel_open());
        assert!(!action.hides_panel_itself());
        assert_eq!(action.reveal(), None);
        assert_eq!(action.clone().bind(None), Ok(action.clone()));
        assert!(action.bind(Some("x".into())).is_err());
    }

    #[test]
    fn copying_text_gives_the_focus_back_and_closes_the_panel() {
        let action = Action::CopyText("521570".into());
        assert_eq!(action.focus_after(), FocusReturn::Restore);
        assert!(!action.keeps_panel_open());
        assert!(!action.hides_panel_itself());
        assert_eq!(action.reveal(), None);
        assert_eq!(action.clone().bind(None), Ok(action.clone()));
        assert!(action.bind(Some("x".into())).is_err());
    }

    #[test]
    fn scripts_decide_about_the_panel_and_reveal_their_file() {
        let action = Action::Script(script(false));
        assert!(action.hides_panel_itself());
        assert!(!action.keeps_panel_open());
        assert_eq!(
            action.reveal(),
            Some(Action::Reveal(PathBuf::from("/Users/me/scripts/hello.sh")))
        );
    }

    #[test]
    fn only_items_with_a_location_can_be_revealed() {
        let path = PathBuf::from("/Users/me/notes.txt");
        assert_eq!(
            Action::Open(path.clone()).reveal(),
            Some(Action::Reveal(path.clone()))
        );
        assert_eq!(Action::Reveal(path).reveal(), None);
        assert_eq!(Action::Quit.reveal(), None);
    }
}
