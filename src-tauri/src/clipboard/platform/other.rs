//! Platforms without a clipboard backend (not supported): nothing changes,
//! and nothing is recorded.

use std::{io, sync::Arc};

use crate::clipboard::{
    model::{ClipContent, Flags, Snapshot, SourceApp},
    ClipboardSystem,
};

struct Unsupported;

impl ClipboardSystem for Unsupported {
    fn change_count(&self) -> i64 {
        0
    }

    fn read(&self) -> Snapshot {
        Snapshot::flagged(Flags::default())
    }

    fn write(&self, _content: &ClipContent) -> io::Result<i64> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the clipboard is not supported on this platform",
        ))
    }

    fn frontmost_app(&self) -> Option<SourceApp> {
        None
    }
}

pub fn system() -> Arc<dyn ClipboardSystem> {
    Arc::new(Unsupported)
}
