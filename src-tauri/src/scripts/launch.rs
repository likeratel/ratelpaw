//! How a script is started: a program and an argument list, never a shell
//! command line.
//!
//! - Unix (macOS): the script itself is executed, so the system follows
//!   its `#!` line. The argument, if any, is its one argument (`$1`).
//! - Windows has no `#!`, so the extension picks the program:
//!   - `.ps1`: `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy
//!     Bypass -File <script> [argument]`, from the system folder (not a
//!     search path). `-NoProfile` keeps the user's profile from running
//!     first; `Bypass` applies to this one process, which the user started
//!     on purpose, and does not change the machine's policy.
//!   - `.bat`, `.cmd`: started as the program, which Rust's standard
//!     library runs as `cmd.exe /e:ON /v:OFF /d /c "<script>" <argument>`
//!     with its own escaping for `cmd` (added for CVE-2024-24576). `cmd`
//!     parses its command line differently from every other program, so on
//!     top of that ratelpaw refuses an argument holding any character `cmd`
//!     gives a meaning (`" % ! ^ & | < > ( )`) rather than trust escaping
//!     alone (`batch_argument_allowed`).
//!     A batch file whose path holds `%` is refused too: `cmd` expands
//!     `%…%` in the script's own path, quoted or not.
//!   - `.ps1`: PowerShell binds an argument that starts with `-` to a
//!     parameter of the script's `param()` block of that name, as it would
//!     on its own command line. Scripts that take free text should read it
//!     from `$args` and declare no parameters.
//!   - `.py`: `py <script> [argument]`, the Python launcher, which honours
//!     the script's `#!` line. Plain `python` is avoided on purpose: on a
//!     machine without Python it is a Microsoft Store stub that opens the
//!     Store instead of failing. The launcher is taken from the Windows
//!     folder (an all-users install) or the user's own install folder when
//!     it is there, and from `PATH` only otherwise.
//!   - `.js`, `.mjs`, `.cjs`: `node <script> [argument]`.
//!   - Anything else (`.sh`, `.exe`, …) is not a script command on Windows:
//!     there is no interpreter ratelpaw could pick reliably.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

/// Which rules apply; the platform's is `Style::CURRENT`. Both are pure so
/// either can be tested anywhere.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Style {
    Unix,
    Windows,
}

impl Style {
    pub const CURRENT: Self = if cfg!(windows) {
        Self::Windows
    } else {
        Self::Unix
    };
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

/// Where the Windows programs are (ignored on Unix).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Programs {
    /// `System32`, for PowerShell.
    pub system_folder: PathBuf,
    /// The Python launcher (`py.exe`): a full path, or `py` from `PATH`.
    pub python: PathBuf,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaunchError {
    /// Windows: no program for this extension.
    Unsupported,
    /// The argument cannot be passed safely to this kind of script.
    ArgumentRefused,
    /// Windows: a batch file's path holds `%`, which `cmd` would expand.
    PathRefused,
}

/// Characters `cmd.exe` interprets even inside quotes or around them.
const BATCH_SPECIAL: [char; 10] = ['"', '%', '!', '^', '&', '|', '<', '>', '(', ')'];

/// Whether `argument` may be passed to a `.bat` or `.cmd` script: no
/// character `cmd` would interpret and no control characters.
pub fn batch_argument_allowed(argument: &str) -> bool {
    !argument
        .chars()
        .any(|c| BATCH_SPECIAL.contains(&c) || c.is_control())
}

fn extension(script: &Path) -> Option<String> {
    script
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
}

/// Whether a file with this name can be a script command under `style`.
pub fn is_supported(style: Style, name: &str) -> bool {
    match style {
        Style::Unix => true,
        Style::Windows => matches!(
            extension(Path::new(name)).as_deref(),
            Some("ps1" | "bat" | "cmd" | "py" | "js" | "mjs" | "cjs")
        ),
    }
}

/// How to start `script` with `argument`. `programs` are used on Windows.
pub fn launch(
    style: Style,
    script: &Path,
    argument: Option<&str>,
    programs: &Programs,
) -> Result<Launch, LaunchError> {
    let argument = argument.map(OsString::from);
    let with_script = |program: PathBuf, before: &[&str]| Launch {
        program,
        args: before
            .iter()
            .map(OsString::from)
            .chain(std::iter::once(script.as_os_str().to_owned()))
            .chain(argument.clone())
            .collect(),
    };
    match style {
        Style::Unix => Ok(Launch {
            program: script.to_owned(),
            args: argument.clone().into_iter().collect(),
        }),
        Style::Windows => match extension(script).as_deref() {
            Some("ps1") => Ok(with_script(
                programs
                    .system_folder
                    .join("WindowsPowerShell")
                    .join("v1.0")
                    .join("powershell.exe"),
                &[
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ],
            )),
            Some("bat" | "cmd") => {
                if script.as_os_str().to_string_lossy().contains('%') {
                    return Err(LaunchError::PathRefused);
                }
                let refused = argument
                    .as_ref()
                    .is_some_and(|argument| !argument.to_str().is_some_and(batch_argument_allowed));
                if refused {
                    return Err(LaunchError::ArgumentRefused);
                }
                Ok(Launch {
                    program: script.to_owned(),
                    args: argument.clone().into_iter().collect(),
                })
            }
            Some("py") => Ok(with_script(programs.python.clone(), &[])),
            Some("js" | "mjs" | "cjs") => Ok(with_script(PathBuf::from("node"), &[])),
            _ => Err(LaunchError::Unsupported),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn programs() -> Programs {
        Programs {
            system_folder: PathBuf::from("C:\\Windows\\System32"),
            python: PathBuf::from("C:\\Windows\\py.exe"),
        }
    }

    fn args(launch: &Launch) -> Vec<&str> {
        launch
            .args
            .iter()
            .map(|arg| arg.to_str().unwrap())
            .collect()
    }

    #[test]
    fn unix_runs_the_script_itself() {
        let script = Path::new("/Users/me/scripts/hello.sh");
        let launched = launch(
            Style::Unix,
            script,
            Some("a b; rm -rf ~"),
            &Programs::default(),
        )
        .unwrap();
        assert_eq!(launched.program, script);
        // One argument, exactly as typed: no shell ever sees it.
        assert_eq!(args(&launched), ["a b; rm -rf ~"]);
        let bare = launch(Style::Unix, script, None, &Programs::default()).unwrap();
        assert!(bare.args.is_empty());
    }

    #[test]
    fn windows_picks_the_program_by_extension() {
        let programs = programs();
        let system = programs.system_folder.as_path();
        let system_programs = &programs;
        let ps = launch(
            Style::Windows,
            Path::new("C:\\s\\a.PS1"),
            Some("x"),
            system_programs,
        )
        .unwrap();
        assert!(ps.program.ends_with("powershell.exe"));
        assert!(ps.program.starts_with(system));
        assert_eq!(
            args(&ps),
            [
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                "C:\\s\\a.PS1",
                "x"
            ]
        );
        let py = launch(
            Style::Windows,
            Path::new("C:\\s\\a.py"),
            None,
            system_programs,
        )
        .unwrap();
        assert_eq!(py.program, Path::new("C:\\Windows\\py.exe"));
        assert_eq!(args(&py), ["C:\\s\\a.py"]);
        let js = launch(
            Style::Windows,
            Path::new("C:\\s\\a.mjs"),
            Some("q"),
            system_programs,
        )
        .unwrap();
        assert_eq!(js.program, Path::new("node"));
        assert_eq!(args(&js), ["C:\\s\\a.mjs", "q"]);
        let bat = launch(
            Style::Windows,
            Path::new("C:\\s\\a.cmd"),
            Some("plain words"),
            system_programs,
        )
        .unwrap();
        assert_eq!(bat.program, Path::new("C:\\s\\a.cmd"));
        assert_eq!(args(&bat), ["plain words"]);
        for unsupported in ["C:\\s\\a.sh", "C:\\s\\a.exe", "C:\\s\\noextension"] {
            assert_eq!(
                launch(
                    Style::Windows,
                    Path::new(unsupported),
                    None,
                    system_programs
                ),
                Err(LaunchError::Unsupported),
                "{unsupported}"
            );
        }
    }

    #[test]
    fn batch_arguments_with_cmd_syntax_are_refused() {
        let programs = programs();
        let system_programs = &programs;
        for refused in [
            "a & calc",
            "\"quoted\"",
            "%PATH%",
            "!x!",
            "a^b",
            "a|b",
            "<in",
            "out>",
            "(group)",
            "line\nbreak",
            "tab\there",
        ] {
            assert!(!batch_argument_allowed(refused), "{refused:?}");
            assert_eq!(
                launch(
                    Style::Windows,
                    Path::new("C:\\s\\a.bat"),
                    Some(refused),
                    system_programs
                ),
                Err(LaunchError::ArgumentRefused),
                "{refused:?}"
            );
        }
        for allowed in [
            "",
            "hello world",
            "C:\\Users\\me",
            "a-b_c.d,e;f=g+h",
            "한글",
            "it's",
        ] {
            assert!(batch_argument_allowed(allowed), "{allowed:?}");
        }
        // Other script types take any argument: it is one argv element.
        assert!(launch(
            Style::Windows,
            Path::new("C:\\s\\a.ps1"),
            Some("a & b"),
            system_programs
        )
        .is_ok());
    }

    #[test]
    fn a_batch_file_with_a_percent_in_its_path_is_refused() {
        assert_eq!(
            launch(
                Style::Windows,
                Path::new("C:\\Users\\me\\100%\\a.bat"),
                None,
                &programs()
            ),
            Err(LaunchError::PathRefused)
        );
        assert!(launch(
            Style::Windows,
            Path::new("C:\\Users\\me\\100%\\a.ps1"),
            None,
            &programs()
        )
        .is_ok());
    }

    #[test]
    fn supported_names_follow_the_platform() {
        assert!(is_supported(Style::Unix, "anything"));
        assert!(is_supported(Style::Windows, "Backup.BAT"));
        assert!(is_supported(Style::Windows, "x.ps1"));
        assert!(!is_supported(Style::Windows, "x.sh"));
        assert!(!is_supported(Style::Windows, "Makefile"));
    }
}
