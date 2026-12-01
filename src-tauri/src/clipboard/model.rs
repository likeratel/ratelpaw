//! What the clipboard holds, as the platform layer reads it, and what the
//! history stores.

/// The app in front when a copy was seen: its bundle id (macOS) or
/// executable file name (Windows), and a name to show.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceApp {
    pub id: String,
    pub name: String,
}

/// Image bytes as found on the clipboard, before they are normalized to PNG.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RawImage {
    Png(Vec<u8>),
    /// A complete `.bmp` file (Windows `CF_DIB` with a file header added).
    #[cfg_attr(not(windows), allow(dead_code))]
    Bmp(Vec<u8>),
    /// A TIFF (macOS `public.tiff`), decoded by ratelpaw within its limits
    /// rather than by AppKit.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Tiff(Vec<u8>),
}

impl RawImage {
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Png(bytes) | Self::Bmp(bytes) | Self::Tiff(bytes) => bytes,
        }
    }
}

/// Markers the copying app put on the clipboard.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Flags {
    /// The app asked clipboard managers not to keep it (a password, a
    /// one-time code, generated or transient content).
    pub sensitive: bool,
    /// Files were copied; file clipboards are not recorded.
    pub files: bool,
}

/// The content the platform layer read, preferring text over an image.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Captured {
    /// The clipboard holds nothing at all (no types or formats): it was
    /// cleared.
    Empty,
    /// Nothing ratelpaw records: only unsupported types (rich text only, a
    /// PDF selection, an app's own objects), or the clipboard could not be
    /// read.
    Nothing,
    Text(String),
    Image(RawImage),
    /// Larger than the platform layer was willing to read.
    TooLarge {
        bytes: usize,
    },
}

/// One reading of the clipboard.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Snapshot {
    pub flags: Flags,
    pub content: Captured,
}

impl Snapshot {
    /// A reading that is not looked at any further.
    pub fn flagged(flags: Flags) -> Self {
        Self {
            flags,
            content: Captured::Nothing,
        }
    }
}

/// A stored image: the PNG put back on the clipboard and a small PNG the
/// panel shows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImageData {
    pub png: Vec<u8>,
    pub thumbnail: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// What an item puts back on the clipboard.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ClipContent {
    Text(String),
    /// PNG bytes.
    Image(Vec<u8>),
}

/// A new item for the store.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NewContent {
    Text(String),
    Image(ImageData),
}
