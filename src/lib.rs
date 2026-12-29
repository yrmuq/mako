// Copyright (C) 2026 yrmuq
// SPDX-License-Identifier: GPL-3.0-only

mod about;
mod app;
mod channel;
mod combat;
mod config;
mod desktop;
mod draw;
mod event_art;
mod festive;
mod game;
mod host_wayland;
mod host_x11;
mod i18n;
mod icons;
mod interactions;
mod lion;
mod mounts;
mod pack;
mod place;
mod props;
mod rag;
mod ramps;
mod season;
mod sim;
mod sky;
mod sled;
mod snowman;
mod theme;
mod updates;
mod visitor_art;
mod visitors;
mod weather;
mod world;
mod x11_input;

use std::env;
use std::fmt;

pub use app::startup_room;

#[derive(Debug, Clone)]
pub struct Fault {
    pub code: &'static str,
    message: String,
}

impl Fault {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Launch {
    Default,
    Background,
    Settings,
    Window,
    Help,
}

impl Launch {
    fn parse(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<Self, Fault> {
        let Some(arg) = args.next() else {
            return Ok(Self::Default);
        };
        let mode = match arg.to_str() {
            Some("--settings") => Self::Settings,
            Some("--window") => Self::Window,
            Some("--background") => Self::Background,
            Some("--help" | "-h") => Self::Help,
            _ => return Err(Fault::new("MAKO-CLI-0001", "Unknown option. See --help.")),
        };
        if args.next().is_some() {
            return Err(Fault::new(
                "MAKO-CLI-0002",
                "Choose a single startup option. See --help.",
            ));
        }
        Ok(mode)
    }
}

pub fn run() -> Result<(), Fault> {
    let launch = Launch::parse(env::args_os().skip(1))?;
    if launch == Launch::Help {
        println!("{} — a desktop pet for KDE Plasma\n\nDrag with the left button and release to throw. Open settings from the tray.\n\n  --window    Open the tray panel\n  --background  Run in the tray\n  --settings  Open settings at startup\n  --help      Show this help", crate::channel::NAME);
        return Ok(());
    }
    desktop::run(session()?, launch)
}

#[test]
fn startup_mode_is_validated_before_session_and_activation() {
    for (flag, expected) in [
        ("--window", Launch::Window),
        ("--settings", Launch::Settings),
        ("--background", Launch::Background),
        ("-h", Launch::Help),
    ] {
        assert_eq!(Launch::parse([flag.into()].into_iter()).unwrap(), expected);
    }
    assert!(Launch::parse(["--unknown".into()].into_iter()).is_err());
    assert!(Launch::parse(["--window".into(), "--settings".into()].into_iter()).is_err());
}

#[derive(Clone, Copy)]
enum Session {
    Wayland,
    X11,
}

fn session() -> Result<Session, Fault> {
    let kind = env::var("XDG_SESSION_TYPE")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let wayland = env::var_os("WAYLAND_DISPLAY").is_some();
    let x11 = env::var_os("DISPLAY").is_some();
    if kind == "wayland" || (wayland && kind != "x11") {
        if !wayland {
            return Err(Fault::new(
                "MAKO-SESS-0001",
                "This Wayland session has no WAYLAND_DISPLAY, and X11 will not be used",
            ));
        }
        return Ok(Session::Wayland);
    }
    if kind == "x11" || x11 {
        return Ok(Session::X11);
    }
    Err(Fault::new(
        "MAKO-SESS-0002",
        "No Wayland or X11 session is available",
    ))
}
