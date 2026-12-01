//! Platforms without input source support: nothing is listed or switched.

use tauri::AppHandle;

use super::{Backend, SelectError};

pub fn list() -> Vec<(String, String)> {
    Vec::new()
}

pub struct Native;

impl Native {
    pub fn for_panel(_app: &AppHandle) -> Option<Self> {
        None
    }
}

impl Backend for Native {
    fn current(&self) -> Option<String> {
        None
    }

    fn select(&self, _id: &str) -> Result<(), SelectError> {
        Err(SelectError::Unavailable)
    }
}
