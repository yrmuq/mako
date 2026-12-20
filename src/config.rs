// Copyright (C) 2026 yrmuq
// SPDX-License-Identifier: GPL-3.0-only

use std::env;
use std::fs;
use std::io::{self, Write};
use std::os::unix::net::UnixDatagram;
use std::path::PathBuf;

use crate::sim::SPRITE_H;
use crate::weather::Location;
use crate::Fault;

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
        match fs::read_to_string(path()) {
            Ok(text) => Ok(Self::from_config(&text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(Fault::new(
                "MAKO-CFG-0005",
                format!("Could not read preferences: {e}"),
            )),
        }
    }

    fn from_config(text: &str) -> Self {
        let mut settings = Self::default();
        let mut has_favorites = false;
        for line in text.lines() {
            let line = line.trim();
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let raw = value.trim();
            let value = raw.trim_matches('"');
            match key.trim() {
                "autostart" => settings.autostart = value.parse().unwrap_or(settings.autostart),
                "tray_animations" => {
                    settings.tray_animations = value.parse().unwrap_or(settings.tray_animations)
                }
                "auto_updates" => {
                    settings.auto_updates = value.parse().unwrap_or(settings.auto_updates)
                }
                "tiles" => settings.tiles = value.parse().unwrap_or(settings.tiles),
                "lock_window_size" => {
                    settings.lock_window_size = value.parse().unwrap_or(settings.lock_window_size)
                }
                "settings_width" => {
                    settings.settings_width = value
                        .parse()
                        .unwrap_or(settings.settings_width)
                        .clamp(360, 2200)
                }
                "settings_height" => {
                    settings.settings_height = value
                        .parse()
                        .unwrap_or(settings.settings_height)
                        .clamp(240, 1800)
                }
                "logo_size" => {
                    settings.logo_size = value.parse().unwrap_or(settings.logo_size).clamp(32, 256)
                }
                "panel_position" => {
                    settings.panel_position =
                        value.parse().unwrap_or(settings.panel_position).clamp(0, 8)
                }
                "panel_scale" => {
                    settings.panel_scale =
                        panel_scale(value.parse().unwrap_or(settings.panel_scale))
                }
                "tile_columns" => {
                    settings.tile_columns =
                        value.parse().unwrap_or(settings.tile_columns).clamp(3, 6)
                }
                "dev_tab" => settings.dev_tab = value.parse().unwrap_or(false),
                "language" if crate::i18n::valid_code(value) => {
                    settings.language = value.to_ascii_lowercase().replace('_', "-");
                }
                "theme" => {
                    settings.theme = match value {
                        "light" => ThemePref::Light,
                        "dark" => ThemePref::Dark,
                        _ => ThemePref::System,
                    }
                }
                "input_mode" => {
                    settings.input_mode = match value {
                        "background" => InputMode::Background,
                        "auto" => InputMode::Auto,
                        _ => InputMode::Main,
                    }
                }
                "snow_size" => settings.snow_size = proportion(value),
                "snow_speed" => settings.snow_speed = proportion(value),
                "precipitation" => {
                    settings.precipitation = match value {
                        "false" | "off" => PrecipitationMode::Off,
                        "auto" => PrecipitationMode::Auto,
                        _ => PrecipitationMode::On,
                    }
                }
                "weather_location" => {
                    settings.weather_location = serde_json::from_str::<String>(raw)
                        .ok()
                        .and_then(|json| serde_json::from_str::<Location>(&json).ok())
                        .filter(Location::valid);
                }
                "chibi" if crate::pack::safe_id(value) => settings.chibi = value.to_string(),
                "scale" => settings.scale = value.to_owned(),
                "width" => settings.width = proportion(value),
                "height" => settings.height = proportion(value),
                "favorites" => {
                    has_favorites = true;
                    settings.favorites.clear();
                    for id in value.split(',').filter(|id| crate::pack::safe_id(id)) {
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
        settings
    }

    pub fn save(&self) -> Result<(), Fault> {
        let path = path();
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
        let weather_location =
            serde_json::to_string(&weather_location).expect("quoted config string");
        let body = format!(
            "language = \"{}\"\ndev_tab = {}\ntheme = \"{}\"\ninput_mode = \"{}\"\nchibi = \"{}\"\nscale = \"{}\"\nwidth = {}\nheight = {}\nfavorites = \"{}\"\nprecipitation = \"{}\"\nweather_location = {}\nsnow_size = {}\nsnow_speed = {}\nautostart = {}\ntray_animations = {}\nauto_updates = {}\ntiles = {}\nlock_window_size = {}\nsettings_width = {}\nsettings_height = {}\nlogo_size = {}\npanel_position = {}\npanel_scale = {}\ntile_columns = {}\n",
            self.language,
            self.dev_tab,
            match self.theme {
                ThemePref::System => "system",
                ThemePref::Light => "light",
                ThemePref::Dark => "dark",
            },
            match self.input_mode {
                InputMode::Main => "main",
                InputMode::Background => "background",
                InputMode::Auto => "auto",
            },
            self.chibi,
            self.pet_scale(),
            self.width,
            self.height,
            self.favorites.join(","),
            self.precipitation.key(),
            weather_location,
            self.snow_size,
            self.snow_speed,
            self.autostart,
            self.tray_animations,
            self.auto_updates,
            self.tiles,
            self.lock_window_size,
            self.settings_width,
            self.settings_height,
            self.logo_size,
            self.panel_position,
            self.panel_scale,
            self.tile_columns,
        );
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
        temporary.persist(&path).map(|_| ()).map_err(|error| {
            Fault::new(
                "MAKO-CFG-0004",
                format!("Could not replace the config file: {error}"),
            )
        })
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

fn proportion(value: &str) -> u32 {
    value.parse::<u32>().unwrap_or(100).clamp(25, 200)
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

pub fn instance() -> Result<Option<UnixDatagram>, Fault> {
    let home = config_home().join("mako");
    activate(&home).map_err(|error| {
        Fault::new(
            "MAKO-CFG-0006",
            format!("Could not register the settings window: {error}"),
        )
    })
}

fn activate(home: &std::path::Path) -> io::Result<Option<UnixDatagram>> {
    use std::os::{
        linux::net::SocketAddrExt,
        unix::{fs::MetadataExt, net::SocketAddr},
    };
    fs::create_dir_all(home)?;
    let dir = fs::metadata(home)?;
    let name = format!("mako-{}-{}", dir.dev(), dir.ino());
    let addr = SocketAddr::from_abstract_name(name.as_bytes())?;
    match UnixDatagram::bind_addr(&addr) {
        Ok(socket) => {
            socket.set_nonblocking(true)?;
            Ok(Some(socket))
        }
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
            let sender = UnixDatagram::unbound()?;
            sender.set_nonblocking(true)?;
            sender.send_to_addr(b"settings", &addr)?;
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

#[test]
fn second_launch_requests_settings() {
    let dir = tempfile::tempdir().unwrap();
    let socket = activate(dir.path()).unwrap().unwrap();
    assert!(activate(dir.path()).unwrap().is_none());
    let mut buf = [0; 8];
    socket.recv(&mut buf).unwrap();
    assert_eq!(&buf, b"settings");
}

fn path() -> PathBuf {
    config_home().join("mako").join("config.toml")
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
    fn defaults_use_ninety_nine_pixels_at_full_proportions() {
        let settings = Settings::default();
        assert_eq!((settings.width, settings.height), (100, 100));
        assert_eq!(settings.size_px(), 99.0);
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
    desktop_config_home().join("autostart/io.github.yrmuq.mako.desktop")
}

fn launch_command() -> std::io::Result<String> {
    if std::env::var_os("FLATPAK_ID").is_some() {
        return Ok("flatpak run io.github.yrmuq.mako".into());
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

pub fn apply_autostart(enabled: bool, path: &std::path::Path) -> std::io::Result<()> {
    if !enabled {
        return match fs::remove_file(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        };
    }
    let command = launch_command()?;
    let entry = format!("[Desktop Entry]\nType=Application\nName=mako\nExec={command}\nIcon=io.github.yrmuq.mako\nTerminal=false\nStartupNotify=false\nX-KDE-StartupNotify=false\nX-KDE-autostart-after=panel\n");
    if fs::read_to_string(path).is_ok_and(|s| s == entry) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, entry)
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
