//! Normalizes copied images to PNG and renders the thumbnail the panel
//! shows. Decoding is bounded so a crafted image cannot exhaust memory.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, ImageReader, Limits};

use super::{
    model::{ImageData, RawImage},
    rules::MAX_IMAGE_BYTES,
};

/// The thumbnail fits in a square of this many pixels (the preview pane
/// shows it at up to half that in points on a 2x display).
pub const THUMBNAIL_PIXELS: u32 = 480;
/// Larger images are not decoded.
const MAX_DIMENSION: u32 = 16_384;
/// The most memory one decode may allocate (a 8192 x 8192 RGBA image).
const MAX_DECODE_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug)]
pub enum ImageError {
    Unreadable(String),
    TooLarge { bytes: usize },
}

fn decode(bytes: &[u8], format: ImageFormat) -> Result<DynamicImage, ImageError> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits);
    reader
        .decode()
        .map_err(|error| ImageError::Unreadable(error.to_string()))
}

fn encode_png(image: &DynamicImage) -> Result<Vec<u8>, ImageError> {
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .map_err(|error| ImageError::Unreadable(error.to_string()))?;
    Ok(bytes)
}

/// The stored form of a copied image. A PNG is kept byte for byte; a
/// bitmap or TIFF is converted. The result is at most `MAX_IMAGE_BYTES`.
pub fn prepare(raw: RawImage) -> Result<ImageData, ImageError> {
    let (decoded, png) = match raw {
        RawImage::Png(bytes) => (decode(&bytes, ImageFormat::Png)?, bytes),
        RawImage::Bmp(bytes) => converted(&bytes, ImageFormat::Bmp)?,
        RawImage::Tiff(bytes) => converted(&bytes, ImageFormat::Tiff)?,
    };
    if png.len() > MAX_IMAGE_BYTES {
        return Err(ImageError::TooLarge { bytes: png.len() });
    }
    // `thumbnail` would enlarge a small image; only shrink.
    let fits = decoded.width() <= THUMBNAIL_PIXELS && decoded.height() <= THUMBNAIL_PIXELS;
    let thumbnail = if fits {
        encode_png(&decoded)?
    } else {
        encode_png(&decoded.thumbnail(THUMBNAIL_PIXELS, THUMBNAIL_PIXELS))?
    };
    Ok(ImageData {
        width: decoded.width(),
        height: decoded.height(),
        png,
        thumbnail,
    })
}

fn converted(bytes: &[u8], format: ImageFormat) -> Result<(DynamicImage, Vec<u8>), ImageError> {
    let decoded = decode(bytes, format)?;
    let png = encode_png(&decoded)?;
    Ok((decoded, png))
}

const BMP_FILE_HEADER_BYTES: usize = 14;
const BITMAPINFOHEADER_BYTES: usize = 40;
const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;
const BI_ALPHABITFIELDS: u32 = 6;

fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset + 4)?;
    Some(u32::from_le_bytes(slice.try_into().ok()?))
}

fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset + 2)?;
    Some(u16::from_le_bytes(slice.try_into().ok()?))
}

/// A `.bmp` file from a Windows `CF_DIB` (a DIB without the file header):
/// the header says where the pixels start, after the info header, the
/// colour masks and the palette.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn bmp_from_dib(dib: &[u8]) -> Option<Vec<u8>> {
    let header = usize::try_from(u32_at(dib, 0)?).ok()?;
    if header < BITMAPINFOHEADER_BYTES || header > dib.len() {
        return None;
    }
    let bits = u16_at(dib, 14)?;
    let compression = u32_at(dib, 16)?;
    let colors_used = usize::try_from(u32_at(dib, 32)?).ok()?;
    let masks = match (header, compression) {
        (BITMAPINFOHEADER_BYTES, BI_BITFIELDS) => 12,
        (BITMAPINFOHEADER_BYTES, BI_ALPHABITFIELDS) => 16,
        _ => 0,
    };
    let palette_entries = if colors_used == 0 && bits <= 8 {
        1usize << bits
    } else {
        colors_used
    };
    let offset = BMP_FILE_HEADER_BYTES
        .checked_add(header)?
        .checked_add(masks)?
        .checked_add(palette_entries.checked_mul(4)?)?;
    let total = BMP_FILE_HEADER_BYTES.checked_add(dib.len())?;
    if offset > total {
        return None;
    }
    let mut bmp = Vec::with_capacity(total);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&u32::try_from(total).ok()?.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&u32::try_from(offset).ok()?.to_le_bytes());
    bmp.extend_from_slice(dib);
    Some(bmp)
}

/// A 32-bit bottom-up `CF_DIB` of a PNG, for apps that do not read PNG
/// from the Windows clipboard.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn dib_from_png(png: &[u8]) -> Option<Vec<u8>> {
    let image = decode(png, ImageFormat::Png).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    let pixels = usize::try_from(width)
        .ok()?
        .checked_mul(usize::try_from(height).ok()?)?
        .checked_mul(4)?;
    let mut dib = Vec::with_capacity(BITMAPINFOHEADER_BYTES + pixels);
    dib.extend_from_slice(&(BITMAPINFOHEADER_BYTES as u32).to_le_bytes());
    dib.extend_from_slice(&i32::try_from(width).ok()?.to_le_bytes());
    // Positive height: rows go bottom-up.
    dib.extend_from_slice(&i32::try_from(height).ok()?.to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&BI_RGB.to_le_bytes());
    dib.extend_from_slice(&u32::try_from(pixels).ok()?.to_le_bytes());
    dib.extend_from_slice(&[0; 16]);
    for row in image.rows().rev() {
        for pixel in row {
            let [red, green, blue, alpha] = pixel.0;
            dib.extend_from_slice(&[blue, green, red, alpha]);
        }
    }
    Some(dib)
}

/// A PNG of `width` x `height` pixels, for tests.
#[cfg(test)]
pub fn sample_png(width: u32, height: u32, shade: u8) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(width, height, image::Rgba([shade, 40, 90, 255]));
    encode_png(&DynamicImage::ImageRgba8(image)).expect("encodes")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bmp(width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbImage::from_pixel(width, height, image::Rgb([10, 20, 30]));
        let mut bytes = Vec::new();
        DynamicImage::ImageRgb8(image)
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Bmp)
            .unwrap();
        bytes
    }

    #[test]
    fn keeps_a_png_and_makes_a_thumbnail() {
        let png = sample_png(1200, 600, 200);
        let prepared = prepare(RawImage::Png(png.clone())).unwrap();
        assert_eq!(prepared.png, png);
        assert_eq!((prepared.width, prepared.height), (1200, 600));
        let thumbnail = image::load_from_memory(&prepared.thumbnail).unwrap();
        assert_eq!(thumbnail.width(), THUMBNAIL_PIXELS);
        assert_eq!(thumbnail.height(), THUMBNAIL_PIXELS / 2);
    }

    #[test]
    fn converts_a_bitmap_to_png() {
        let prepared = prepare(RawImage::Bmp(bmp(30, 20))).unwrap();
        assert!(prepared.png.starts_with(b"\x89PNG"));
        assert_eq!((prepared.width, prepared.height), (30, 20));
        // Small images are not enlarged.
        let thumbnail = image::load_from_memory(&prepared.thumbnail).unwrap();
        assert_eq!((thumbnail.width(), thumbnail.height()), (30, 20));
    }

    #[test]
    fn a_windows_dib_becomes_a_readable_bitmap() {
        let file = bmp(7, 5);
        // CF_DIB is the file without its 14-byte header.
        let rebuilt = bmp_from_dib(&file[BMP_FILE_HEADER_BYTES..]).unwrap();
        assert_eq!(rebuilt, file);
        let prepared = prepare(RawImage::Bmp(rebuilt)).unwrap();
        assert_eq!((prepared.width, prepared.height), (7, 5));
        assert_eq!(bmp_from_dib(&[0; 10]), None);
        let mut lying = file[BMP_FILE_HEADER_BYTES..].to_vec();
        lying[0..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(bmp_from_dib(&lying), None);
    }

    #[test]
    fn a_png_becomes_a_dib_with_the_same_pixels() {
        let png = sample_png(3, 2, 180);
        let dib = dib_from_png(&png).unwrap();
        let back = image::load_from_memory(&bmp_from_dib(&dib).unwrap())
            .unwrap()
            .to_rgba8();
        let original = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(back.dimensions(), (3, 2));
        assert_eq!(back.get_pixel(0, 0), original.get_pixel(0, 0));
        assert_eq!(dib_from_png(b"nope"), None);
    }

    #[test]
    fn a_32_bit_rgb_dib_is_opaque_whatever_its_fourth_byte() {
        // Many Windows apps leave the unused fourth byte of a BI_RGB DIB at
        // zero; read as alpha, the image would be invisible.
        let png = sample_png(3, 2, 180);
        let mut dib = dib_from_png(&png).unwrap();
        for pixel in dib[BITMAPINFOHEADER_BYTES..].chunks_mut(4) {
            pixel[3] = 0;
        }
        let prepared = prepare(RawImage::Bmp(bmp_from_dib(&dib).unwrap())).unwrap();
        let stored = image::load_from_memory(&prepared.png).unwrap().to_rgba8();
        assert_eq!(*stored.get_pixel(0, 0), image::Rgba([180, 40, 90, 255]));
    }

    fn tiff(width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbaImage::from_pixel(width, height, image::Rgba([1, 2, 3, 255]));
        let mut bytes = Vec::new();
        DynamicImage::ImageRgba8(image)
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Tiff)
            .unwrap();
        bytes
    }

    #[test]
    fn converts_a_tiff_to_png() {
        let prepared = prepare(RawImage::Tiff(tiff(9, 4))).unwrap();
        assert!(prepared.png.starts_with(b"\x89PNG"));
        assert_eq!((prepared.width, prepared.height), (9, 4));
    }

    #[test]
    fn oversized_images_are_not_decoded() {
        // Over the side limit, though small in bytes.
        let Err(ImageError::Unreadable(reason)) =
            prepare(RawImage::Tiff(tiff(MAX_DIMENSION + 1, 1)))
        else {
            panic!("decoded past the side limit");
        };
        assert!(reason.contains("limit"), "{reason}");
        // Within the side limit but over the memory budget: 9000 x 9000
        // RGBA is about 309 MB.
        let mut huge = tiff(1, 1);
        let header = tiff_dimension_offsets(&huge);
        for offset in header {
            huge[offset..offset + 4].copy_from_slice(&9000u32.to_le_bytes());
        }
        let Err(ImageError::Unreadable(reason)) = prepare(RawImage::Tiff(huge)) else {
            panic!("decoded past the memory budget");
        };
        assert!(reason.contains("limit"), "{reason}");
    }

    /// Where the first IFD of a little-endian TIFF keeps its width and
    /// height values (as LONGs).
    fn tiff_dimension_offsets(tiff: &[u8]) -> Vec<usize> {
        assert_eq!(&tiff[0..2], b"II");
        let ifd = u32_at(tiff, 4).unwrap() as usize;
        let entries = u16_at(tiff, ifd).unwrap() as usize;
        (0..entries)
            .map(|index| ifd + 2 + index * 12)
            .filter(|&entry| matches!(u16_at(tiff, entry), Some(256 | 257)))
            .map(|entry| {
                assert_eq!(u16_at(tiff, entry + 2), Some(4), "LONG values");
                entry + 8
            })
            .collect()
    }

    #[test]
    fn rejects_garbage() {
        assert!(matches!(
            prepare(RawImage::Png(b"not an image".to_vec())),
            Err(ImageError::Unreadable(_))
        ));
        assert!(matches!(
            prepare(RawImage::Bmp(vec![0; 64])),
            Err(ImageError::Unreadable(_))
        ));
    }
}
