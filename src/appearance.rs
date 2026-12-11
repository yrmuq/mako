// Copyright (C) 2026 yrmuq
// SPDX-License-Identifier: GPL-3.0-only

use std::{env, fs};

use crate::config::{desktop_config_home, ini_value, ThemePref};

#[derive(PartialEq)]
pub struct Appearance {
    pub dark: bool,
    pub window: u32,
    pub button: u32,
    pub hover: u32,
    pub text: u32,
    pub inactive: u32,
    pub frame: u32,
    pub accent: u32,
    pub accent_text: u32,
    pub font_family: String,
    pub font_size: f32,
}

impl Appearance {
    pub fn load(preference: ThemePref) -> Self {
        let kde = fs::read_to_string(desktop_config_home().join("kdeglobals")).unwrap_or_default();
        let fallback_dark =
            env::var("GTK_THEME").is_ok_and(|theme| theme.to_ascii_lowercase().ends_with(":dark"));
        Self::from_kde(preference, &kde, fallback_dark)
    }

    fn from_kde(preference: ThemePref, kde: &str, fallback_dark: bool) -> Self {
        let kde_color = |group, key| ini_value(kde, group, key).and_then(rgb);
        let dark = match preference {
            ThemePref::System => kde_color("Colors:Window", "BackgroundNormal")
                .map(is_dark)
                .or_else(|| {
                    let name = ini_value(kde, "General", "ColorScheme")?.to_ascii_lowercase();
                    if name.contains("dark") {
                        Some(true)
                    } else if name.contains("light") {
                        Some(false)
                    } else {
                        None
                    }
                })
                .unwrap_or(fallback_dark),
            ThemePref::Light => false,
            ThemePref::Dark => true,
        };
        let [window, button, hover, text, inactive, frame] = if dark {
            [0x232629, 0x31363b, 0x3b4248, 0xfcfcfc, 0xa1a9b1, 0x4a5158]
        } else {
            [0xeff0f1, 0xfcfcfc, 0xf6f6f7, 0x232629, 0x707d8a, 0xc6c8c9]
        };
        let color = |group, key, fallback| match preference {
            ThemePref::System => kde_color(group, key).unwrap_or(fallback),
            ThemePref::Light | ThemePref::Dark => fallback,
        };
        let (font_family, font_size) = ini_value(kde, "General", "font")
            .and_then(font)
            .unwrap_or(("", 40.0 / 3.0));
        Self {
            dark,
            window: color("Colors:Window", "BackgroundNormal", window),
            button: color("Colors:Button", "BackgroundNormal", button),
            hover: color("Colors:Button", "BackgroundAlternate", hover),
            text: color("Colors:Window", "ForegroundNormal", text),
            inactive: color("Colors:Window", "ForegroundInactive", inactive),
            frame,
            accent: color("Colors:Selection", "BackgroundNormal", 0x3daee9),
            accent_text: color("Colors:Selection", "ForegroundNormal", 0xffffff),
            font_family: font_family.to_owned(),
            font_size,
        }
    }
}

fn rgb(value: &str) -> Option<u32> {
    let mut channels = value.split(',');
    let (red, green, blue) = (channels.next()?, channels.next()?, channels.next()?);
    let channel = |value: &str| value.trim().parse::<u8>().ok().map(u32::from);
    Some(channel(red)? << 16 | channel(green)? << 8 | channel(blue)?)
}

fn is_dark(rgb: u32) -> bool {
    2126 * (rgb >> 16) + 7152 * ((rgb >> 8) & 255) + 722 * (rgb & 255) < 1_280_000
}

fn font(value: &str) -> Option<(&str, f32)> {
    let mut fields = value.split(',');
    let family = fields.next()?.trim();
    let points = fields.next()?.trim().parse::<f32>().ok()?;
    let pixels = fields.next()?.trim().parse::<f32>().ok()?;
    let size = if pixels > 0.0 {
        pixels
    } else {
        points * 4.0 / 3.0
    };
    (!family.is_empty() && (6.0..=96.0).contains(&size)).then_some((family, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kde_appearance_controls_system_colors_and_both_manual_modes_keep_the_font() {
        let kde = "[General]\nfont=Noto Sans,15,-1,5,50,0\n\
                   [Colors:Window]\nBackgroundNormal=12,23,34\nForegroundNormal=200,210,220\n\
                   [Colors:Selection]\nBackgroundNormal=70,140,210\n";
        let system = Appearance::from_kde(ThemePref::System, kde, false);
        assert!(system.dark);
        assert_eq!(system.window, 0x0c1722);
        assert_eq!(system.accent, 0x468cd2);
        assert_eq!(system.font_family, "Noto Sans");
        assert_eq!(system.font_size, 20.0);
        let light = Appearance::from_kde(ThemePref::Light, kde, true);
        assert!(!light.dark);
        assert_eq!(light.window, 0xeff0f1);
        assert_eq!(light.font_size, 20.0);
        assert!(Appearance::from_kde(ThemePref::Dark, kde, false).dark);
    }
}
