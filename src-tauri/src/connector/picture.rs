//! A picture of the window, for an assistant that tries a look: a PNG of 1,280 by 820, whatever
//! the window's own size, scale and place, and only of the page that shows a trial on made-up
//! books (`src/components/Specimen.tsx`). The window says when that page is drawn whole, and, once
//! the picture is taken, whether it was there all along: else the picture is thrown away, for it
//! may hold the library.
//!
//! How the picture is taken is the system's affair (`Connector::pictured_by`): on Windows by
//! `window_picture.rs`; nothing takes one on a Mac or on Linux yet.

use super::Shared;
use crate::error::{AppError, AppResult};
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use image::codecs::png::{CompressionType, FilterType, PngDecoder, PngEncoder};
use image::{DynamicImage, ImageDecoder};
use serde_json::{Value, json};

pub const WIDTH: u32 = 1_280;
pub const HEIGHT: u32 = 820;
/// The heaviest picture given: some assistants refuse an answer of a megabyte, and a picture
/// grows by a third as it is written in it.
const HEAVIEST: usize = 650_000;

/// Takes the window's picture, of this size, the interface being shown at this zoom, which is taken
/// off the picture. (For a layout the window says 1: the size of the interface is part of it.)
pub type Takes = Box<dyn Fn(f64) -> AppResult<Vec<u8>> + Send + Sync>;

impl Shared {
    /// The picture as an answer holds it under `picture`: its size, and its `data`, which the
    /// server takes out and sends as a picture. Else why there is none, in words for the assistant.
    pub fn picture(&self) -> Result<Value, String> {
        let Some(takes) = self.takes.get() else {
            return Err("Armarius cannot take a picture of its window on this system yet: ask the user what they see.".into());
        };
        let not_taken = |error: AppError| {
            if error.code != "connectorNoTrial" {
                crate::faults::note_error("connector", &error);
            }
            "The picture could not be taken: ask the user what they see.".to_string()
        };
        let ready = self.ask_window("picture", json!({}), None).map_err(not_taken)?;
        let taken = takes(ready["zoom"].as_f64().filter(|zoom| (0.25..=4.0).contains(zoom)).unwrap_or(1.0));
        let whole = self.ask_window("pictured", json!({ "turn": ready["turn"] }), None).map_err(not_taken)?;
        if whole["whole"] != true {
            return Err("What was tried was dropped or changed while its picture was taken.".into());
        }
        let png = taken.and_then(|png| made_fit(&png)).map_err(not_taken)?;
        Ok(json!({ "mimeType": "image/png", "width": WIDTH, "height": HEIGHT, "data": BASE64_STANDARD.encode(png) }))
    }
}

fn failed(why: impl std::fmt::Display) -> AppError {
    AppError::new("internal", format!("the window's picture: {why}"))
}

/// The picture as an assistant can judge it: checked to be one of the right size, in the colours
/// the theme's file says, and light enough.
///
/// The web view gives it in the colours of the user's own screen, with the screen's profile beside
/// it: on a screen of wide colours, a yellow written #fcee0a is #f6ec52 there. An assistant reads
/// the figures and not the profile, so they are put back.
fn made_fit(png: &[u8]) -> AppResult<Vec<u8>> {
    let mut decoder = PngDecoder::new(std::io::Cursor::new(png)).map_err(failed)?;
    let profile = decoder.icc_profile().map_err(failed)?;
    let mut pixels = DynamicImage::from_decoder(decoder).map_err(failed)?.into_rgb8();
    if pixels.dimensions() != (WIDTH, HEIGHT) {
        return Err(failed(format!("{:?}", pixels.dimensions())));
    }
    if let Some(profile) = profile {
        let screen = moxcms::ColorProfile::new_from_slice(&profile).map_err(failed)?;
        let (rgb, plain) = (moxcms::Layout::Rgb, moxcms::ColorProfile::new_srgb());
        let transform = screen.create_transform_8bit(rgb, &plain, rgb, moxcms::TransformOptions::default()).map_err(failed)?;
        let mut out = vec![0; pixels.len()];
        transform.transform(&pixels, &mut out).map_err(failed)?;
        pixels.copy_from_slice(&out);
    }
    // (too heavy, the grain of a wood: its colours rounded, by a step nobody sees, then by one more)
    let mut out = Vec::new();
    for bits in 1..=4 {
        if bits > 1 {
            let (step, half) = (1u16 << bits, 1u16 << (bits - 1));
            for value in pixels.iter_mut() {
                *value = ((u16::from(*value) + half) / step * step).min(255) as u8;
            }
        }
        out.clear();
        pixels.write_with_encoder(PngEncoder::new_with_quality(&mut out, CompressionType::Default, FilterType::Adaptive)).map_err(failed)?;
        if out.len() <= HEAVIEST {
            break;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageEncoder as _;

    fn png(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        with_profile(width, height, None, pixel)
    }

    fn with_profile(width: u32, height: u32, profile: Option<Vec<u8>>, pixel: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = PngEncoder::new(&mut out);
        if let Some(profile) = profile {
            encoder.set_icc_profile(profile).unwrap();
        }
        image::RgbImage::from_fn(width, height, |x, y| image::Rgb(pixel(x, y))).write_with_encoder(encoder).unwrap();
        out
    }

    fn read(png: &[u8]) -> image::RgbImage {
        image::load_from_memory(png).unwrap().into_rgb8()
    }

    /// Seen on a screen of wide colours: the yellow of Neon City came as #f6ec52.
    #[test]
    fn a_picture_in_the_screens_colours_is_put_back_in_the_themes() {
        let (yellow, night) = ([0xfc, 0xee, 0x0a], [0x0c, 0x12, 0x18]);
        let (rgb, screen) = (moxcms::Layout::Rgb, moxcms::ColorProfile::new_display_p3());
        let shown = |colour: [u8; 3]| {
            let mut out = [0; 3];
            moxcms::ColorProfile::new_srgb().create_transform_8bit(rgb, &screen, rgb, moxcms::TransformOptions::default()).unwrap().transform(&colour, &mut out).unwrap();
            out
        };
        let (shown_yellow, shown_night) = (shown(yellow), shown(night));
        assert!(shown_yellow[2] > 0x40, "{shown_yellow:?}");
        let taken = with_profile(WIDTH, HEIGHT, Some(screen.encode().unwrap()), |x, _| if x < 9 { shown_yellow } else { shown_night });
        let fit = read(&made_fit(&taken).unwrap());
        for (x, wanted) in [(0, yellow), (20, night)] {
            let got = fit.get_pixel(x, 0).0;
            assert!(got.iter().zip(wanted).all(|(got, wanted)| got.abs_diff(wanted) <= 4), "{got:?} for {wanted:?}");
        }
    }

    #[test]
    fn a_heavy_picture_is_made_lighter_and_looks_the_same() {
        // (a grain: each pixel a little off its neighbours, by a number nobody could foresee)
        let grain = |x: u32, y: u32| ((x.wrapping_mul(7919) ^ y.wrapping_mul(104_729)).wrapping_mul(2_654_435_761) >> 29) as u8;
        let heavy = png(WIDTH, HEIGHT, |x, y| [160 + grain(x, y), 120 + grain(y, x), 80 + grain(x + 3, y)]);
        assert!(heavy.len() > HEAVIEST, "{}", heavy.len());
        let light = made_fit(&heavy).unwrap();
        assert!(light.len() <= HEAVIEST, "{}", light.len());
        let (before, after) = (read(&heavy), read(&light));
        assert_eq!(after.dimensions(), (WIDTH, HEIGHT));
        assert!(before.iter().zip(after.iter()).all(|(a, b)| a.abs_diff(*b) <= 12));
        // one that is light enough keeps its colours; one of another size is not given
        assert_eq!(read(&made_fit(&png(WIDTH, HEIGHT, |_, _| [1, 2, 3])).unwrap()).get_pixel(5, 5).0, [1, 2, 3]);
        assert!(made_fit(&png(640, 410, |_, _| [1, 2, 3])).is_err() && made_fit(b"not a picture").is_err());
    }
}
