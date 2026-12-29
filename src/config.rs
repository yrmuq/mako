// Copyright (C) 2026 yrmuq
// SPDX-License-Identifier: GPL-3.0-only

use std::env;
use std::fs;
use std::io::{self, Write};
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Value};

use crate::sim::SPRITE_H;
use crate::weather::Location;
use crate::{Fault, Launch};

const MIN_SCALE: f32 = 0.2;
const MAX_SCALE: f32 = 2.0;

pub fn panel_scale(value: u32) -> u32 {
    (value.clamp(75, 150) + 2) / 5 * 5
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemePref {
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputMode {
    Main,
    Background,
    Auto,
}

impl InputMode {
    pub fn accepts_input(self, fullscreen: bool) -> bool {
        match self {
            Self::Main => true,
            Self::Background => false,
            Self::Auto => !fullscreen,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrecipitationMode {
    Off,
    On,
    Auto,
}

impl PrecipitationMode {
    pub fn index(self) -> i32 {
        match self {
            Self::Off => 0,
            Self::On => 1,
            Self::Auto => 2,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::On => "on",
            Self::Auto => "auto",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub autostart: bool,
    pub tray_animations: bool,
    pub auto_updates: bool,
    pub tiles: bool,
    pub lock_window_size: bool,
    pub settings_width: u32,
    pub settings_height: u32,
    pub logo_size: u32,
    pub panel_position: u32,
    pub panel_scale: u32,
    pub tile_columns: u32,
    pub preview_date: Option<crate::season::Date>,
    pub language: String,
    pub dev_tab: bool,
    pub theme: ThemePref,
    pub input_mode: InputMode,
    pub precipitation: PrecipitationMode,
    pub weather_location: Option<Location>,
    pub snow_size: u32,
    pub snow_speed: u32,
    pub chibi: String,
    pub scale: String,
    pub width: u32,
    pub height: u32,
    pub favorites: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            autostart: true,
            tray_animations: true,
            auto_updates: false,
            tiles: true,
            lock_window_size: true,
            settings_width: 600,
            settings_height: 650,
            logo_size: 100,
            panel_position: 0,
            panel_scale: 100,
            tile_columns: 3,
            preview_date: None,
            language: "system".into(),
            dev_tab: false,
            theme: ThemePref::System,
            input_mode: InputMode::Main,
            precipitation: PrecipitationMode::On,
            weather_location: None,
            snow_size: 100,
            snow_speed: 100,
            chibi: "bear-girl".to_string(),
            scale: (99.0 / SPRITE_H).to_string(),
            width: 100,
            height: 100,
            favorites: vec![crate::pack::BUILTIN_ID.into()],
        }
    }
}

impl Settings {
    pub fn load() -> Result<Self, Fault> {
        Self::read(&path()).map(|(settings, _)| settings)
    }

    fn read(path: &Path) -> Result<(Self, Option<DocumentMut>), Fault> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound && !path.is_symlink() => {
                return Ok((Self::default(), None));
            }
            Err(e) => {
                return Err(Fault::new(
                    "MAKO-CFG-0005",
                    format!("Could not read preferences: {e}"),
                ))
            }
        };
        let document = text.parse::<DocumentMut>().map_err(|_| {
            Fault::new(
                "MAKO-CFG-0007",
                "Invalid TOML preferences. The file was left unchanged.",
            )
        })?;
        let settings = Self::parse(&document)?;
        Ok((settings, Some(document)))
    }

    #[cfg(test)]
    fn from_config(text: &str) -> Self {
        Self::parse(&text.parse().unwrap()).unwrap()
    }

    fn parse(document: &DocumentMut) -> Result<Self, Fault> {
        let mut settings = Self::default();
        let mut has_favorites = false;
        for (key, item) in document.iter() {
            let invalid = || {
                Fault::new(
                    "MAKO-CFG-0008",
                    format!("Invalid value for {key}. The file was left unchanged."),
                )
            };
            let number = || {
                item.as_integer()
                    .and_then(|n| u32::try_from(n).ok())
                    .or_else(|| item.as_str()?.parse().ok())
                    .ok_or_else(invalid)
            };
            let boolean = || {
                item.as_bool()
                    .or_else(|| item.as_str()?.parse().ok())
                    .ok_or_else(invalid)
            };
            let string = || item.as_str().ok_or_else(invalid);
            match key {
                "autostart" => settings.autostart = boolean()?,
                "tray_animations" => settings.tray_animations = boolean()?,
                "auto_updates" => settings.auto_updates = boolean()?,
                "tiles" => settings.tiles = boolean()?,
                "lock_window_size" => settings.lock_window_size = boolean()?,
                "settings_width" => settings.settings_width = number()?.clamp(360, 2200),
                "settings_height" => settings.settings_height = number()?.clamp(240, 1800),
                "logo_size" => settings.logo_size = number()?.clamp(32, 256),
                "panel_position" => settings.panel_position = number()?.min(8),
                "panel_scale" => settings.panel_scale = panel_scale(number()?),
                "tile_columns" => settings.tile_columns = number()?.clamp(3, 6),
                "dev_tab" => settings.dev_tab = boolean()?,
                "language" => {
                    let code = string()?;
                    if !crate::i18n::valid_code(code) {
                        return Err(invalid());
                    }
                    settings.language = code.to_ascii_lowercase().replace('_', "-");
                }
                "theme" => {
                    settings.theme = match string()? {
                        "light" => ThemePref::Light,
                        "dark" => ThemePref::Dark,
                        "system" => ThemePref::System,
                        _ => return Err(invalid()),
                    }
                }
                "input_mode" => {
                    settings.input_mode = match string()? {
                        "background" => InputMode::Background,
                        "auto" => InputMode::Auto,
                        "main" => InputMode::Main,
                        _ => return Err(invalid()),
                    }
                }
                "snow_size" => settings.snow_size = number()?.clamp(25, 200),
                "snow_speed" => settings.snow_speed = number()?.clamp(25, 200),
                "precipitation" => {
                    settings.precipitation = match item.as_str() {
                        Some("off" | "false") => PrecipitationMode::Off,
                        Some("auto") => PrecipitationMode::Auto,
                        Some("on" | "true") => PrecipitationMode::On,
                        None if boolean()? => PrecipitationMode::On,
                        None => PrecipitationMode::Off,
                        _ => return Err(invalid()),
                    }
                }
                "weather_location" => {
                    if !string()?.is_empty() {
                        let place: Location =
                            serde_json::from_str(string()?).map_err(|_| invalid())?;
                        if !place.valid() {
                            return Err(invalid());
                        }
                        settings.weather_location = Some(place);
                    }
                }
                "chibi" => {
                    if !crate::pack::safe_id(string()?) {
                        return Err(invalid());
                    }
                    settings.chibi = string()?.to_owned();
                }
                "scale" => {
                    let scale = item
                        .as_float()
                        .map(|n| n as f32)
                        .or_else(|| item.as_integer().map(|n| n as f32))
                        .or_else(|| item.as_str()?.parse().ok())
                        .filter(|n| n.is_finite())
                        .ok_or_else(invalid)?;
                    settings.scale = scale.to_string();
                }
                "width" => settings.width = number()?.clamp(25, 200),
                "height" => settings.height = number()?.clamp(25, 200),
                "favorites" => {
                    has_favorites = true;
                    settings.favorites.clear();
                    for id in string()?
                        .split(',')
                        .map(str::trim)
                        .filter(|id| !id.is_empty())
                    {
                        if !crate::pack::safe_id(id) {
                            return Err(invalid());
                        }
                        if !settings.favorites.iter().any(|value| value == id) {
                            settings.favorites.push(id.to_string());
                        }
                    }
                }
                _ => {}
            }
        }
        if !has_favorites && settings.chibi != crate::pack::BUILTIN_ID {
            settings.favorites.push(settings.chibi.clone());
        }
        Ok(settings)
    }

    pub fn save(&self) -> Result<(), Fault> {
        self.write(&path())
    }

    fn write(&self, path: &Path) -> Result<(), Fault> {
        let (_, source) = Self::read(path)?;
        let replace = source.is_some();
        let mut document = source.unwrap_or_default();
        let Some(parent) = path.parent() else {
            return Err(Fault::new(
                "MAKO-CFG-0001",
                "The config path has no directory",
            ));
        };
        fs::create_dir_all(parent).map_err(|error| {
            Fault::new(
                "MAKO-CFG-0002",
                format!("Could not create the config directory: {error}"),
            )
        })?;
        let weather_location = self
            .weather_location
            .as_ref()
            .map_or_else(String::new, |place| {
                serde_json::to_string(place).expect("serializable weather location")
            });
        let mut set = |key: &str, mut value: Value| {
            if let Some(old) = document.get(key).and_then(|item| item.as_value()) {
                *value.decor_mut() = old.decor().clone();
            }
            document[key] = toml_edit::Item::Value(value);
        };
        set("language", self.language.as_str().into());
        set("dev_tab", self.dev_tab.into());
        set("theme", self.theme.key().into());
        set(
            "input_mode",
            match self.input_mode {
                InputMode::Main => "main",
                InputMode::Background => "background",
                InputMode::Auto => "auto",
            }
            .into(),
        );
        set("chibi", self.chibi.as_str().into());
        set("scale", self.pet_scale().to_string().into());
        set("favorites", self.favorites.join(",").into());
        set("precipitation", self.precipitation.key().into());
        set("weather_location", weather_location.into());
        set("autostart", self.autostart.into());
        set("tray_animations", self.tray_animations.into());
        set("auto_updates", self.auto_updates.into());
        set("tiles", self.tiles.into());
        set("lock_window_size", self.lock_window_size.into());
        for (key, value) in [
            ("width", self.width),
            ("height", self.height),
            ("snow_size", self.snow_size),
            ("snow_speed", self.snow_speed),
            ("settings_width", self.settings_width),
            ("settings_height", self.settings_height),
            ("logo_size", self.logo_size),
            ("panel_position", self.panel_position),
            ("panel_scale", self.panel_scale),
            ("tile_columns", self.tile_columns),
        ] {
            set(key, i64::from(value).into());
        }
        let body = document.to_string();
        let temporary = (|| -> io::Result<_> {
            let mut file = tempfile::NamedTempFile::new_in(parent)?;
            file.write_all(body.as_bytes())?;
            file.as_file().sync_all()?;
            Ok(file)
        })()
        .map_err(|error| {
            Fault::new(
                "MAKO-CFG-0003",
                format!("Could not write the config file: {error}"),
            )
        })?;
        persist_file(temporary, path, replace).map_err(|error| {
            Fault::new(
                "MAKO-CFG-0004",
                format!("Could not replace the config file: {error}"),
            )
        })
    }

    pub fn reset_general(&mut self) {
        let defaults = Self::default();
        self.theme = defaults.theme;
        self.language = defaults.language;
        self.tiles = defaults.tiles;
        self.panel_position = defaults.panel_position;
        self.panel_scale = defaults.panel_scale;
        self.tile_columns = defaults.tile_columns;
        self.tray_animations = defaults.tray_animations;
        self.scale = defaults.scale;
        self.input_mode = defaults.input_mode;
        self.precipitation = defaults.precipitation;
    }

    pub fn pet_scale(&self) -> f32 {
        self.scale
            .parse::<f32>()
            .ok()
            .filter(|value| value.is_finite())
            .unwrap_or(1.0)
            .clamp(MIN_SCALE, MAX_SCALE)
    }

    pub fn scales(&self) -> (f32, f32) {
        let scale = self.pet_scale();
        (
            scale * self.width as f32 / 100.0,
            scale * self.height as f32 / 100.0,
        )
    }

    pub fn size_px(&self) -> f32 {
        crate::draw::scene_size(self.scales()).1 as f32
    }

    pub fn size_range_px(&self) -> (f32, f32) {
        let height = self.height_at_unit_scale();
        ((MIN_SCALE * height).round(), (MAX_SCALE * height).round())
    }

    pub fn set_size_px(&mut self, pixels: f32) {
        self.scale = (pixels.round() / self.height_at_unit_scale())
            .clamp(MIN_SCALE, MAX_SCALE)
            .to_string();
    }

    fn height_at_unit_scale(&self) -> f32 {
        SPRITE_H * self.height as f32 / 100.0
    }
}

pub(crate) fn persist_file(
    temporary: tempfile::NamedTempFile,
    path: &Path,
    replace: bool,
) -> io::Result<()> {
    if replace && !path.is_symlink() {
        temporary.persist(path)?;
    } else {
        temporary.persist_noclobber(path)?;
    }
    Ok(())
}

pub(crate) fn ini_value<'a>(text: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            inside = name == section;
        } else if inside {
            if let Some((name, value)) = line.split_once('=') {
                if name.trim() == key {
                    return Some(value.trim());
                }
            }
        }
    }
    None
}

pub fn instance(mode: Launch) -> Result<Option<UnixDatagram>, Fault> {
    let home = config_home().join(crate::channel::SLUG);
    activate(&home, mode).map_err(|error| {
        Fault::new(
            "MAKO-CFG-0006",
            format!("Could not register the settings window: {error}"),
        )
    })
}

fn activate(home: &std::path::Path, mode: Launch) -> io::Result<Option<UnixDatagram>> {
    use std::os::{
        linux::net::SocketAddrExt,
        unix::{fs::MetadataExt, net::SocketAddr},
    };
    fs::create_dir_all(home)?;
    let dir = fs::metadata(home)?;
    let name = format!("{}-{}-{}", crate::channel::SLUG, dir.dev(), dir.ino());
    let addr = SocketAddr::from_abstract_name(name.as_bytes())?;
    match UnixDatagram::bind_addr(&addr) {
        Ok(socket) => {
            socket.set_nonblocking(true)?;
            Ok(Some(socket))
        }
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
            let request: &[u8] = match mode {
                Launch::Settings | Launch::Default => b"settings",
                Launch::Window => b"window",
                Launch::Background | Launch::Help => return Ok(None),
            };
            let sender = UnixDatagram::unbound()?;
            sender.set_nonblocking(true)?;
            sender.send_to_addr(request, &addr)?;
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

#[test]
fn second_launch_requests_settings() {
    let dir = tempfile::tempdir().unwrap();
    let socket = activate(dir.path(), Launch::Default).unwrap().unwrap();
    let mut buf = [0; 16];
    for (mode, expected) in [
        (Launch::Default, "settings"),
        (Launch::Settings, "settings"),
        (Launch::Window, "window"),
    ] {
        assert!(activate(dir.path(), mode).unwrap().is_none());
        let n = socket.recv(&mut buf).unwrap();
        assert_eq!(&buf[..n], expected.as_bytes());
    }
    assert!(activate(dir.path(), Launch::Background).unwrap().is_none());
    assert_eq!(
        socket.recv(&mut buf).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
}

fn path() -> PathBuf {
    config_home().join(crate::channel::SLUG).join("config.toml")
}

pub(crate) fn config_home() -> PathBuf {
    if let Some(value) = env::var_os("XDG_CONFIG_HOME") {
        let path = PathBuf::from(value);
        if path.is_absolute() {
            return path;
        }
    }
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".config")
}

pub(crate) fn desktop_config_home() -> PathBuf {
    if env::var_os("FLATPAK_ID").is_some() {
        env::var_os("HOST_XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .unwrap_or_else(config_home)
    } else {
        config_home()
    }
}

/// Height of the bottom Plasma panel, so the pet stands on its top edge.
/// Zero when there is no bottom panel. X11 already uses the work area.
pub fn bottom_panel(output: Option<&str>, multiple: bool) -> f32 {
    let dir = desktop_config_home();
    let applets =
        fs::read_to_string(dir.join("plasma-org.kde.plasma.desktop-appletsrc")).unwrap_or_default();
    let shell = fs::read_to_string(dir.join("plasmashellrc")).unwrap_or_default();
    let index = if multiple {
        let Some(name) = output else {
            return 0.0;
        };
        let Some(index) = (0..64)
            .find(|i| group_value(&shell, "[ScreenConnectors]", &i.to_string()) == Some(name))
        else {
            return 0.0;
        };
        Some(index)
    } else {
        None
    };
    panel_inset(&applets, &shell, index)
}

fn panel_inset(applets: &str, shell: &str, screen: Option<i32>) -> f32 {
    let mut tallest = 0.0_f32;
    let mut found = false;
    for id in bottom_panel_ids(applets) {
        if let Some(screen) = screen {
            let last = group_value(applets, &format!("[Containments][{id}]"), "lastScreen")
                .and_then(|v| v.parse::<i32>().ok())
                .unwrap_or(0);
            if last.max(0) != screen {
                continue;
            }
        }
        found = true;
        let header = format!("[PlasmaViews][Panel {id}][Defaults]");
        let thickness = group_value(shell, &header, "thickness")
            .and_then(|value| value.parse::<f32>().ok())
            .unwrap_or(44.0);
        tallest = tallest.max(thickness);
    }
    if !found {
        return 0.0;
    }
    tallest.clamp(20.0, 240.0)
}

fn bottom_panel_ids(applets: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut header = "";
    let mut plugin = "";
    let mut location = "";
    let flush = |header: &str, plugin: &str, location: &str, ids: &mut Vec<String>| {
        if plugin == "org.kde.panel" && location == "4" {
            if let Some(id) = containment_id(header) {
                ids.push(id);
            }
        }
    };
    for line in applets.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            flush(header, plugin, location, &mut ids);
            header = line;
            plugin = "";
            location = "";
            continue;
        }
        if let Some(value) = line.strip_prefix("plugin=") {
            plugin = value.trim();
        } else if let Some(value) = line.strip_prefix("location=") {
            location = value.trim();
        }
    }
    flush(header, plugin, location, &mut ids);
    ids
}

fn containment_id(header: &str) -> Option<String> {
    let rest = header.strip_prefix("[Containments][")?;
    let id = rest.strip_suffix(']')?;
    if id.is_empty() || id.contains('[') {
        return None;
    }
    Some(id.to_string())
}

fn group_value<'a>(text: &'a str, header: &str, key: &str) -> Option<&'a str> {
    let mut on = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            on = line == header;
            continue;
        }
        if on {
            if let Some((name, value)) = line.split_once('=') {
                if name.trim() == key {
                    return Some(value.trim());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_profile_survives_resize_and_two_restarts() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../packaging/tests/profile.json")).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut text = String::from("language = 'ru'\nsettings_width = 640\n");
        for (k, v) in fixture["config"].as_object().unwrap() {
            text.push_str(&format!("{k} = {v}\n"));
        }
        fs::write(&path, text).unwrap();
        let mut prefs = Settings::read(&path).unwrap().0;
        assert_eq!(prefs.settings_width, 640);
        prefs.settings_width = 713;
        for _ in 0..2 {
            prefs.write(&path).unwrap();
            prefs = Settings::read(&path).unwrap().0;
            assert_eq!(prefs.settings_width, 713);
            assert_eq!(prefs.language, "ru");
            assert!(!prefs.autostart && !prefs.lock_window_size && !prefs.tray_animations);
            assert_eq!(prefs.favorites, ["bear-girl", "builtin.lion-girl"]);
        }
    }

    #[test]
    fn defaults_use_ninety_nine_pixels_at_full_proportions() {
        let settings = Settings::default();
        assert_eq!((settings.width, settings.height), (100, 100));
        assert_eq!(settings.size_px(), 99.0);
    }

    #[test]
    fn general_reset_keeps_autostart_city_favorites_and_dev_settings() {
        let mut prefs = Settings::from_config("input_mode = 'background'\nprecipitation = 'auto'\nautostart = false\nfavorites = 'cat,dog'\nsettings_width = 777");
        prefs.weather_location = Some(Location {
            id: 1,
            name: "Delft".into(),
            country: "NL".into(),
            admin1: None,
            latitude: 52.0,
            longitude: 4.3,
        });
        prefs.reset_general();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        prefs.write(&path).unwrap();
        let (reloaded, _) = Settings::read(&path).unwrap();
        assert_eq!(reloaded, prefs);
        assert_eq!(prefs.input_mode, InputMode::Main);
        assert_eq!(prefs.precipitation, PrecipitationMode::On);
        assert!(!prefs.autostart && prefs.weather_location.is_some());
        assert_eq!(prefs.favorites, ["cat", "dog"]);
        assert_eq!(prefs.settings_width, 777);
    }

    #[test]
    fn broken_links_and_newly_created_files_are_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::os::unix::fs::symlink("missing.toml", &path).unwrap();
        assert!(Settings::read(&path).is_err());
        assert!(Settings::default().write(&path).is_err());
        assert!(path.is_symlink());
        let entry = dir.path().join("autostart.desktop");
        std::os::unix::fs::symlink("missing.desktop", &entry).unwrap();
        assert!(update_entry(&entry, "test", true, false).is_err());
        assert!(entry.is_symlink());

        let new_path = dir.path().join("other.toml");
        let temporary = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
        fs::write(&new_path, "autostart = false").unwrap();
        assert!(persist_file(temporary, &new_path, false).is_err());
        assert_eq!(fs::read_to_string(new_path).unwrap(), "autostart = false");
    }

    #[test]
    fn editing_preserves_toml_comments_unknown_fields_and_opt_outs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "autostart = false # off\ntray_animations = false # off\nfavorites = 'cat,dog' # pets\n[custom]\nname = 'a # b'\n").unwrap();
        let (mut prefs, _) = Settings::read(&path).unwrap();
        assert!(!prefs.autostart && !prefs.tray_animations);
        assert_eq!(prefs.favorites, ["cat", "dog"]);
        prefs.theme = ThemePref::Dark;
        prefs.write(&path).unwrap();
        let (reloaded, doc) = Settings::read(&path).unwrap();
        let doc = doc.unwrap();
        assert_eq!(reloaded, prefs);
        assert_eq!(doc["custom"]["name"].as_str(), Some("a # b"));
        assert!(doc.to_string().contains("false # off"));
        for malformed in ["autostart = ", "autostart = 1", "favorites = ['cat']"] {
            fs::write(&path, malformed).unwrap();
            assert!(Settings::read(&path).is_err());
            assert!(prefs.write(&path).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), malformed);
        }
    }

    #[test]
    fn existing_sizes_and_precipitation_preferences_are_kept() {
        let settings =
            Settings::from_config("scale = \"0.75\"\nwidth = 90\nprecipitation = false\n");
        assert_eq!(settings.pet_scale(), 0.75);
        assert_eq!((settings.width, settings.height), (90, 100));
        assert_eq!(settings.precipitation, PrecipitationMode::Off);
        assert_eq!(
            Settings::from_config("precipitation = true").precipitation,
            PrecipitationMode::On
        );
        assert_eq!(
            Settings::from_config("precipitation = \"auto\"").precipitation,
            PrecipitationMode::Auto
        );
    }

    #[test]
    fn a_saved_weather_city_round_trips_through_the_config() {
        let json =
            r#"{"id":11,"name":"Воронеж","country":"Россия","latitude":51.67,"longitude":39.2}"#;
        let value = serde_json::to_string(json).unwrap();
        let settings = Settings::from_config(&format!("weather_location = {value}"));
        assert_eq!(settings.weather_location.unwrap().country, "Россия");
    }

    #[test]
    fn pixel_slider_round_trips_at_each_supported_proportion() {
        for height in 25..=200 {
            let mut settings = Settings {
                height,
                ..Settings::default()
            };
            let (min, max) = settings.size_range_px();
            for pixels in min as u32..=max as u32 {
                settings.set_size_px(pixels as f32);
                assert_eq!(settings.size_px(), pixels as f32, "height {height}%");
            }
        }
    }

    #[test]
    fn a_bottom_panel_raises_the_floor_inset() {
        let applets = "\
[Containments][2]
plugin=org.kde.panel
location=3
[Containments][7]
plugin=org.kde.panel
location=4
[Containments][7][General]
AppletOrder=1
";
        let shell = "\
[PlasmaViews][Panel 7][Defaults]
thickness=52
[PlasmaViews][Panel 2][Defaults]
thickness=80
";
        assert_eq!(panel_inset(applets, shell, None), 52.0);
        assert_eq!(panel_inset("", "", None), 0.0);
        assert_eq!(panel_inset(applets, shell, Some(1)), 0.0);
        assert_eq!(panel_inset(applets, shell, Some(0)), 52.0);
    }
}

pub fn autostart_path() -> PathBuf {
    desktop_config_home()
        .join("autostart")
        .join(format!("{}.desktop", crate::channel::ID))
}

fn launch_command() -> std::io::Result<String> {
    if std::env::var_os("FLATPAK_ID").is_some() {
        return Ok(format!("flatpak run {}", crate::channel::ID));
    }
    let exe = match std::env::var_os("APPIMAGE").filter(|p| !p.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => std::env::current_exe()?,
    };
    let path = exe
        .to_str()
        .filter(|s| !s.contains(['\n', '\r']))
        .ok_or_else(|| std::io::Error::other("Invalid executable path"))?;
    let mut quoted = String::new();
    for ch in path.chars() {
        match ch {
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '$' | '`' => {
                quoted.push_str(r"\\");
                quoted.push(ch);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(ch),
        }
    }
    Ok(format!("\"{quoted}\""))
}

pub fn apply_autostart(enabled: bool, explicit: bool) -> Result<bool, Fault> {
    let result = launch_command()
        .and_then(|command| update_entry(&autostart_path(), &command, enabled, explicit));
    result.map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            Fault::new("MAKO-UI-0012", "Another installation owns KDE autostart")
        } else {
            Fault::new(
                "MAKO-UI-0010",
                format!("Could not update KDE autostart: {error}"),
            )
        }
    })
}

fn update_entry(path: &Path, command: &str, enabled: bool, explicit: bool) -> io::Result<bool> {
    let source = match fs::read_to_string(path) {
        Ok(source) => Some(source),
        Err(e) if e.kind() == io::ErrorKind::NotFound && !path.is_symlink() => None,
        Err(e) => return Err(e),
    };
    let id = crate::channel::ID;
    let name = crate::channel::NAME;
    let entry = if let Some(text) = &source {
        let field = |key| ini_value(text, "Desktop Entry", key);
        let exec = field("Exec").unwrap_or_default();
        let executable = exec.strip_suffix(" --background").unwrap_or(exec);
        let flatpak = format!("flatpak run {id}");
        let ours = executable == command
            || (command != flatpak
                && field("Icon") == Some(id)
                && executable.starts_with("\"/")
                && executable.ends_with('"'));
        if !ours {
            if explicit && enabled {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            return Ok(false);
        }
        let disabled = |key| match key {
            "Hidden" | "X-KDE-autostart-disabled" => field(key) == Some("true"),
            "X-GNOME-Autostart-enabled" => field(key) == Some("false"),
            _ => false,
        };
        if !explicit
            && [
                "Hidden",
                "X-KDE-autostart-disabled",
                "X-GNOME-Autostart-enabled",
            ]
            .into_iter()
            .any(disabled)
        {
            return Ok(false);
        }
        if !enabled {
            if explicit {
                fs::remove_file(path)?;
            }
            return Ok(false);
        }
        if !explicit && executable == command {
            return Ok(true);
        }
        let mut inside = false;
        let mut updated = String::new();
        for line in text.lines() {
            if line.trim().starts_with('[') {
                inside = line.trim() == "[Desktop Entry]";
            }
            if inside {
                if let Some((key, _)) = line.split_once('=') {
                    if key.trim() == "Exec" {
                        updated.push_str(&format!("Exec={command} --background\n"));
                        continue;
                    }
                    if explicit && disabled(key.trim()) {
                        continue;
                    }
                }
            }
            updated.push_str(line);
            updated.push('\n');
        }
        updated
    } else if enabled {
        format!("[Desktop Entry]\nType=Application\nName={name}\nExec={command} --background\nIcon={id}\nTerminal=false\nStartupNotify=false\nX-KDE-StartupNotify=false\nX-KDE-autostart-after=panel\n")
    } else {
        return Ok(false);
    };
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Invalid autostart path"))?;
    fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(entry.as_bytes())?;
    temporary.as_file().sync_all()?;
    persist_file(temporary, path, source.is_some())?;
    Ok(true)
}

#[test]
fn kde_opt_out_and_package_ownership_survive_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.desktop");
    let app = "\"/old/mako.AppImage\"";
    let moved = "\"/new/mako.AppImage\"";
    let flatpak = format!("flatpak run {}", crate::channel::ID);
    assert!(update_entry(&path, app, true, false).unwrap());
    let hidden = fs::read_to_string(&path).unwrap() + "Hidden=true\nComment=local\n";
    fs::write(&path, &hidden).unwrap();
    assert!(!update_entry(&path, moved, true, false).unwrap());
    assert_eq!(fs::read_to_string(&path).unwrap(), hidden);
    assert!(update_entry(&path, app, true, true).unwrap());
    assert!(update_entry(&path, moved, true, false).unwrap());
    let updated = fs::read_to_string(&path).unwrap();
    assert!(updated.contains(moved) && updated.contains("Comment=local"));
    assert!(!updated.contains("Hidden=true"));
    assert!(!update_entry(&path, &flatpak, true, false).unwrap());
    assert_eq!(
        update_entry(&path, &flatpak, true, true)
            .unwrap_err()
            .kind(),
        io::ErrorKind::AlreadyExists
    );
    assert!(!update_entry(&path, &flatpak, false, true).unwrap());
    assert_eq!(fs::read_to_string(&path).unwrap(), updated);
    assert!(!update_entry(&path, moved, false, true).unwrap());
    assert!(update_entry(&path, &flatpak, true, false).unwrap());
    assert!(!update_entry(&path, app, true, false).unwrap());
    assert!(!update_entry(&path, app, false, true).unwrap());
    assert!(fs::read_to_string(&path).unwrap().contains(&flatpak));
}

pub fn home() -> PathBuf {
    env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}
impl ThemePref {
    pub fn key(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }
}
#[cfg(test)]
mod tray_tests {
    use super::*;
    #[test]
    fn panel_size_and_window_defaults_match_the_other_desktops() {
        let c = Settings::default();
        assert_eq!(
            (c.settings_width, c.settings_height, c.logo_size),
            (600, 650, 100)
        );
        assert!(c.lock_window_size && c.tiles && !c.dev_tab);
        assert_eq!(
            [50, 76, 78, 102, 103, 200].map(panel_scale),
            [75, 75, 80, 100, 105, 150]
        );
        let c = Settings::from_config("language = \"pt_BR\"\ndev_tab = true\ntiles = true\nlock_window_size = false\nlogo_size = 96\npanel_scale = 52");
        assert_eq!(c.language, "pt-br");
        assert!(c.dev_tab && c.tiles && !c.lock_window_size);
        assert_eq!((c.logo_size, c.panel_scale), (96, 75));
    }

    #[test]
    fn legacy_settings_keep_the_roster_and_get_tray_defaults() {
        let c = Settings::from_config("language = \"ru\"\nfavorites = \"\"\nwidth = 110");
        assert_eq!(c.language, "ru");
        assert!(c.favorites.is_empty());
        assert_eq!(c.width, 110);
        assert!(c.autostart && c.tray_animations && !c.auto_updates);
        let c=Settings::from_config("tile_columns = 0\npanel_scale = 300\nautostart = false\ntray_animations = false\nauto_updates = true");
        assert_eq!((c.tile_columns, c.panel_scale), (3, 150));
        assert!(!c.autostart && !c.tray_animations && c.auto_updates);
    }
}
