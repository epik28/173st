//! Native menu resource atlas, glyph metrics and asset loading.

use std::collections::HashMap;
use std::error::Error;
use std::path::Path;

use super::splash::{choose_splash, local_month_day, parse_splashes, splash_for_date, splash_seed};

pub(super) const SHEET_SIZE: u32 = 512;
pub(super) const BACKGROUND_ORIGIN: (u32, u32) = (0, 0);
pub(super) const GUI_ORIGIN: (u32, u32) = (0, 32);
pub(super) const LOGO_ORIGIN: (u32, u32) = (256, 0);
pub(super) const FONT_ORIGIN: (u32, u32) = (256, 256);
pub(super) const WHITE_PIXEL: (u32, u32) = (511, 511);

#[derive(Clone)]
pub struct MenuAssets {
    pub atlas: image::RgbaImage,
    pub labels: HashMap<String, String>,
    pub(super) glyphs: [Glyph; 256],
    pub splash: String,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Glyph {
    pub(super) width: u8,
}

impl MenuAssets {
    pub fn load(jar: &Path) -> Result<Self, Box<dyn Error>> {
        let (background, gui, font, logo, lang) = crate::hud::load_menu_resources(jar)?;
        let splash_lines = parse_splashes(&crate::hud::load_menu_splashes(jar)?);
        let random_splash = choose_splash(&splash_lines, splash_seed());
        let splash = local_month_day()
            .map(|(month, day)| splash_for_date(random_splash.clone(), month, day))
            .unwrap_or(random_splash);
        let mut atlas = image::RgbaImage::new(SHEET_SIZE, SHEET_SIZE);
        blit(&mut atlas, &background, BACKGROUND_ORIGIN);
        blit(&mut atlas, &gui, GUI_ORIGIN);
        blit(&mut atlas, &logo, LOGO_ORIGIN);
        blit(&mut atlas, &font, FONT_ORIGIN);
        atlas.put_pixel(WHITE_PIXEL.0, WHITE_PIXEL.1, image::Rgba([255; 4]));
        let glyphs = std::array::from_fn(|index| glyph(&font, index as u8));
        let labels = lang
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();
        Ok(Self {
            atlas,
            labels,
            glyphs,
            splash,
        })
    }

    #[cfg(test)]
    pub(super) fn synthetic() -> Self {
        let mut atlas = image::RgbaImage::new(SHEET_SIZE, SHEET_SIZE);
        // Give glyphs a deterministic opaque pixel so tests exercise atlas UVs
        // and font metric-derived advances without requiring a local JAR.
        for index in 0..256_u32 {
            atlas.put_pixel(
                FONT_ORIGIN.0 + (index % 16) * 8,
                FONT_ORIGIN.1 + (index / 16) * 8,
                image::Rgba([255; 4]),
            );
        }
        atlas.put_pixel(WHITE_PIXEL.0, WHITE_PIXEL.1, image::Rgba([255; 4]));
        let mut labels = HashMap::new();
        for (key, value) in [
            ("menu.singleplayer", "Singleplayer"),
            ("menu.multiplayer", "Multiplayer"),
            ("menu.mods", "Mods and Texture Packs"),
            ("menu.options", "Options..."),
            ("menu.quit", "Quit Game"),
            ("selectWorld.title", "Select World"),
            ("selectWorld.select", "Play Selected World"),
            ("selectWorld.rename", "Rename"),
            ("selectWorld.delete", "Delete"),
            ("selectWorld.create", "Create New World"),
            ("selectWorld.conversion", "Must be converted!"),
            ("gui.cancel", "Cancel"),
        ] {
            labels.insert(key.to_owned(), value.to_owned());
        }
        Self {
            atlas,
            labels,
            glyphs: [Glyph { width: 8 }; 256],
            splash: "missingno".to_owned(),
        }
    }

    pub(super) fn label<'a>(&'a self, key: &'a str) -> &'a str {
        self.labels.get(key).map(String::as_str).unwrap_or(key)
    }
}

fn blit(destination: &mut image::RgbaImage, source: &image::RgbaImage, at: (u32, u32)) {
    for y in 0..source.height() {
        for x in 0..source.width() {
            destination.put_pixel(at.0 + x, at.1 + y, *source.get_pixel(x, y));
        }
    }
}

pub(super) fn glyph(font: &image::RgbaImage, character: u8) -> Glyph {
    if character == b' ' {
        return Glyph { width: 4 };
    }
    let x0 = u32::from(character % 16) * 8;
    let y0 = u32::from(character / 16) * 8;
    let right = (0..8)
        .rev()
        .find(|x| (0..8).any(|y| font.get_pixel(x0 + x, y0 + y).0[3] != 0));
    // The native sj constructor leaves i at -1 for a fully transparent cell,
    // then stores i + 2. Such a glyph therefore advances by one pixel.
    let Some(right) = right else {
        return Glyph { width: 1 };
    };
    Glyph {
        width: (right + 2) as u8,
    }
}
