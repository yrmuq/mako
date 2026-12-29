// Copyright (C) 2026 yrmuq
// SPDX-License-Identifier: GPL-3.0-only

use std::io::Write;
use std::sync::mpsc::{self, Sender, SyncSender};
use std::time::Duration;

use zbus::{connection::Builder, Connection as Bus, Proxy};

const SERVICE: &str = "org.kde.KWin";
const LEGACY_SCRIPT: &str = "mako-tray-placement";
const PLACER: &str = "/mako/Placer";

#[derive(Debug, PartialEq, Eq, serde::Deserialize)]
pub struct FullscreenOutput {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub fullscreen: bool,
    pub bottom: u32,
}

struct Placer {
    ready: SyncSender<()>,
    fullscreen: Sender<Vec<FullscreenOutput>>,
}

#[zbus::interface(name = "io.github.yrmuq.mako.Placer")]
impl Placer {
    fn fullscreen(&self, outputs: &str) {
        if let Ok(outputs) = serde_json::from_str::<Vec<FullscreenOutput>>(outputs) {
            if !outputs.is_empty() {
                let _ = self.ready.try_send(());
            }
            let _ = self.fullscreen.send(outputs);
        }
    }
}

fn ready_connection(
    ready: SyncSender<()>,
    fullscreen: Sender<Vec<FullscreenOutput>>,
) -> zbus::Result<Bus> {
    zbus::block_on(
        Builder::session()
            .serve_at(PLACER, Placer { ready, fullscreen })
            .build(),
    )
}

pub struct Kwin {
    bus: Bus,
    plugin: String,
}

pub struct Tracker {
    stop: Sender<()>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Tracker {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Kwin {
    pub fn track(fullscreen: Sender<Vec<FullscreenOutput>>) -> Tracker {
        let (stop, closed) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut reported = false;
            loop {
                match Self::install(fullscreen.clone()) {
                    Ok(_script) => {
                        let _ = closed.recv();
                        break;
                    }
                    Err(error) => {
                        if !reported {
                            eprintln!("MAKO-UI-0003: KWin workspace tracking unavailable: {error}");
                            reported = true;
                        }
                        if fullscreen.send(Vec::new()).is_err()
                            || closed.recv_timeout(Duration::from_secs(5))
                                != Err(mpsc::RecvTimeoutError::Timeout)
                        {
                            break;
                        }
                    }
                }
            }
        });
        Tracker {
            stop,
            worker: Some(worker),
        }
    }

    pub fn install(
        fullscreen: Sender<Vec<FullscreenOutput>>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let (ready, registered) = mpsc::sync_channel(1);
        let bus = ready_connection(ready, fullscreen)?;
        let destination = bus.unique_name().ok_or("missing D-Bus unique name")?;
        let destination = serde_json::to_string(destination.as_str())?;
        let mut builder = tempfile::Builder::new();
        builder.prefix("mako-workspace-").suffix(".js");
        let mut script = if std::env::var_os("FLATPAK_ID").is_some() {
            // Flatpak maps the app cache at the same path on both sides of the sandbox.
            let cache =
                std::env::var_os("XDG_CACHE_HOME").ok_or("missing Flatpak cache directory")?;
            builder.tempfile_in(cache)?
        } else {
            builder.tempfile()?
        };
        writeln!(script, "const makoReadyBus = {destination};")?;
        script.write_all(include_bytes!("../ui/place.js"))?;
        let name = script.path().to_str().ok_or("invalid KWin script path")?;
        let plugin = script
            .path()
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or("invalid KWin script name")?
            .to_owned();
        let id = zbus::block_on(async {
            let scripting =
                Proxy::new(&bus, SERVICE, "/Scripting", "org.kde.kwin.Scripting").await?;
            if !crate::channel::DEV {
                let _ = scripting
                    .call::<_, _, bool>("unloadScript", &(LEGACY_SCRIPT,))
                    .await;
            }
            scripting
                .call::<_, _, i32>("loadScript", &(name, plugin.as_str()))
                .await
        })?;
        if id < 0 {
            return Err("KWin rejected the workspace monitor".into());
        }
        let installed = Self {
            bus: bus.clone(),
            plugin,
        };
        let path = format!("/Scripting/Script{id}");
        zbus::block_on(async {
            let object = Proxy::new(&bus, SERVICE, path.as_str(), "org.kde.kwin.Script").await?;
            if let Err(error) = object.call::<_, _, ()>("run", &()).await {
                if !matches!(&error, zbus::Error::MethodError(name, ..)
                    if name.as_str() == "org.freedesktop.DBus.Error.UnknownObject")
                {
                    return Err(error);
                }
                Proxy::new(&bus, SERVICE, format!("/{id}"), "org.kde.kwin.Script")
                    .await?
                    .call::<_, _, ()>("run", &())
                    .await?;
            }
            Ok::<(), zbus::Error>(())
        })?;
        registered
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "KWin did not initialize the workspace monitor")?;
        Ok(installed)
    }
}

impl Drop for Kwin {
    fn drop(&mut self) {
        zbus::block_on(async {
            if let Ok(scripting) =
                Proxy::new(&self.bus, SERVICE, "/Scripting", "org.kde.kwin.Scripting").await
            {
                let _ = scripting
                    .call::<_, _, bool>("unloadScript", &(self.plugin.as_str(),))
                    .await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a private D-Bus session"]
    fn placement_callback_runs_without_an_application_runtime() {
        let (ready, registered) = mpsc::sync_channel(1);
        let (fullscreen, updates) = mpsc::channel();
        let service = ready_connection(ready, fullscreen).expect("start the placement callback");
        let destination = service.unique_name().unwrap().as_str().to_owned();
        let caller = std::thread::spawn(move || {
            zbus::block_on(async {
                let caller = Bus::session()
                    .await
                    .expect("connect as the placement script");
                let proxy = Proxy::new(
                    &caller,
                    destination.as_str(),
                    PLACER,
                    "io.github.yrmuq.mako.Placer",
                )
                .await
                .unwrap();
                proxy
                    .call::<_, _, ()>("Fullscreen", &("[{\"name\":\"DP-1\",\"x\":1920,\"y\":0,\"fullscreen\":true,\"bottom\":46}]",))
                    .await
                    .unwrap();
            });
        });
        registered.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(
            updates.recv_timeout(Duration::from_secs(3)).unwrap(),
            [FullscreenOutput {
                name: "DP-1".into(),
                x: 1920,
                y: 0,
                fullscreen: true,
                bottom: 46,
            }]
        );
        caller.join().unwrap();
    }
}
