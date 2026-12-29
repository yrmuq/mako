// Copyright (C) 2026 yrmuq
// SPDX-License-Identifier: GPL-3.0-only

use std::time::{Duration, Instant};

pub struct Part {
    pub name: String,
    pub upstream: String,
    pub detail: String,
    pub url: String,
}

pub fn parts() -> Vec<Part> {
    [
        (
            "iced",
            "iced-rs/iced",
            "Interface and window management.",
            "https://github.com/iced-rs/iced",
        ),
        (
            "iced_tiny_skia",
            "iced-rs/iced",
            "Text clipping in scrollable menus.",
            "https://github.com/iced-rs/iced",
        ),
        (
            "iced_winit",
            "iced-rs/iced",
            "Synchronous window resizing on Wayland.",
            "https://github.com/iced-rs/iced",
        ),
        (
            "iced_exwlshell",
            "waycrate/exwlshelleventloop",
            "Wayland tray panel.",
            "https://github.com/waycrate/exwlshelleventloop",
        ),
        (
            "softbuffer",
            "rust-windowing/softbuffer",
            "Wayland buffers with transparency.",
            "https://github.com/rust-windowing/softbuffer",
        ),
        (
            "ksni",
            "iovxw/ksni",
            "StatusNotifier tray icon.",
            "https://github.com/iovxw/ksni",
        ),
        (
            "smithay-client-toolkit",
            "Smithay/client-toolkit",
            "Wayland layer-shell host.",
            "https://github.com/Smithay/client-toolkit",
        ),
        (
            "x11rb",
            "psychon/x11rb",
            "X11 host.",
            "https://github.com/psychon/x11rb",
        ),
        (
            "tiny-skia",
            "linebender/tiny-skia",
            "CPU drawing.",
            "https://github.com/linebender/tiny-skia",
        ),
        (
            "Breeze",
            "KDE/breeze-icons",
            "Tray panel controls.",
            "https://github.com/KDE/breeze-icons",
        ),
        (
            "Weather data",
            "Open-Meteo",
            "City suggestions and current precipitation.",
            "https://open-meteo.com/",
        ),
    ]
    .into_iter()
    .map(|(name, upstream, detail, url)| Part {
        name: name.into(),
        upstream: upstream.into(),
        detail: detail.into(),
        url: url.into(),
    })
    .collect()
}

#[derive(Default)]
pub struct LogoTaps {
    count: u8,
    last: Option<Instant>,
}

impl LogoTaps {
    pub fn push(&mut self, now: Instant) -> bool {
        if self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) > Duration::from_secs(2))
        {
            self.count = 0;
        }
        self.last = Some(now);
        self.count += 1;
        if self.count == 5 {
            *self = Self::default();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readme_documents_all_application_components() {
        let readme =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md")).unwrap();
        for part in parts() {
            let link = format!("[{}]({})", part.upstream, part.url);
            assert!(
                readme.lines().any(|line| line.contains(&part.name)
                    && line.contains(&link)
                    && line.contains(&part.detail)),
                "{}",
                part.name
            );
        }
    }

    #[test]
    fn five_quick_logo_taps_toggle_and_a_pause_restarts_the_count() {
        let start = Instant::now();
        let mut taps = LogoTaps::default();
        assert!(!taps.push(start));
        for step in 0..4 {
            assert!(!taps.push(start + Duration::from_millis(2500 + step * 200)));
        }
        assert!(taps.push(start + Duration::from_millis(3300)));
        assert!(!taps.push(start + Duration::from_millis(3500)));
    }
}
