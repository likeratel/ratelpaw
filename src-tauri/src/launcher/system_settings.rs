//! The system's settings panes as a provider (`setting:<key>`).
//!
//! A curated list per platform: System Settings panes on macOS
//! (`x-apple.systempreferences:<pane id>`, each id checked against the
//! extensions installed with macOS 27), Settings pages on Windows
//! (`ms-settings:` URIs). A row is found by its English or Korean title or
//! one of its keywords, and titled in the app's language. Running it hands
//! the pane's fixed URI to the OS opener, never to a browser; only the
//! targets listed here can be opened, by result id like any other row.

use super::{action::Action, Candidate, Locale, Provider, Query, ResultKind};

pub const PROVIDER_ID: &str = "setting";

pub struct Pane {
    pub key: &'static str,
    pub title_en: &'static str,
    pub title_ko: &'static str,
    /// Extra words that find the pane, in either language.
    pub keywords: &'static [&'static str],
    /// The URI handed to the OS opener.
    pub target: &'static str,
}

impl Pane {
    fn title(&self, locale: Locale) -> &'static str {
        match locale {
            Locale::En => self.title_en,
            Locale::Ko => self.title_ko,
        }
    }
}

macro_rules! pane {
    ($key:literal, $en:literal, $ko:literal, [$($word:literal),* $(,)?], $target:expr) => {
        Pane {
            key: $key,
            title_en: $en,
            title_ko: $ko,
            keywords: &[$($word),*],
            target: $target,
        }
    };
}

macro_rules! mac {
    ($id:literal) => {
        concat!("x-apple.systempreferences:", $id)
    };
}

macro_rules! win {
    ($page:literal) => {
        concat!("ms-settings:", $page)
    };
}

/// macOS 13 and later. Every pane id is the bundle id of an extension in
/// `/System/Library/ExtensionKit/Extensions` (checked on macOS 27).
pub const MACOS_PANES: &[Pane] = &[
    pane!(
        "system-settings",
        "System Settings",
        "시스템 설정",
        ["preferences", "settings", "환경설정", "설정"],
        mac!("")
    ),
    pane!(
        "wifi",
        "Wi-Fi",
        "Wi-Fi",
        ["wifi", "wireless", "와이파이", "무선"],
        mac!("com.apple.wifi-settings-extension")
    ),
    pane!(
        "bluetooth",
        "Bluetooth",
        "Bluetooth",
        ["bluetooth", "블루투스"],
        mac!("com.apple.BluetoothSettings")
    ),
    pane!(
        "network",
        "Network",
        "네트워크",
        ["ethernet", "vpn", "proxy", "dns", "인터넷", "이더넷"],
        mac!("com.apple.Network-Settings.extension")
    ),
    pane!(
        "displays",
        "Displays",
        "디스플레이",
        [
            "display",
            "monitor",
            "resolution",
            "night shift",
            "모니터",
            "해상도",
            "화면"
        ],
        mac!("com.apple.Displays-Settings.extension")
    ),
    pane!(
        "sound",
        "Sound",
        "사운드",
        [
            "volume",
            "audio",
            "speaker",
            "microphone",
            "소리",
            "볼륨",
            "스피커",
            "마이크"
        ],
        mac!("com.apple.Sound-Settings.extension")
    ),
    pane!(
        "notifications",
        "Notifications",
        "알림",
        ["notification", "alerts", "알림 센터"],
        mac!("com.apple.Notifications-Settings.extension")
    ),
    pane!(
        "focus",
        "Focus",
        "집중 모드",
        ["do not disturb", "dnd", "방해 금지", "집중"],
        mac!("com.apple.Focus-Settings.extension")
    ),
    pane!(
        "screen-time",
        "Screen Time",
        "스크린 타임",
        ["parental", "usage", "사용 시간"],
        mac!("com.apple.Screen-Time-Settings.extension")
    ),
    pane!(
        "general",
        "General",
        "일반",
        ["general", "일반"],
        mac!("com.apple.systempreferences.GeneralSettings")
    ),
    pane!(
        "appearance",
        "Appearance",
        "화면 모드",
        [
            "dark mode",
            "light mode",
            "accent",
            "다크 모드",
            "라이트 모드",
            "테마"
        ],
        mac!("com.apple.Appearance-Settings.extension")
    ),
    pane!(
        "accessibility",
        "Accessibility",
        "손쉬운 사용",
        ["voiceover", "zoom", "접근성"],
        mac!("com.apple.Accessibility-Settings.extension")
    ),
    pane!(
        "control-center",
        "Control Center",
        "제어 센터",
        ["menu bar", "메뉴 막대"],
        mac!("com.apple.ControlCenter-Settings.extension")
    ),
    pane!(
        "siri",
        "Siri",
        "Siri",
        ["siri", "시리", "음성"],
        mac!("com.apple.Siri-Settings.extension")
    ),
    pane!(
        "spotlight",
        "Spotlight",
        "Spotlight",
        ["spotlight", "search", "스포트라이트", "검색"],
        mac!("com.apple.Spotlight-Settings.extension")
    ),
    pane!(
        "privacy-security",
        "Privacy & Security",
        "개인정보 보호 및 보안",
        [
            "privacy",
            "security",
            "permissions",
            "개인정보",
            "보안",
            "권한"
        ],
        mac!("com.apple.settings.PrivacySecurity.extension")
    ),
    pane!(
        "desktop-dock",
        "Desktop & Dock",
        "데스크탑 및 Dock",
        [
            "dock",
            "mission control",
            "hot corners",
            "stage manager",
            "데스크탑",
            "독"
        ],
        mac!("com.apple.Desktop-Settings.extension")
    ),
    pane!(
        "wallpaper",
        "Wallpaper",
        "배경화면",
        ["background", "desktop picture", "배경", "바탕화면"],
        mac!("com.apple.Wallpaper-Settings.extension")
    ),
    pane!(
        "battery",
        "Battery",
        "배터리",
        ["power", "energy", "sleep", "전원", "에너지", "절전"],
        mac!("com.apple.Battery-Settings.extension")
    ),
    pane!(
        "lock-screen",
        "Lock Screen",
        "잠금 화면",
        ["screen saver", "lock", "화면 보호기", "잠금"],
        mac!("com.apple.Lock-Screen-Settings.extension")
    ),
    pane!(
        "touch-id",
        "Touch ID & Password",
        "Touch ID 및 암호",
        ["fingerprint", "password", "지문", "암호", "비밀번호"],
        mac!("com.apple.Touch-ID-Settings.extension")
    ),
    pane!(
        "users-groups",
        "Users & Groups",
        "사용자 및 그룹",
        ["user", "account", "사용자", "계정"],
        mac!("com.apple.Users-Groups-Settings.extension")
    ),
    pane!(
        "internet-accounts",
        "Internet Accounts",
        "인터넷 계정",
        ["mail", "accounts", "메일", "계정"],
        mac!("com.apple.Internet-Accounts-Settings.extension")
    ),
    pane!(
        "game-center",
        "Game Center",
        "Game Center",
        ["games", "게임 센터", "게임"],
        mac!("com.apple.Game-Center-Settings.extension")
    ),
    pane!(
        "game-controllers",
        "Game Controllers",
        "게임 컨트롤러",
        ["controller", "gamepad", "컨트롤러", "게임패드"],
        mac!("com.apple.Game-Controller-Settings.extension")
    ),
    pane!(
        "wallet",
        "Wallet & Apple Pay",
        "지갑 및 Apple Pay",
        ["apple pay", "cards", "지갑", "카드"],
        mac!("com.apple.WalletSettingsExtension")
    ),
    pane!(
        "keyboard",
        "Keyboard",
        "키보드",
        [
            "input sources",
            "shortcuts",
            "dictation",
            "입력 소스",
            "단축키",
            "받아쓰기"
        ],
        mac!("com.apple.Keyboard-Settings.extension")
    ),
    pane!(
        "mouse",
        "Mouse",
        "마우스",
        ["mouse", "pointer", "scroll", "포인터", "스크롤"],
        mac!("com.apple.Mouse-Settings.extension")
    ),
    pane!(
        "trackpad",
        "Trackpad",
        "트랙패드",
        ["gestures", "tap to click", "제스처", "탭하여 클릭"],
        mac!("com.apple.Trackpad-Settings.extension")
    ),
    pane!(
        "printers-scanners",
        "Printers & Scanners",
        "프린터 및 스캐너",
        ["printer", "scanner", "print", "프린터", "스캐너", "인쇄"],
        mac!("com.apple.Print-Scan-Settings.extension")
    ),
    pane!(
        "date-time",
        "Date & Time",
        "날짜 및 시간",
        ["clock", "time zone", "시계", "시간대", "날짜", "시간"],
        mac!("com.apple.Date-Time-Settings.extension")
    ),
    pane!(
        "language-region",
        "Language & Region",
        "언어 및 지역",
        ["language", "region", "locale", "언어", "지역"],
        mac!("com.apple.Localization-Settings.extension")
    ),
    pane!(
        "sharing",
        "Sharing",
        "공유",
        [
            "file sharing",
            "screen sharing",
            "remote login",
            "파일 공유",
            "화면 공유",
            "원격"
        ],
        mac!("com.apple.Sharing-Settings.extension")
    ),
    pane!(
        "airdrop-handoff",
        "AirDrop & Handoff",
        "AirDrop 및 Handoff",
        ["airdrop", "handoff", "에어드롭"],
        mac!("com.apple.AirDrop-Handoff-Settings.extension")
    ),
    pane!(
        "software-update",
        "Software Update",
        "소프트웨어 업데이트",
        ["update", "upgrade", "업데이트"],
        mac!("com.apple.Software-Update-Settings.extension")
    ),
    pane!(
        "storage",
        "Storage",
        "저장 공간",
        ["disk space", "저장소", "용량", "디스크"],
        mac!("com.apple.settings.Storage")
    ),
    pane!(
        "startup-disk",
        "Startup Disk",
        "시동 디스크",
        ["boot", "부팅", "시동"],
        mac!("com.apple.Startup-Disk-Settings.extension")
    ),
    pane!(
        "time-machine",
        "Time Machine",
        "Time Machine",
        ["backup", "타임머신", "백업"],
        mac!("com.apple.Time-Machine-Settings.extension")
    ),
    pane!(
        "login-items",
        "Login Items & Extensions",
        "로그인 항목 및 확장 프로그램",
        [
            "startup",
            "login items",
            "extensions",
            "로그인 항목",
            "시작 프로그램",
            "확장 프로그램"
        ],
        mac!("com.apple.LoginItems-Settings.extension")
    ),
    pane!(
        "transfer-reset",
        "Transfer or Reset",
        "전송 또는 재설정",
        ["reset", "erase", "재설정", "초기화"],
        mac!("com.apple.Transfer-Reset-Settings.extension")
    ),
    pane!(
        "family",
        "Family",
        "가족",
        ["family sharing", "가족 공유"],
        mac!("com.apple.Family-Settings.extension")
    ),
    pane!(
        "about",
        "About",
        "정보",
        ["about this mac", "serial", "이 Mac에 관하여", "시스템 정보"],
        mac!("com.apple.SystemProfiler.AboutExtension")
    ),
];

/// Windows 10 and 11 Settings pages.
pub const WINDOWS_PANES: &[Pane] = &[
    pane!(
        "system-settings",
        "Settings",
        "설정",
        ["preferences", "settings", "환경설정", "설정"],
        win!("")
    ),
    pane!(
        "wifi",
        "Wi-Fi",
        "Wi-Fi",
        ["wifi", "wireless", "와이파이", "무선"],
        win!("network-wifi")
    ),
    pane!(
        "bluetooth",
        "Bluetooth & devices",
        "Bluetooth 및 장치",
        ["bluetooth", "devices", "블루투스", "장치"],
        win!("bluetooth")
    ),
    pane!(
        "network",
        "Network & internet",
        "네트워크 및 인터넷",
        ["ethernet", "vpn", "proxy", "인터넷", "이더넷"],
        win!("network-status")
    ),
    pane!(
        "display",
        "Display",
        "디스플레이",
        [
            "display",
            "monitor",
            "resolution",
            "scale",
            "모니터",
            "해상도",
            "화면"
        ],
        win!("display")
    ),
    pane!(
        "night-light",
        "Night light",
        "야간 모드",
        ["night light", "blue light", "야간", "블루라이트"],
        win!("nightlight")
    ),
    pane!(
        "sound",
        "Sound",
        "소리",
        [
            "volume",
            "audio",
            "speaker",
            "microphone",
            "사운드",
            "볼륨",
            "스피커",
            "마이크"
        ],
        win!("sound")
    ),
    pane!(
        "notifications",
        "Notifications",
        "알림",
        [
            "notification",
            "do not disturb",
            "focus",
            "방해 금지",
            "집중"
        ],
        win!("notifications")
    ),
    pane!(
        "power",
        "Power & battery",
        "전원 및 배터리",
        ["power", "sleep", "battery", "전원", "절전", "배터리"],
        win!("powersleep")
    ),
    pane!(
        "battery-saver",
        "Battery saver",
        "배터리 절약 모드",
        [
            "battery saver",
            "energy saver",
            "배터리 절약",
            "에너지 절약"
        ],
        win!("batterysaver")
    ),
    pane!(
        "storage",
        "Storage",
        "저장소",
        ["disk space", "storage sense", "저장 공간", "용량", "디스크"],
        win!("storagesense")
    ),
    pane!(
        "multitasking",
        "Multitasking",
        "멀티태스킹",
        ["snap", "virtual desktops", "스냅", "가상 데스크톱"],
        win!("multitasking")
    ),
    pane!(
        "clipboard",
        "Clipboard",
        "클립보드",
        ["clipboard history", "클립보드 기록"],
        win!("clipboard")
    ),
    pane!(
        "about",
        "About",
        "정보",
        [
            "about",
            "device specifications",
            "pc name",
            "시스템 정보",
            "사양"
        ],
        win!("about")
    ),
    pane!(
        "background",
        "Background",
        "배경",
        ["wallpaper", "desktop", "배경화면", "바탕화면"],
        win!("personalization-background")
    ),
    pane!(
        "colors",
        "Colors",
        "색",
        [
            "dark mode",
            "light mode",
            "accent",
            "다크 모드",
            "라이트 모드",
            "테마",
            "색상"
        ],
        win!("colors")
    ),
    pane!(
        "lock-screen",
        "Lock screen",
        "잠금 화면",
        ["lock", "screen saver", "잠금", "화면 보호기"],
        win!("lockscreen")
    ),
    pane!(
        "taskbar",
        "Taskbar",
        "작업 표시줄",
        ["taskbar", "start", "작업표시줄", "시작"],
        win!("taskbar")
    ),
    pane!(
        "installed-apps",
        "Installed apps",
        "설치된 앱",
        ["apps", "uninstall", "programs", "앱", "제거", "프로그램"],
        win!("appsfeatures")
    ),
    pane!(
        "default-apps",
        "Default apps",
        "기본 앱",
        ["default browser", "file types", "기본 브라우저"],
        win!("defaultapps")
    ),
    pane!(
        "startup-apps",
        "Startup",
        "시작 프로그램",
        ["startup", "login items", "시작 앱"],
        win!("startupapps")
    ),
    pane!(
        "your-info",
        "Your info",
        "사용자 정보",
        ["account", "profile", "계정", "프로필"],
        win!("yourinfo")
    ),
    pane!(
        "sign-in",
        "Sign-in options",
        "로그인 옵션",
        [
            "password",
            "pin",
            "windows hello",
            "암호",
            "비밀번호",
            "로그인"
        ],
        win!("signinoptions")
    ),
    pane!(
        "other-users",
        "Other users",
        "다른 사용자",
        ["users", "family", "사용자", "가족"],
        win!("otherusers")
    ),
    pane!(
        "email-accounts",
        "Email & accounts",
        "전자 메일 및 계정",
        ["mail", "accounts", "메일", "계정"],
        win!("emailandaccounts")
    ),
    pane!(
        "date-time",
        "Date & time",
        "날짜 및 시간",
        ["clock", "time zone", "시계", "시간대", "날짜", "시간"],
        win!("dateandtime")
    ),
    pane!(
        "language-region",
        "Language & region",
        "언어 및 지역",
        ["language", "region", "locale", "언어", "지역"],
        win!("regionlanguage")
    ),
    pane!(
        "typing",
        "Typing",
        "입력",
        ["keyboard", "autocorrect", "키보드", "자동 고침"],
        win!("typing")
    ),
    pane!(
        "mouse",
        "Mouse",
        "마우스",
        ["pointer", "scroll", "포인터", "스크롤"],
        win!("mousetouchpad")
    ),
    pane!(
        "touchpad",
        "Touchpad",
        "터치패드",
        ["gestures", "trackpad", "제스처", "트랙패드"],
        win!("devices-touchpad")
    ),
    pane!(
        "printers",
        "Printers & scanners",
        "프린터 및 스캐너",
        ["printer", "scanner", "print", "프린터", "스캐너", "인쇄"],
        win!("printers")
    ),
    pane!(
        "gaming",
        "Game Bar",
        "Game Bar",
        ["gaming", "xbox", "게임", "게임 바"],
        win!("gaming-gamebar")
    ),
    pane!(
        "accessibility",
        "Accessibility",
        "접근성",
        [
            "ease of access",
            "narrator",
            "magnifier",
            "내레이터",
            "돋보기",
            "손쉬운 사용"
        ],
        win!("easeofaccess")
    ),
    pane!(
        "privacy",
        "Privacy & security",
        "개인 정보 및 보안",
        [
            "privacy",
            "permissions",
            "security",
            "개인정보",
            "권한",
            "보안"
        ],
        win!("privacy")
    ),
    pane!(
        "windows-security",
        "Windows Security",
        "Windows 보안",
        ["defender", "antivirus", "virus", "백신", "바이러스"],
        win!("windowsdefender")
    ),
    pane!(
        "windows-update",
        "Windows Update",
        "Windows 업데이트",
        ["update", "upgrade", "업데이트"],
        win!("windowsupdate")
    ),
];

/// The panes of this platform; none elsewhere.
pub fn panes() -> &'static [Pane] {
    if cfg!(target_os = "macos") {
        MACOS_PANES
    } else if cfg!(windows) {
        WINDOWS_PANES
    } else {
        &[]
    }
}

pub struct SystemSettings {
    panes: &'static [Pane],
}

impl SystemSettings {
    pub fn for_platform() -> Self {
        Self { panes: panes() }
    }

    #[cfg(test)]
    fn with(panes: &'static [Pane]) -> Self {
        Self { panes }
    }
}

impl Provider for SystemSettings {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn search(&self, query: &Query) -> Vec<Candidate> {
        if query.text.is_empty() {
            return Vec::new();
        }
        self.panes
            .iter()
            .filter_map(|pane| {
                let names = [pane.title_en, pane.title_ko];
                let score = query
                    .pattern
                    .best_score(names.into_iter().chain(pane.keywords.iter().copied()))?;
                Some(Candidate {
                    key: pane.key.into(),
                    title: pane.title(query.locale).into(),
                    subtitle: None,
                    kind: ResultKind::Setting,
                    icon: None,
                    revealable: false,
                    argument: None,
                    score,
                })
            })
            .collect()
    }

    fn resolve(&self, key: &str) -> Option<Action> {
        self.panes
            .iter()
            .find(|pane| pane.key == key)
            .map(|pane| Action::OpenSystemSettings(pane.target))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MACOS_SCHEME: &str = "x-apple.systempreferences:";
    const WINDOWS_SCHEME: &str = "ms-settings:";

    fn keys(provider: &SystemSettings, query: &str, locale: Locale) -> Vec<String> {
        provider
            .search(&Query::new(query, locale))
            .into_iter()
            .map(|candidate| candidate.key)
            .collect()
    }

    #[test]
    fn every_target_uses_its_platforms_scheme() {
        assert!(MACOS_PANES.len() >= 40);
        assert!(WINDOWS_PANES.len() >= 30);
        for pane in MACOS_PANES {
            assert!(pane.target.starts_with(MACOS_SCHEME), "{}", pane.key);
        }
        for pane in WINDOWS_PANES {
            assert!(pane.target.starts_with(WINDOWS_SCHEME), "{}", pane.key);
        }
        for pane in MACOS_PANES.iter().chain(WINDOWS_PANES) {
            assert!(
                pane.target
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || ".-:?_".contains(c)),
                "{}",
                pane.target
            );
        }
    }

    #[test]
    fn keys_are_unique_and_titled_in_both_languages() {
        for list in [MACOS_PANES, WINDOWS_PANES] {
            for (index, pane) in list.iter().enumerate() {
                assert!(
                    list[..index].iter().all(|other| other.key != pane.key),
                    "{}",
                    pane.key
                );
                assert!(!pane.title_en.is_empty() && !pane.title_ko.is_empty());
                assert!(
                    pane.key.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
                    "{}",
                    pane.key
                );
            }
        }
    }

    #[test]
    fn finds_panes_by_title_keyword_or_initial_consonants() {
        let mac = SystemSettings::with(MACOS_PANES);
        assert_eq!(keys(&mac, "bluetooth", Locale::En)[0], "bluetooth");
        assert!(keys(&mac, "와이파이", Locale::Ko).contains(&"wifi".to_owned()));
        assert!(keys(&mac, "wifi", Locale::En).contains(&"wifi".to_owned()));
        assert!(keys(&mac, "해상도", Locale::Ko).contains(&"displays".to_owned()));
        assert!(keys(&mac, "monitor", Locale::En).contains(&"displays".to_owned()));
        assert!(keys(&mac, "ㄷㅅㅍㄹㅇ", Locale::Ko).contains(&"displays".to_owned()));
        assert!(keys(&mac, "키보드", Locale::En).contains(&"keyboard".to_owned()));
        assert!(keys(&mac, "", Locale::En).is_empty());
        let windows = SystemSettings::with(WINDOWS_PANES);
        assert!(keys(&windows, "update", Locale::En).contains(&"windows-update".to_owned()));
    }

    #[test]
    fn rows_are_titled_in_the_apps_language() {
        let mac = SystemSettings::with(MACOS_PANES);
        let found = mac.search(&Query::new("displays", Locale::Ko));
        let display = found.iter().find(|row| row.key == "displays").unwrap();
        assert_eq!(display.title, "디스플레이");
        assert_eq!(display.kind, ResultKind::Setting);
        let found = mac.search(&Query::new("디스플레이", Locale::En));
        assert_eq!(
            found
                .iter()
                .find(|row| row.key == "displays")
                .unwrap()
                .title,
            "Displays"
        );
    }

    #[test]
    fn resolves_only_listed_keys_to_their_fixed_target() {
        let mac = SystemSettings::with(MACOS_PANES);
        assert_eq!(
            mac.resolve("wifi"),
            Some(Action::OpenSystemSettings(
                "x-apple.systempreferences:com.apple.wifi-settings-extension"
            ))
        );
        assert_eq!(
            mac.resolve("system-settings"),
            Some(Action::OpenSystemSettings("x-apple.systempreferences:"))
        );
        for unknown in [
            "",
            "x-apple.systempreferences:com.apple.wifi-settings-extension",
            "https://example.com",
            "WIFI",
        ] {
            assert_eq!(mac.resolve(unknown), None, "{unknown}");
        }
        let windows = SystemSettings::with(WINDOWS_PANES);
        assert_eq!(
            windows.resolve("display"),
            Some(Action::OpenSystemSettings("ms-settings:display"))
        );
    }
}
