// Copyright (C) 2026 yrmuq
// SPDX-License-Identifier: GPL-3.0-or-later

use super::{parse_rgb, Rgb, UiPalette};
use crate::desktop::Message;
use iced::futures::{stream, StreamExt};
use std::{collections::HashMap, time::Duration};
use tokio::sync::mpsc::UnboundedSender;
use zbus::{OwnedVariant, Proxy};

const APPEARANCE: &str = "org.freedesktop.appearance";
const GROUPS: &[&str] = &[
    APPEARANCE,
    "org.kde.kdeglobals.Colors:Window",
    "org.kde.kdeglobals.Colors:Button",
    "org.kde.kdeglobals.Colors:Selection",
];
type Settings = HashMap<String, HashMap<String, OwnedVariant>>;

fn relevant(group: &str, key: &str) -> bool {
    GROUPS[1..].contains(&group)
        || matches!(
            (group, key),
            (APPEARANCE, "color-scheme" | "accent-color")
                | ("org.kde.kdeglobals.General", "ColorScheme")
        )
}

pub async fn watch(sender: UnboundedSender<Message>) {
    loop {
        let _ = listen(&sender).await;
        if sender.send(Message::SystemPalette(None)).is_err() {
            return;
        }
        tokio::time::sleep(Duration::from_secs(15)).await;
    }
}

async fn listen(sender: &UnboundedSender<Message>) -> zbus::Result<()> {
    let bus = zbus::Connection::session().await?;
    let proxy = Proxy::new(
        &bus,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    )
    .await?;
    // Subscribe before reading so a switch during startup cannot be missed.
    let changes = proxy
        .receive_signal("SettingChanged")
        .await?
        .filter_map(|msg| {
            let relevant = msg
                .body()
                .deserialize::<(&str, &str, OwnedVariant)>()
                .is_ok_and(|(group, key, _)| relevant(group, key));
            std::future::ready(relevant.then_some(true))
        });
    let owners = proxy
        .receive_owner_changed()
        .await?
        .map(|owner| owner.is_some());
    let mut events = stream::select(changes, owners);
    loop {
        let settings: Settings = proxy.call("ReadAll", &(GROUPS,)).await?;
        if sender
            .send(Message::SystemPalette(palette(settings)))
            .is_err()
            || events.next().await != Some(true)
        {
            return Ok(());
        }
    }
}

fn palette(mut settings: Settings) -> Option<UiPalette> {
    let mut appearance = settings.remove(APPEARANCE)?;
    let dark = match u32::try_from(appearance.remove("color-scheme")?).ok()? {
        1 => true,
        2 => false,
        _ => return None,
    };
    let color = |group: &str, key: &str| {
        let value = settings
            .get(&format!("org.kde.kdeglobals.{group}"))?
            .get(key)?;
        parse_rgb(<&str>::try_from(value).ok()?)
    };
    // KDE can publish its palette and the standard preference in separate signals.
    let mut colors =
        if color("Colors:Window", "BackgroundNormal").is_some_and(|c| c.is_dark() == dark) {
            let mut colors = UiPalette::builtin(dark);
            colors.apply_colors(color);
            colors
        } else {
            super::system_palette("system", Some(dark))
        };
    if let Some((r, g, b)) = appearance
        .remove("accent-color")
        .and_then(|value| <(f64, f64, f64)>::try_from(value).ok())
        .filter(|(r, g, b)| [r, g, b].into_iter().all(|v| (0.0..=1.0).contains(v)))
    {
        let channel = |v: f64| (v * 255.0).round() as u8;
        colors.set_accent(Rgb::new(channel(r), channel(g), channel(b)));
    }
    colors.normalize_background(false);
    Some(colors)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::Str;

    #[test]
    fn color_groups_trigger_reload_before_or_after_scheme_changes() {
        for group in &GROUPS[1..] {
            assert!(relevant(group, "BackgroundNormal"));
            assert!(relevant(group, "ForegroundNormal"));
        }
        assert!(relevant(APPEARANCE, "color-scheme"));
        assert!(!relevant("other", "BackgroundNormal"));
    }

    #[test]
    fn unknown_or_missing_preference_keeps_file_fallback() {
        assert!(palette(Settings::new()).is_none());
        for v in [0_u32, 3] {
            let appearance = HashMap::from([("color-scheme".into(), v.into())]);
            assert!(palette(HashMap::from([(APPEARANCE.into(), appearance)])).is_none());
        }
    }

    #[test]
    fn matching_kde_palette_keeps_text_and_normalizes_tinted_backgrounds() {
        let settings = HashMap::from([
            (
                APPEARANCE.into(),
                HashMap::from([("color-scheme".into(), 1_u32.into())]),
            ),
            (
                "org.kde.kdeglobals.Colors:Window".into(),
                HashMap::from([
                    ("BackgroundNormal".into(), Str::from("12,23,34").into()),
                    ("ForegroundNormal".into(), Str::from("236,237,238").into()),
                ]),
            ),
        ]);
        let colors = palette(settings).unwrap();
        assert_eq!(colors.window, Rgb::new(32, 32, 32));
        assert_eq!(colors.text, Rgb::new(236, 237, 238));
    }
}
