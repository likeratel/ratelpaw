//! Windows: the browsers registered under `StartMenuInternet`, and the
//! user's default for `https` (experimental; verified by CI builds only).
//! The parsing is in `start_menu`; this only reads the registry.

use std::{ffi::OsStr, iter, os::windows::ffi::OsStrExt, path::PathBuf};

use windows_sys::Win32::{
    Foundation::ERROR_SUCCESS,
    System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CLASSES_ROOT,
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ,
    },
};

use super::{start_menu, Browser, Discovery};

const START_MENU_INTERNET: &str = r"SOFTWARE\Clients\StartMenuInternet";
/// Longest key name `RegEnumKeyExW` returns, plus the terminating NUL.
const MAX_KEY_NAME: usize = 256;
/// Registry strings longer than this (in bytes) are not read.
const MAX_VALUE_BYTES: u32 = 64 * 1024;
/// Entries read from one `StartMenuInternet` list at most.
const MAX_ENTRIES: u32 = 64;

pub fn discover() -> Discovery {
    let user = entries(HKEY_CURRENT_USER);
    let machine = entries(HKEY_LOCAL_MACHINE);
    let merged = start_menu::merge(user, machine);
    let entries: Vec<start_menu::Entry> = merged.iter().map(|(entry, _)| entry.clone()).collect();
    let choice =
        start_menu::user_choice(|path, value| read_string(HKEY_CURRENT_USER, path, Some(value)));
    let prog_id_command = choice.as_deref().and_then(|prog_id| {
        read_string(
            HKEY_CLASSES_ROOT,
            &format!(r"{prog_id}\shell\open\command"),
            None,
        )
    });
    let default = start_menu::default_key(&entries, choice.as_deref(), prog_id_command.as_deref());
    let browsers = merged
        .into_iter()
        .map(|(entry, exe)| Browser {
            name: entry.name.clone().unwrap_or_else(|| entry.key.clone()),
            id: entry.key,
            app: PathBuf::from(exe),
            icon: None,
        })
        .collect();
    Discovery::tidy(browsers, default)
}

/// The `StartMenuInternet` entries under `root`.
fn entries(root: HKEY) -> Vec<start_menu::Entry> {
    subkeys(root, START_MENU_INTERNET)
        .into_iter()
        .map(|key| {
            let base = format!(r"{START_MENU_INTERNET}\{key}");
            start_menu::Entry {
                name: read_string(root, &base, None),
                command: read_string(root, &format!(r"{base}\shell\open\command"), None),
                https_prog_id: read_string(
                    root,
                    &format!(r"{base}\Capabilities\URLAssociations"),
                    Some("https"),
                ),
                key,
            }
        })
        .collect()
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(iter::once(0))
        .collect()
}

/// The names of the subkeys of `root\path`.
fn subkeys(root: HKEY, path: &str) -> Vec<String> {
    let path = wide(path);
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: `path` is NUL-terminated and outlives the call; `key` receives
    // a handle closed below.
    let opened = unsafe { RegOpenKeyExW(root, path.as_ptr(), 0, KEY_READ, &mut key) };
    if opened != ERROR_SUCCESS {
        return Vec::new();
    }
    let mut names = Vec::new();
    for index in 0..MAX_ENTRIES {
        let mut buffer = [0u16; MAX_KEY_NAME];
        let mut length = MAX_KEY_NAME as u32;
        // SAFETY: `buffer` holds `length` units; the optional out parameters
        // are null.
        let status = unsafe {
            RegEnumKeyExW(
                key,
                index,
                buffer.as_mut_ptr(),
                &mut length,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if status != ERROR_SUCCESS {
            break;
        }
        if let Ok(name) = String::from_utf16(&buffer[..length as usize]) {
            names.push(name);
        }
    }
    // SAFETY: `key` was opened above.
    unsafe { RegCloseKey(key) };
    names
}

/// A string value (`REG_SZ`, or `REG_EXPAND_SZ` expanded) of `root\path`;
/// `value` None reads the key's default value.
pub(crate) fn read_string(root: HKEY, path: &str, value: Option<&str>) -> Option<String> {
    let path = wide(path);
    let value = value.map(wide);
    let value_ptr = value
        .as_ref()
        .map_or(std::ptr::null(), |name| name.as_ptr());
    let mut size: u32 = 0;
    // SAFETY: the strings are NUL-terminated; a null buffer asks for the size.
    let status = unsafe {
        RegGetValueW(
            root,
            path.as_ptr(),
            value_ptr,
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS || size == 0 || size > MAX_VALUE_BYTES {
        return None;
    }
    let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
    let mut written = size;
    // SAFETY: `buffer` holds `size` bytes.
    let status = unsafe {
        RegGetValueW(
            root,
            path.as_ptr(),
            value_ptr,
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut written,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let units = &buffer[..(written as usize / 2).min(buffer.len())];
    let end = units
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(units.len());
    String::from_utf16(&units[..end])
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}
