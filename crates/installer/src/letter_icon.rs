//! A plain icon for apps whose site offers none: the first letter of the app's name, white on a colored
//! rounded square. The color comes from the app ID, so an app keeps its color across reinstalls.
//!
//! Windows' own fonts draw the letter (GDI, grayscale anti-aliasing), which covers Latin, Hangul and most
//! other scripts without bundling a font. GDI only draws the glyph's coverage; color and transparency are
//! composed here, because GDI does not write alpha.

use anyhow::{Result, bail};
use image::{DynamicImage, Rgba, RgbaImage};

const SIZE: u32 = 256;
/// Gap between the rounded square and the image edge, like other Windows app icons.
const MARGIN: f32 = 8.0;
const RADIUS: f32 = 56.0;
/// Largest side of the drawn letter.
const GLYPH: f32 = 118.0;

/// Background colors, picked by app ID.
const PALETTE: [[u8; 3]; 8] = [
    [0x31, 0x82, 0xF6], // blue
    [0x03, 0xB2, 0x6C], // green
    [0xF0, 0x44, 0x52], // red
    [0xFB, 0x88, 0x00], // orange
    [0x7C, 0x5C, 0xFA], // violet
    [0x18, 0xA5, 0xA7], // teal
    [0xEC, 0x48, 0x99], // pink
    [0x4E, 0x59, 0x68], // slate
];

/// The letter shown for `name`: its first letter or digit, upper-cased. Falls back to `id`.
fn initial(name: &str, id: &str) -> char {
    [name, id]
        .iter()
        .find_map(|text| text.chars().find(|c| c.is_alphanumeric()))
        .and_then(|c| c.to_uppercase().next())
        .unwrap_or('?')
}

fn color_for(id: &str) -> [u8; 3] {
    let hash = id.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    PALETTE[hash as usize % PALETTE.len()]
}

/// Writes the letter icon to `dest` as a .ico. If drawing fails, the shortcut keeps the launcher's icon.
pub fn write(name: &str, id: &str, dest: &std::path::Path) {
    if let Err(e) = render(name, id).and_then(|img| crate::icon::write_ico(&img, dest)) {
        log::warn!("[{id}] could not draw a letter icon; using the launcher icon: {e:#}");
    }
}

/// Draws the icon for an app called `name` with ID `id`.
pub fn render(name: &str, id: &str) -> Result<DynamicImage> {
    let letter = initial(name, id);
    // Draw once to measure the glyph, then again at the size that makes it fill the same box.
    let probe = 150;
    let first = glyph_coverage(letter, probe)?;
    let Some(bounds) = bounds(&first) else {
        bail!("the letter {letter:?} drew nothing");
    };
    let side = bounds.width().max(bounds.height()) as f32;
    let px = ((probe as f32) * GLYPH / side).round().clamp(40.0, 220.0) as i32;
    let coverage = glyph_coverage(letter, px)?;
    let glyph = bounds_or_center(&coverage);
    Ok(DynamicImage::ImageRgba8(compose(
        &coverage,
        glyph,
        color_for(id),
    )))
}

#[derive(Debug, Clone, Copy)]
struct Bounds {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}

impl Bounds {
    fn width(&self) -> u32 {
        self.right - self.left + 1
    }
    fn height(&self) -> u32 {
        self.bottom - self.top + 1
    }
}

/// The box around every pixel the glyph touched.
fn bounds(coverage: &[u8]) -> Option<Bounds> {
    let mut b: Option<Bounds> = None;
    for (i, _) in coverage.iter().enumerate().filter(|(_, c)| **c > 0) {
        let (x, y) = (i as u32 % SIZE, i as u32 / SIZE);
        b = Some(match b {
            None => Bounds {
                left: x,
                top: y,
                right: x,
                bottom: y,
            },
            Some(b) => Bounds {
                left: b.left.min(x),
                top: b.top.min(y),
                right: b.right.max(x),
                bottom: b.bottom.max(y),
            },
        });
    }
    b
}

fn bounds_or_center(coverage: &[u8]) -> Bounds {
    bounds(coverage).unwrap_or(Bounds {
        left: SIZE / 2,
        top: SIZE / 2,
        right: SIZE / 2,
        bottom: SIZE / 2,
    })
}

/// Fills the rounded square and puts the glyph in its exact center.
fn compose(coverage: &[u8], glyph: Bounds, [r, g, b]: [u8; 3]) -> RgbaImage {
    // Shift that moves the glyph's box to the middle of the image.
    let dx = (SIZE as i32 - glyph.width() as i32) / 2 - glyph.left as i32;
    let dy = (SIZE as i32 - glyph.height() as i32) / 2 - glyph.top as i32;
    let ink = |x: i32, y: i32| -> f32 {
        let (sx, sy) = (x - dx, y - dy);
        if sx < 0 || sy < 0 || sx >= SIZE as i32 || sy >= SIZE as i32 {
            return 0.0;
        }
        f32::from(coverage[(sy as u32 * SIZE + sx as u32) as usize]) / 255.0
    };
    RgbaImage::from_fn(SIZE, SIZE, |x, y| {
        let shape = rounded_square_coverage(x as f32 + 0.5, y as f32 + 0.5);
        let ink = ink(x as i32, y as i32);
        let mix = |c: u8| (f32::from(c) + (255.0 - f32::from(c)) * ink).round() as u8;
        Rgba([mix(r), mix(g), mix(b), (shape * 255.0).round() as u8])
    })
}

/// How much of the pixel centered at (x, y) lies inside the rounded square: 1 inside, 0 outside,
/// in between on the edge (one pixel of anti-aliasing).
fn rounded_square_coverage(x: f32, y: f32) -> f32 {
    let half = SIZE as f32 / 2.0 - MARGIN;
    let c = SIZE as f32 / 2.0;
    // Signed distance to a rounded box (negative inside).
    let qx = (x - c).abs() - (half - RADIUS);
    let qy = (y - c).abs() - (half - RADIUS);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let distance = outside + qx.max(qy).min(0.0) - RADIUS;
    (0.5 - distance).clamp(0.0, 1.0)
}

/// Draws `letter` white on black with a font `px` pixels high and returns the gray level of each pixel.
fn glyph_coverage(letter: char, px: i32) -> Result<Vec<u8>> {
    use std::ffi::c_void;
    use windows::Win32::Foundation::{COLORREF, RECT};
    use windows::Win32::Graphics::Gdi::{
        ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS,
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS,
        DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW,
        FF_SWISS, FW_BOLD, FW_SEMIBOLD, GdiFlush, OUT_TT_PRECIS, SelectObject, SetBkMode,
        SetTextColor, TRANSPARENT, VARIABLE_PITCH,
    };
    use windows::core::HSTRING;

    // Segoe UI has no Hangul or CJK; Malgun Gothic covers those and Latin. DrawText falls back for the rest.
    let (face, weight) = if letter.is_ascii() {
        ("Segoe UI Semibold", FW_SEMIBOLD)
    } else {
        ("Malgun Gothic", FW_BOLD)
    };
    let mut text: Vec<u16> = letter.to_string().encode_utf16().collect();
    let pixels = (SIZE * SIZE) as usize;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE as i32,
            // Negative height: rows run top to bottom.
            biHeight: -(SIZE as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: every GDI object created here is selected out and deleted before returning, and the DIB's
    // pixel memory is read only while the bitmap is alive, within its SIZE*SIZE*4 bytes.
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            bail!("CreateCompatibleDC failed");
        }
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(b) if !bits.is_null() => b,
            _ => {
                let _ = DeleteDC(dc);
                bail!("CreateDIBSection failed");
            }
        };
        let old_bitmap = SelectObject(dc, bitmap.into());
        let font = CreateFontW(
            -px,
            0,
            0,
            0,
            weight.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_TT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            (VARIABLE_PITCH.0 | FF_SWISS.0) as u32,
            &HSTRING::from(face),
        );
        let old_font = SelectObject(dc, font.into());
        SetTextColor(dc, COLORREF(0x00FF_FFFF));
        SetBkMode(dc, TRANSPARENT);
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: SIZE as i32,
            bottom: SIZE as i32,
        };
        DrawTextW(
            dc,
            &mut text,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        let _ = GdiFlush();
        let bgra = std::slice::from_raw_parts(bits.cast::<u8>(), pixels * 4);
        let coverage = bgra
            .as_chunks::<4>()
            .0
            .iter()
            .map(|[b, g, r, _]| (*b).max(*g).max(*r))
            .collect();
        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        let _ = DeleteObject(font.into());
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        Ok(coverage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_first_letter_or_digit() {
        assert_eq!(initial("hacker news", "x"), 'H');
        assert_eq!(initial("  (메모)", "x"), '메');
        assert_eq!(initial("2048", "x"), '2');
        assert_eq!(initial("...", "docs.rs"), 'D');
        assert_eq!(initial("", ""), '?');
    }

    #[test]
    fn color_depends_only_on_the_id() {
        assert_eq!(
            color_for("news.ycombinator.com"),
            color_for("news.ycombinator.com")
        );
        let distinct: std::collections::HashSet<[u8; 3]> = [
            "a.example",
            "b.example",
            "c.example",
            "d.example",
            "e.example",
        ]
        .iter()
        .map(|id| color_for(id))
        .collect();
        assert!(distinct.len() > 1, "different apps get different colors");
    }

    #[test]
    fn draws_a_centered_letter_on_a_rounded_square() {
        for (name, id) in [
            ("Hacker News", "news.ycombinator.com"),
            ("메모", "memo.example"),
        ] {
            let img = render(name, id).unwrap().to_rgba8();
            assert_eq!(img.dimensions(), (SIZE, SIZE));
            assert_eq!(img.get_pixel(0, 0)[3], 0, "corners are transparent");
            assert_eq!(img.get_pixel(SIZE / 2, 12)[3], 255, "the square is opaque");
            let [r, g, b] = color_for(id);
            assert_eq!(img.get_pixel(SIZE / 2, 12).0, [r, g, b, 255]);
            // White ink sits in the middle.
            let white = img.pixels().filter(|p| p.0 == [255, 255, 255, 255]).count();
            assert!(white > 500, "{name}: {white} white pixels");
            let (mut sx, mut sy, mut n) = (0u64, 0u64, 0u64);
            for (x, y, p) in img.enumerate_pixels() {
                if p.0 == [255, 255, 255, 255] {
                    (sx, sy, n) = (sx + u64::from(x), sy + u64::from(y), n + 1);
                }
            }
            let (cx, cy) = ((sx / n) as i64, (sy / n) as i64);
            let mid = i64::from(SIZE / 2);
            assert!(
                (cx - mid).abs() < 24 && (cy - mid).abs() < 24,
                "{name}: center {cx},{cy}"
            );
        }
    }
}
