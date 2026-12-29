// Copyright (C) 2026 yrmuq
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::about::LogoTaps;
use crate::config::{InputMode, PrecipitationMode, Settings, ThemePref};
use crate::game::{Command, Startup, TestEvent};
use crate::i18n::{self, Catalog, ID_NAME, ID_QUIT};
use crate::icons;
use crate::pack::{self, Pack};
use crate::season::Date;
use crate::updates::{self, Status};
use crate::visitors::{Kind as VisitorKind, LostChibi};
use crate::weather::{self, Weather};
use crate::{config, theme};
use crate::{Fault, Launch, Session};
use ksni::blocking::TrayMethods;

mod layer;
mod motion;
mod shell;
mod ui;
mod viewport;
use iced::{
    window::{self, Event as Win, Id},
    Size, Subscription, Task,
};
use iced_exwlshell::{
    settings::{ExWlSettings, LayerShellSettings, StartMode},
    shell::ShellEvent,
    to_exwlshell_message,
};
use motion::{Kind as Transition, Motion};
use shell::{Backend, Layout, Screen};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
const ICON: &[u8] = include_bytes!("../resources/icon.png");
static TERMINATING: AtomicBool = AtomicBool::new(false);

extern "C" fn request_shutdown(_signal: libc::c_int) {
    TERMINATING.store(true, Ordering::Relaxed);
}

fn watch_shutdown() -> Result<(), Fault> {
    // The handler leaves scene I/O to the regular event-loop shutdown.
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = request_shutdown as *const () as libc::sighandler_t;
        action.sa_flags = libc::SA_RESTART;
        libc::sigemptyset(&mut action.sa_mask);
        if libc::sigaction(libc::SIGTERM, &action, std::ptr::null_mut()) != 0 {
            return Err(Fault::new(
                "MAKO-UI-0006",
                format!(
                    "Could not register the shutdown handler: {}",
                    std::io::Error::last_os_error()
                ),
            ));
        }
    }
    Ok(())
}

#[derive(Clone)]
pub(crate) enum Action {
    Toggle(i32, i32, Option<String>),
    Configure(bool),
    Pin,
    Quit,
    Add(String),
    Remove(String),
    Favorite(String, bool),
    Move(i32, i32),
    Import,
    Imported(Option<Result<Box<Pack>, Fault>>),
    Uninstall(String),
    Uninstalled(String, Result<(), Fault>),
    Language(String),
    LinkOpened(Option<Fault>),
    Theme(i32),
    InputMode(i32),
    Precipitation(i32),
    SearchCity(String),
    ChooseCity(i32),
    Snow(i32, i32),
    Scale(f32),
    Proportions(i32, i32),
    Preview(bool),
    CallVisitor(VisitorKind),
    TestEvent(i32),
    Date(i32, i32, i32),
    Logo,
    Check,
    Updated(Result<Option<String>, Fault>),
    Link(String),
    HostFinished(Result<(), Fault>),
    Tracking(bool),
}

impl std::fmt::Debug for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::mem::discriminant(self).fmt(f)
    }
}

#[derive(Debug, Clone)]
pub(crate) enum ChibiDialog {
    Add,
    Uninstall(String),
}

#[to_exwlshell_message]
#[derive(Debug, Clone)]
pub(crate) enum Message {
    Act(Action),
    Input(u32, String),
    CommitInput,
    CheckInput,
    Focus(u32, bool),
    Change(u32, i32),
    Tab(usize),
    ShowDialog(ChibiDialog),
    CloseDialog,
    Drag(usize),
    Hover(usize),
    Release,
    Autostart(bool),
    Automatic(bool),
    Position(usize),
    Animate(bool),
    Tiles(bool),
    Zoom(u32),
    Columns(u32),
    LockSize(bool),
    Resize(window::Direction),
    Width(u32),
    Height(u32),
    LogoSize(u32),
    Reset,
    ResetDev,
    Icons,
    CheckBlur(Id, Instant),
    LayerStopped(String),
    Mapped(Id),
    Window(Id, Win),
    Key(Id, iced::keyboard::Key, bool),
    Render(Option<Arc<Panel>>),
    Shell(ShellEvent),
    Frame(Id),
    Tick,
    ThemePoll,
    SystemPalette(Option<theme::UiPalette>),
}
impl Message {
    fn leaves_field(&self, settings: Option<Id>, field: u32) -> bool {
        match self {
            Self::Input(next, _) | Self::Change(next, _) => field != *next,
            Self::Key(id, iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab), _)
            | Self::Window(id, Win::Unfocused | Win::Closed) => Some(*id) == settings,
            Self::Tab(_) => true,
            _ => false,
        }
    }

    fn settings_only(&self, settings: Option<Id>, input: Option<u32>, dragging: bool) -> bool {
        match self {
            Message::Input(..)
            | Message::CheckInput
            | Message::Drag(_)
            | Message::Hover(_)
            | Message::ShowDialog(_)
            | Message::CloseDialog
            | Message::Icons
            | Message::Width(_)
            | Message::Height(_)
            | Message::LogoSize(_)
            | Message::LockSize(_)
            | Message::Resize(_)
            | Message::Automatic(_)
            | Message::Autostart(_)
            | Message::Change(135 | 136 | 138, _)
            | Message::Act(
                Action::Check | Action::Updated(_) | Action::Link(_) | Action::LinkOpened(_),
            ) => true,
            Message::Focus(_, true) => true,
            Message::Focus(_, false) | Message::CommitInput | Message::Tab(_) => {
                matches!(input, None | Some(135 | 136 | 138))
            }
            Message::Release => !dragging,
            Message::Window(id, _) | Message::Key(id, ..) => settings == Some(*id),
            _ => false,
        }
    }
}

struct Tray {
    tx: UnboundedSender<Action>,
    labels: [String; 2],
    icon: Vec<ksni::Icon>,
    summary: String,
}

impl ksni::Tray for Tray {
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.title(),
            description: self.summary.clone(),
            ..Default::default()
        }
    }
    fn id(&self) -> String {
        crate::channel::SLUG.into()
    }
    fn title(&self) -> String {
        crate::channel::NAME.into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icon.clone()
    }
    fn activate(&mut self, x: i32, y: i32) {
        let _ = self
            .tx
            .send(Action::Toggle(x, y, ksni::current_xdg_activation_token()));
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        self.labels
            .iter()
            .enumerate()
            .map(|(index, label)| {
                ksni::menu::StandardItem {
                    label: label.clone(),
                    activate: Box::new(move |this: &mut Self| {
                        let _ = this.tx.send(if index == 0 {
                            Action::Configure(false)
                        } else {
                            Action::Quit
                        });
                    }),
                    ..Default::default()
                }
                .into()
            })
            .collect()
    }
}

struct Entry {
    pack: Pack,
    face: iced::widget::image::Handle,
}
impl Entry {
    fn new(pack: Pack) -> Self {
        let face = crate::draw::portrait(&pack)
            .map(|p| {
                let (w, h) = (p.width(), p.height());
                let data: Vec<_> = p
                    .pixels()
                    .iter()
                    .flat_map(|c| {
                        let c = c.demultiply();
                        [c.red(), c.green(), c.blue(), c.alpha()]
                    })
                    .collect();
                iced::widget::image::Handle::from_rgba(w, h, data)
            })
            .unwrap_or_else(|| iced::widget::image::Handle::from_bytes(ICON));
        Self { pack, face }
    }
}
#[derive(Clone)]
struct ChibiRow {
    id: String,
    name: String,
    face: iced::widget::image::Handle,
    count: i32,
    added: bool,
    builtin: bool,
}
#[derive(Clone)]
pub(crate) struct Panel {
    font: iced::Font,
    font_size: iced::Pixels,
    activation: Option<Arc<str>>,
    panel: Option<Id>,
    layout: Option<Layout>,
    config: Settings,
    scene_unavailable: bool,
    rows: Vec<ChibiRow>,
    catalog: Arc<Catalog>,
    pinned: bool,
    palette: theme::UiPalette,
    graphics: HashMap<&'static str, icons::Icon>,
    motion: Option<Motion>,
}
impl Panel {
    fn surface(&self) -> Option<Layout> {
        self.layout.map(|l| match self.motion {
            Some(m) if m.height > 0 => l.cropped(m.height),
            _ => l,
        })
    }
    fn closing(&self) -> bool {
        self.motion.is_some_and(|m| m.kind == Transition::Close)
    }
}
impl std::fmt::Debug for Panel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Panel")
            .field("layout", &self.layout)
            .finish_non_exhaustive()
    }
}

struct Desktop {
    action_tx: UnboundedSender<Action>,
    commands: Sender<Command>,
    weather: Weather,
    entries: Vec<Entry>,
    counts: HashMap<String, i32>,
    ordinary_counts: Option<HashMap<String, i32>>,
    preview_generation: u64,
    tray: Option<ksni::blocking::Handle<Tray>>,
    taps: LogoTaps,
    updating: Status,
    removing: Option<String>,
    importing: bool,
    import_result: Option<Result<u32, Fault>>,
    save_at: Option<Instant>,
    fault: Arc<std::sync::Mutex<Option<Fault>>>,
    instance: std::os::unix::net::UnixDatagram,
    lost_rx: mpsc::Receiver<LostChibi>,
    bob_rx: mpsc::Receiver<u64>,
    portal_palette: Option<theme::UiPalette>,
    backend: Backend,
    ui: Panel,
    settings: Option<Id>,
    layer: Option<tokio::sync::watch::Sender<Option<Arc<Panel>>>>,
    click: Option<(i32, i32)>,
    screens: Vec<Screen>,
    input: Option<(u32, String)>,
    tab: usize,
    languages: Vec<i18n::Language>,
    icons_expanded: bool,
    save_error: Option<Fault>,
    link_error: Option<Fault>,
    layer_error: Option<Fault>,
    dialog: Option<ChibiDialog>,
    drag: Option<(usize, usize)>,
    last_blur: Option<Instant>,
    panel_focused: bool,
    last_toggle: Option<Instant>,
    autostart_error: Option<Fault>,
    tracking: bool,
    parts: Vec<crate::about::Part>,
}
impl Drop for Desktop {
    fn drop(&mut self) {
        if self.save_at.is_some() {
            self.save();
        }
        if let Some(tray) = self.tray.take() {
            tray.shutdown();
        }
    }
}
impl Desktop {
    fn discover_bob(&mut self, preview: u64) {
        if !self
            .entries
            .iter()
            .any(|entry| entry.pack.id == pack::BOB_ID)
        {
            self.entries.push(Entry::new(pack::bob()));
        }
        if preview == 0 {
            let counts = self.ordinary_counts.as_mut().unwrap_or(&mut self.counts);
            *counts.entry(pack::BOB_ID.into()).or_default() += 1;
        } else if self.ordinary_counts.is_some() && preview == self.preview_generation {
            *self.counts.entry(pack::BOB_ID.into()).or_default() += 1;
        }
        self.refresh_rows();
    }

    fn lose_chibi(&mut self, lost: LostChibi) {
        if lost.preview == 0 {
            if let Some(counts) = &mut self.ordinary_counts {
                if let Some(count) = counts.get_mut(&lost.pack) {
                    *count = (*count - 1).max(0);
                }
                return;
            }
        } else if self.ordinary_counts.is_none() || self.preview_generation != lost.preview {
            return;
        }
        if let Some(count) = self.counts.get_mut(&lost.pack) {
            *count = (*count - 1).max(0);
            self.refresh_rows();
        }
    }

    fn act(&mut self, action: Action) -> Task<Message> {
        match action {
            Action::Toggle(x, y, token) => {
                self.ui.activation = token.map(Arc::from);
                return self.open_panel(Some((x, y)));
            }
            Action::Pin => self.ui.pinned = !self.ui.pinned,
            Action::Configure(chibis) => {
                if chibis {
                    self.tab = 1;
                }
                return self.open_settings();
            }
            Action::Quit => return iced::exit(),
            Action::Tracking(active) => self.tracking = active,
            Action::HostFinished(Err(error)) if error.code == "MAKO-WL-0002" => {
                eprintln!("{error}");
                self.ui.scene_unavailable = true;
                self.refresh_rows();
            }
            Action::HostFinished(result) => {
                *self.fault.lock().unwrap() = result.err();
                return iced::exit();
            }
            Action::Add(ref id) | Action::Remove(ref id) if self.removing.as_ref() == Some(id) => {}
            Action::Import | Action::Uninstall(_) if self.removing.is_some() || self.importing => {}
            Action::Add(id) => {
                if let Some(entry) = self.entries.iter().find(|entry| entry.pack.id == id) {
                    if self.commands.send(Command::Add(entry.pack.clone())).is_ok() {
                        *self.counts.entry(id).or_default() += 1;
                        self.refresh_rows();
                    }
                }
            }
            Action::Remove(id) => {
                if let Some(count) = self.counts.get_mut(&id) {
                    if *count > 0 && self.commands.send(Command::Remove(id)).is_ok() {
                        *count -= 1;
                        self.refresh_rows();
                    }
                }
            }
            Action::Favorite(id, add) => {
                self.import_result = None;
                if add && !self.ui.config.favorites.contains(&id) {
                    self.ui.config.favorites.push(id);
                } else if !add {
                    self.ui.config.favorites.retain(|favorite| *favorite != id);
                }
                self.schedule_save();
                self.refresh_rows();
            }
            Action::Move(from, to) => {
                let visible: Vec<_> = self
                    .ui
                    .config
                    .favorites
                    .iter()
                    .enumerate()
                    .filter(|(_, id)| self.entries.iter().any(|entry| &entry.pack.id == *id))
                    .map(|(index, _)| index)
                    .collect();
                if let (Some(&from), Some(&to)) =
                    (visible.get(from as usize), visible.get(to as usize))
                {
                    let id = self.ui.config.favorites.remove(from);
                    self.ui.config.favorites.insert(to, id);
                    self.schedule_save();
                    self.refresh_rows();
                }
            }
            Action::Import => {
                if self.importing {
                    return Task::none();
                }
                self.import_result = None;
                self.importing = true;

                let tx = self.action_tx.clone();
                let label = self.ui.catalog.text(40).to_owned();
                std::thread::spawn(move || {
                    let selected = rfd::FileDialog::new()
                        .add_filter(label, &["zip"])
                        .pick_file();
                    let result = selected.map(|path| pack::import(&path).map(Box::new));
                    let _ = tx.send(Action::Imported(result));
                });
            }
            Action::Imported(result) => {
                self.importing = false;
                match result {
                    Some(Ok(pack)) => {
                        self.entries.push(Entry::new(*pack));
                        self.import_result = Some(Ok(41));
                        if self.tab == 1 && self.settings.is_some() {
                            self.dialog = Some(ChibiDialog::Add);
                        }
                        self.refresh_rows();
                    }
                    Some(Err(error)) => {
                        eprintln!("{error}");
                        self.import_result = Some(Err(error));
                    }
                    None => {}
                }
            }
            Action::Uninstall(id) => {
                if !matches!(&self.dialog, Some(ChibiDialog::Uninstall(key)) if key == &id)
                    || pack::is_builtin(&id)
                    || self.ui.config.favorites.contains(&id)
                {
                    return Task::none();
                }
                self.close_dialog();
                self.import_result = None;
                let tx = self.action_tx.clone();
                let key = id.clone();
                let done = Box::new(move |result| {
                    let _ = tx.send(Action::Uninstalled(key, result));
                });
                self.removing = Some(id.clone());
                if self
                    .commands
                    .send(Command::Uninstall(id.clone(), done))
                    .is_err()
                {
                    let _ = self.act(Action::Uninstalled(id, Err(host_failure())));
                }
            }
            Action::Uninstalled(id, result) => {
                self.removing = None;
                match result {
                    Ok(()) => {
                        self.entries.retain(|entry| entry.pack.id != id);
                        self.counts.remove(&id);
                        if let Some(counts) = &mut self.ordinary_counts {
                            counts.remove(&id);
                        }
                        self.ui.config.favorites.retain(|favorite| *favorite != id);
                        if self.ui.config.chibi == id {
                            self.ui.config.chibi = pack::BUILTIN_ID.to_owned();
                        }
                        self.save();
                        self.import_result = Some(Ok(62));
                        self.refresh_rows();
                    }
                    Err(error) => {
                        eprintln!("{error}");
                        self.import_result = Some(Err(error));
                    }
                }
            }
            Action::Language(code) => {
                self.ui.config.language = code;
                self.ui.catalog =
                    Arc::new(Catalog::load(&self.languages, &self.ui.config.language));
                let labels = self.tray_labels();
                if let Some(tray) = &self.tray {
                    tray.update(|tray| tray.labels = labels);
                }
                self.schedule_save();

                self.refresh_rows();
            }
            Action::Theme(index) => {
                self.ui.config.theme = match index {
                    1 => ThemePref::Light,
                    2 => ThemePref::Dark,
                    _ => ThemePref::System,
                };
                self.schedule_save();
                self.sync_palette();
            }
            Action::InputMode(index) => {
                self.ui.config.input_mode = match index {
                    1 => InputMode::Background,
                    2 => InputMode::Auto,
                    _ => InputMode::Main,
                };
                self.apply_settings();
            }
            Action::Precipitation(index) => {
                self.ui.config.precipitation = match index {
                    0 => PrecipitationMode::Off,
                    2 => PrecipitationMode::Auto,
                    _ => PrecipitationMode::On,
                };
                self.weather
                    .set_enabled(self.ui.config.precipitation == PrecipitationMode::Auto);
                self.apply_settings();
                let _ = self.commands.send(Command::Weather(self.weather.kind()));
            }
            Action::SearchCity(query) => {
                if query.trim().is_empty() && self.ui.config.weather_location.take().is_some() {
                    self.schedule_save();
                    let _ = self.commands.send(Command::Weather(weather::Kind::Dry));
                }
                self.weather.edit(query);
            }
            Action::ChooseCity(index) => {
                if let Some(place) = usize::try_from(index)
                    .ok()
                    .and_then(|index| self.weather.select(index))
                {
                    self.ui.config.weather_location = Some(place);
                    self.schedule_save();
                    let _ = self.commands.send(Command::Weather(self.weather.kind()));
                }
            }
            Action::Snow(size, speed) => {
                self.ui.config.snow_size = size.clamp(25, 200) as u32;
                self.ui.config.snow_speed = speed.clamp(25, 200) as u32;
                self.apply_settings();
            }
            Action::Scale(pixels) => {
                self.ui.config.set_size_px(pixels);
                self.apply_settings();
            }
            Action::Proportions(width, height) => {
                self.ui.config.width = width.clamp(25, 200) as u32;
                self.ui.config.height = height.clamp(25, 200) as u32;

                self.apply_settings();
            }
            Action::CallVisitor(guest) => {
                let _ = self.act(Action::Preview(true));
                let _ = self.commands.send(Command::Visit(guest));
            }
            Action::TestEvent(id) => {
                let event = match id {
                    0 => TestEvent::Hand,
                    1 => TestEvent::Star,
                    2 => TestEvent::Rift,
                    _ => return Task::none(),
                };
                let _ = self.act(Action::Preview(true));
                let _ = self.commands.send(Command::Test(event));
            }
            Action::Preview(enabled) => {
                if enabled != self.ui.config.preview_date.is_some() {
                    if enabled {
                        self.preview_generation += 1;
                        self.ordinary_counts = Some(self.counts.clone());
                        self.ui.config.preview_date = Some(Date::today());
                    } else {
                        self.ui.config.preview_date = None;
                        self.counts = self.ordinary_counts.take().expect("ordinary scene counts");
                    }
                    let _ = self
                        .commands
                        .send(Command::Appearance(self.ui.config.clone()));
                    self.refresh_rows();
                }
            }
            Action::Date(day, month, year) => {
                if self.ui.config.preview_date.is_some() {
                    self.ui.config.preview_date = Some(Date::new(day, month, year));
                    let _ = self
                        .commands
                        .send(Command::Appearance(self.ui.config.clone()));
                }
            }

            Action::Logo => {
                if self.taps.push(Instant::now()) {
                    self.ui.config.dev_tab = !self.ui.config.dev_tab;
                    self.schedule_save();
                    if !self.ui.config.dev_tab {
                        self.icons_expanded = false;
                        let _ = self.act(Action::Preview(false));
                    }
                }
            }
            Action::Check => {
                if !self.updating.can_check() {
                    return Task::none();
                }
                self.updating = Status::Checking;

                let tx = self.action_tx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(Action::Updated(updates::check()));
                });
            }
            Action::Updated(result) => {
                self.updating = match result {
                    Ok(Some(version)) => Status::Available(version),
                    Ok(None) => Status::Current,
                    Err(error) => {
                        eprintln!("{error}");
                        Status::Failed(error)
                    }
                };
            }
            Action::Link(url) => {
                let tx = self.action_tx.clone();
                std::thread::spawn(move || {
                    let failure = updates::open_link(&url)
                        .err()
                        .map(|error| Fault::new("MAKO-UI-0005", error.to_string()));
                    let _ = tx.send(Action::LinkOpened(failure));
                });
            }
            Action::LinkOpened(error) => {
                if let Some(e) = &error {
                    eprintln!("{e}");
                }
                self.link_error = error;
            }
        }
        self.relayout()
    }

    fn schedule_save(&mut self) {
        self.save_at = Some(Instant::now() + Duration::from_millis(250));
    }

    fn save(&mut self) {
        self.save_at = None;
        self.save_error = self.ui.config.save().err();
        if let Some(error) = &self.save_error {
            self.save_at = Some(Instant::now() + Duration::from_secs(10));
            eprintln!("{error}");
        }
    }

    fn apply_settings(&mut self) {
        self.schedule_save();
        let _ = self
            .commands
            .send(Command::Appearance(self.ui.config.clone()));
    }

    fn tray_labels(&self) -> [String; 2] {
        [
            self.ui.catalog.text(16).into(),
            self.ui.catalog.text(ID_QUIT).into(),
        ]
    }

    fn row(&self, entry: &Entry) -> ChibiRow {
        let id = &entry.pack.id;
        ChibiRow {
            id: id.into(),
            name: match id.as_str() {
                pack::BUILTIN_ID => self.ui.catalog.text(ID_NAME).into(),
                pack::LION_ID => self.ui.catalog.text(64).into(),
                pack::TURTLE_ID => self.ui.catalog.text(68).into(),
                _ => entry.pack.name.as_str().into(),
            },
            face: entry.face.clone(),
            count: self.counts.get(id).copied().unwrap_or(0),
            added: self.ui.config.favorites.contains(id),
            builtin: pack::is_builtin(id),
        }
    }

    fn favorite_rows(&self) -> Vec<ChibiRow> {
        self.ui
            .config
            .favorites
            .iter()
            .filter_map(|id| self.entries.iter().find(|entry| entry.pack.id == *id))
            .map(|entry| self.row(entry))
            .collect()
    }

    fn refresh_rows(&mut self) {
        self.ui.rows = self.favorite_rows();
        if let Some(tray) = &self.tray {
            let count: i32 = self.counts.values().sum();
            let summary = if self.ui.scene_unavailable {
                self.ui.tr(148)
            } else {
                format!("{}: {count}", self.ui.tr(168))
            };
            tray.update(move |t| t.summary = summary);
        }
    }
    fn tick(&mut self) -> Task<Message> {
        if TERMINATING.load(Ordering::Relaxed) {
            return iced::exit();
        }
        let mut activate = [0; 16];
        if let Ok(n) = self.instance.recv(&mut activate) {
            match &activate[..n] {
                b"settings" => return self.update(Message::Act(Action::Configure(false))),
                b"window" if self.ui.panel.is_none() => {
                    self.last_toggle = None;
                    self.last_blur = None;
                    return self.update(Message::Act(Action::Toggle(0, 0, None)));
                }
                _ => {}
            }
        }
        let mut changed = false;
        while let Ok(preview) = self.bob_rx.try_recv() {
            self.discover_bob(preview);
            changed = true;
        }
        while let Ok(lost) = self.lost_rx.try_recv() {
            self.lose_chibi(lost);
            changed = true;
        }
        let previous = self.weather.kind();
        if self.weather.tick(|| self.ui.catalog.code.clone()) && previous != self.weather.kind() {
            let _ = self.commands.send(Command::Weather(self.weather.kind()));
        }
        if self.save_at.is_some_and(|at| Instant::now() >= at) {
            self.save();
        }
        if changed {
            self.publish_panel();
        }
        Task::none()
    }
    fn sync_palette(&mut self) -> bool {
        let palette = if self.ui.config.theme == ThemePref::System {
            self.portal_palette.clone()
        } else {
            None
        }
        .unwrap_or_else(|| theme::system_palette(self.ui.config.theme.key(), None));
        if palette != self.ui.palette {
            self.ui.palette = palette;
            if let Some(tray) = &self.tray {
                let icon = tray_icon(self.ui.palette.window.is_dark());
                tray.update(|t| t.icon = icon);
            }
            self.ui.reload_graphics();
            return true;
        }
        false
    }
    fn publish_panel(&self) {
        if let Some(layer) = &self.layer {
            layer.send_replace(self.ui.panel.map(|_| Arc::new(self.ui.clone())));
        }
    }
    pub fn subscription(&self) -> Subscription<Message> {
        use Message::*;
        let mut list = vec![iced::event::listen_with(|event, _, id| match event {
            iced::Event::Window(event) => Some(Window(id, event)),
            iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                Some(Message::Key(id, key, modifiers.shift()))
            }
            iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) => {
                Some(CheckInput)
            }
            iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => {
                Some(Release)
            }
            _ => None,
        })];
        if self.portal_palette.is_none() {
            list.push(iced::time::every(Duration::from_secs(2)).map(|_| ThemePoll));
        }

        // X11 resize events can coalesce and drop the last redraw of a transition.
        if self.backend == Backend::X11 && self.ui.motion.is_some_and(|m| m.height > 0) {
            if let Some(id) = self.ui.panel {
                list.push(
                    iced::time::every(Duration::from_millis(16))
                        .with(id)
                        .map(|(id, _)| Frame(id)),
                );
            }
        }

        list.push(iced::time::every(Duration::from_millis(150)).map(|_| Tick));
        Subscription::batch(list)
    }
    fn dismiss(&mut self) -> Task<Message> {
        let Some(id) = self.ui.panel.filter(|_| !self.ui.closing()) else {
            return Task::none();
        };
        let animate = self.ui.config.tray_animations && self.backend != Backend::Wayland;
        let height = if animate {
            self.ui.surface().map_or(0, Layout::height)
        } else {
            0
        };
        self.ui.motion = Some(Motion::new(Transition::Close, height, 0));
        if height == 0 && self.layer.is_none() {
            return window::close(id);
        }
        Task::none()
    }

    fn open_panel(&mut self, click: Option<(i32, i32)>) -> Task<Message> {
        if self
            .last_toggle
            .is_some_and(|t| t.elapsed() < Duration::from_millis(220))
        {
            return Task::none();
        }
        self.last_toggle = Some(Instant::now());
        if self.ui.panel.is_some() {
            return self.dismiss();
        }
        if self
            .last_blur
            .is_some_and(|t| t.elapsed() < Duration::from_millis(220))
        {
            return Task::none();
        }

        self.ui.reload_graphics();
        self.click = click;

        if self.backend == Backend::X11 {
            self.screens = shell::x11_screens();
        }
        let layout = shell::layout(
            &self.ui.config,
            self.ui.rows.len() as u32,
            &self.screens,
            self.click,
        );
        let animate = self.ui.config.tray_animations && self.backend != Backend::Wayland;
        let (id, task) = match self.backend {
            Backend::Layer => (Id::unique(), Task::none()),
            Backend::X11 if animate => layout.cropped(1).open(self.backend),
            _ => layout.open(self.backend),
        };
        self.ui.panel = Some(id);
        self.panel_focused = false;
        self.ui.layout = Some(layout);
        self.ui.motion = animate.then(|| Motion::new(Transition::Open, 1, layout.height()));
        task
    }

    fn open_settings(&mut self) -> Task<Message> {
        let dismiss = if self.ui.pinned {
            Task::none()
        } else {
            self.dismiss()
        };
        self.ui.reload_graphics();
        self.languages = i18n::languages();
        if let Some(id) = self.settings {
            return Task::batch([dismiss, window::minimize(id, false), window::gain_focus(id)]);
        }
        let (w, h) = (
            self.ui.config.settings_width,
            self.ui.config.settings_height,
        );
        let (id, task) = window::open(window::Settings {
            size: Size::new(w as f32, h as f32),
            min_size: Some(Size::new(360., 240.)),
            max_size: Some(Size::new(2200., 1800.)),
            resizable: !self.ui.config.lock_window_size,
            platform_specific: window::settings::PlatformSpecific {
                application_id: crate::channel::ID.into(),
                ..Default::default()
            },
            ..Default::default()
        });
        self.settings = Some(id);
        Task::batch([dismiss, task.discard()])
    }

    fn resize_settings(&mut self) -> Task<Message> {
        let Some(id) = self.settings else {
            return Task::none();
        };
        let cfg = &self.ui.config;
        let size = Size::new(cfg.settings_width as f32, cfg.settings_height as f32);
        let locked = cfg.lock_window_size;
        let minimum = if locked { size } else { Size::new(360., 240.) };
        let maximum = if locked {
            size
        } else {
            Size::new(2200., 1800.)
        };
        Task::batch([
            window::set_resizable(id, !locked),
            window::set_min_size(id, Some(minimum)),
            window::set_max_size(id, Some(maximum)),
            window::resize(id, size),
        ])
    }

    fn relayout(&mut self) -> Task<Message> {
        if let Some(id) = self.ui.panel.filter(|_| !self.ui.closing()) {
            let next = shell::layout(
                &self.ui.config,
                self.ui.rows.len() as u32,
                &self.screens,
                self.click,
            );
            if !self
                .ui
                .layout
                .is_some_and(|old| old.same_surface(next, self.backend))
                || !self.ui.config.tray_animations
            {
                self.ui.layout = Some(next);
                self.ui.motion = None;
                if self.layer.is_none() {
                    return next.resize(self.backend, id);
                }
            }
        }
        Task::none()
    }
    fn frame(&mut self, id: Id) -> Task<Message> {
        if self.ui.panel != Some(id) {
            return Task::none();
        }
        let Some(motion) = &mut self.ui.motion else {
            return Task::none();
        };
        let before = motion.height;
        if !self.ui.config.tray_animations || motion.advance(Instant::now()) {
            if motion.kind == Transition::Close {
                motion.height = 0;
                // Retain the last view and palette until the compositor confirms destruction.
                if self.layer.is_none() {
                    return window::close(id);
                }
                return Task::none();
            }
            self.ui.motion = None;
        }
        if self.layer.is_none() {
            if let Some(surface) = self.ui.surface().filter(|s| s.height() != before) {
                return surface.resize(self.backend, id);
            }
        }
        Task::none()
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Tick => return self.tick(),
            Message::ThemePoll | Message::SystemPalette(_) => {
                if let Message::SystemPalette(p) = msg {
                    self.portal_palette = p;
                }
                if self.sync_palette() && self.ui.panel.is_some() {
                    self.publish_panel();
                }
                return Task::none();
            }
            _ => {}
        }
        let was = self.ui.panel;
        let settings_only = msg.settings_only(
            self.settings,
            self.input.as_ref().map(|(id, _)| *id),
            self.drag.is_some(),
        );
        let commit = self
            .input
            .as_ref()
            .is_some_and(|(field, _)| msg.leaves_field(self.settings, *field));
        let settings_only =
            settings_only && !(commit && matches!(self.input, Some((126 | 127, _))));
        let task = if commit {
            let committed = self.handle(Message::CommitInput);
            Task::batch([committed, self.handle(msg)])
        } else {
            self.handle(msg)
        };
        if was != self.ui.panel || (!settings_only && self.ui.panel.is_some()) {
            self.publish_panel();
        }
        task
    }
    fn close_dialog(&mut self) {
        self.dialog = match self.dialog.take() {
            Some(ChibiDialog::Uninstall(_)) => Some(ChibiDialog::Add),
            _ => {
                self.import_result = None;
                None
            }
        };
    }

    fn handle(&mut self, msg: Message) -> Task<Message> {
        use Message::*;
        match msg {
            CheckInput => {
                if let Some((id, _)) = self.input.as_ref() {
                    let n = *id;
                    return iced::widget::operation::is_focused(format!("{n}"))
                        .map(move |focused| Focus(n, focused));
                }
                return Task::none();
            }
            Focus(n, false) if self.input.as_ref().is_some_and(|(id, _)| *id == n) => {
                return self.handle(CommitInput)
            }
            Input(id, value) => {
                if value.len() <= 5 && value.bytes().all(|b| b.is_ascii_digit()) {
                    self.input = Some((id, value));
                }
                return Task::none();
            }
            CommitInput => {
                if let Some((id, value)) = self.input.take() {
                    if let Ok(v) = value.parse() {
                        return self.handle(Change(id, v));
                    }
                }
                return Task::none();
            }
            Change(id, value) => {
                self.input = None;
                let cfg = &self.ui.config;
                let v = value.max(0) as u32;
                let date = cfg.preview_date.unwrap_or_else(Date::today);
                let next = match id {
                    126 => Zoom(v),
                    127 => Columns(v),
                    135 => Width(v),
                    136 => Height(v),
                    138 => LogoSize(v),
                    25 => Act(Action::Proportions(value, cfg.height as i32)),
                    26 => Act(Action::Proportions(cfg.width as i32, value)),
                    50 => Act(Action::Snow(value, cfg.snow_speed as i32)),
                    51 => Act(Action::Snow(cfg.snow_size as i32, value)),
                    54 => Act(Action::Date(value, date.month, date.year)),
                    55 => Act(Action::Date(date.day, value, date.year)),
                    56 => Act(Action::Date(date.day, date.month, value)),
                    _ => return Task::none(),
                };
                return self.handle(next);
            }
            Act(a) => return self.act(a),
            LayerStopped(error) => {
                eprintln!("MAKO-UI-0002: Layer panel unavailable: {error}");
                self.layer_error = Some(Fault::new("MAKO-UI-0002", error));
                self.layer = None;
                self.backend = Backend::Wayland;
                if self.ui.panel.take().is_some() {
                    self.last_toggle = None;
                    self.ui.motion = None;
                    return self.open_panel(self.click);
                }
                return Task::none();
            }
            Tab(n) => {
                self.tab = n;
                self.dialog = None;
                self.drag = None;
                if n == 2 && self.ui.config.auto_updates {
                    return self.act(Action::Check);
                }
                return Task::none();
            }
            ShowDialog(dialog) => {
                self.dialog = Some(dialog);
                self.drag = None;
                return Task::none();
            }
            CloseDialog => {
                self.close_dialog();
                return Task::none();
            }
            Drag(i) => {
                self.drag = Some((i, i));
                return Task::none();
            }
            Hover(i) => {
                if let Some((_, to)) = &mut self.drag {
                    *to = i;
                }
                return Task::none();
            }
            Release => {
                if let Some((from, to)) = self.drag.take() {
                    if from != to {
                        return self.act(Action::Move(from as i32, to as i32));
                    }
                }
                return Task::none();
            }
            Autostart(on) => {
                self.autostart_error = config::apply_autostart(on, true).err();
                if self.autostart_error.is_some() {
                    return Task::none();
                }
                self.ui.config.autostart = on;
            }
            Automatic(on) => self.ui.config.auto_updates = on,
            Position(n) => self.ui.config.panel_position = n.min(8) as u32,
            Animate(on) => self.ui.config.tray_animations = on,
            Tiles(on) => self.ui.config.tiles = on,
            Zoom(value) => self.ui.config.panel_scale = config::panel_scale(value),
            Columns(value) => self.ui.config.tile_columns = value.clamp(3, 6),
            LogoSize(n) => self.ui.config.logo_size = n.clamp(32, 256),
            Resize(direction) => {
                if let Some(id) = self.settings.filter(|_| !self.ui.config.lock_window_size) {
                    return window::drag_resize(id, direction);
                }
                return Task::none();
            }
            LockSize(on) => self.ui.config.lock_window_size = on,
            Width(n) => self.ui.config.settings_width = n.clamp(360, 2200),
            Height(n) => self.ui.config.settings_height = n.clamp(240, 1800),
            Reset => {
                self.input = None;
                self.ui.config.reset_general();
                self.weather.set_enabled(false);
                let _ = self.commands.send(Command::Weather(self.weather.kind()));
                self.apply_settings();
                self.sync_palette();
                return self.act(Action::Language("system".into()));
            }
            Icons => {
                self.icons_expanded = !self.icons_expanded;
                return Task::none();
            }
            ResetDev => {
                self.input = None;
                let cfg = &mut self.ui.config;
                cfg.settings_width = 600;
                cfg.settings_height = 650;
                cfg.logo_size = 100;
                cfg.lock_window_size = true;
                cfg.auto_updates = false;
                cfg.width = 100;
                cfg.height = 100;
                cfg.snow_size = 100;
                cfg.snow_speed = 100;
                self.apply_settings();
                let _ = self.act(Action::Preview(false));
            }
            Shell(event) => {
                match event {
                    ShellEvent::OutputAdded(o) | ShellEvent::OutputUpdated(o) => {
                        self.screens.retain(|m| m.id != o.id);
                        let size = o.logical_size.or_else(|| {
                            o.modes.iter().find(|m| m.current).map(|m| {
                                let s = o.scale_factor.max(1);
                                (m.dimensions.0 / s, m.dimensions.1 / s)
                            })
                        });
                        if let Some(size) = size {
                            self.screens.push(Screen {
                                id: o.id,
                                origin: o.logical_position.unwrap_or(o.location),
                                size,
                            });
                        }
                    }
                    ShellEvent::OutputRemoved(o) => self.screens.retain(|m| m.id != o.id),
                    _ => return Task::none(),
                }
                return self.relayout();
            }
            Mapped(id) => {
                if self.ui.panel == Some(id) && self.backend == Backend::X11 {
                    return window::gain_focus(id);
                }
                return Task::none();
            }
            CheckBlur(id, at) => {
                if self.ui.panel == Some(id) && self.last_blur == Some(at) && !self.ui.pinned {
                    return self.dismiss();
                }
                return Task::none();
            }
            Window(id, event) => match event {
                Win::Focused if self.ui.panel == Some(id) => {
                    self.panel_focused = true;
                    self.last_blur = None;
                    return Task::none();
                }

                Win::Closed => {
                    if self.ui.panel == Some(id) {
                        self.ui.panel = None;
                        self.ui.motion = None;
                        self.ui.layout = None;
                    }
                    if self.settings == Some(id) {
                        self.settings = None;
                        self.dialog = None;
                        self.drag = None;
                        if self.tray.is_none() {
                            return iced::exit();
                        }
                    }
                    return Task::none();
                }
                Win::Unfocused if self.ui.panel == Some(id) && !self.ui.pinned => {
                    // X11 may report the initial unfocused state before the WM grants focus.
                    if self.backend == Backend::X11 && !self.panel_focused {
                        return Task::none();
                    }
                    // Seat changes can produce a leave/enter pair on the same surface.
                    let at = Instant::now();
                    self.last_blur = Some(at);
                    return Task::perform(
                        async { tokio::time::sleep(Duration::from_millis(75)).await },
                        move |_| CheckBlur(id, at),
                    );
                }
                Win::Resized(size) if self.settings == Some(id) => {
                    if self.ui.config.lock_window_size {
                        return Task::none();
                    }

                    let (w, h) = (
                        size.width.round().clamp(360., 2200.) as u32,
                        size.height.round().clamp(240., 1800.) as u32,
                    );
                    if (w, h)
                        != (
                            self.ui.config.settings_width,
                            self.ui.config.settings_height,
                        )
                    {
                        self.ui.config.settings_width = w;
                        self.ui.config.settings_height = h;
                        self.schedule_save();
                    }
                    return Task::none();
                }
                _ => return Task::none(),
            },
            Key(id, iced::keyboard::Key::Named(key), shift) => {
                use iced::keyboard::key::Named;
                if key == Named::Escape {
                    if self.ui.panel == Some(id) {
                        return self.dismiss();
                    }
                    if self.dialog.is_none() {
                        return window::close(id);
                    }
                    self.close_dialog();
                }
                if key == Named::Tab {
                    return if shift {
                        iced::widget::operation::focus_previous()
                    } else {
                        iced::widget::operation::focus_next()
                    };
                }
                return Task::none();
            }
            Frame(id) => return self.frame(id),
            _ => return Task::none(),
        }
        self.schedule_save();
        if matches!(msg, LockSize(_) | Width(_) | Height(_) | ResetDev) {
            return self.resize_settings();
        }
        self.relayout()
    }
}
fn tray_icon(dark: bool) -> Vec<ksni::Icon> {
    let color = if dark {
        [236, 239, 243, 255]
    } else {
        [42, 46, 53, 255]
    };
    [22, 32]
        .map(|size| {
            let mut icon = tiny_skia::Pixmap::new(32, 32).unwrap();
            crate::props::oval(&mut icon, (5.0, 13.5, 22.0, 12.0), color);
            crate::props::oval(&mut icon, (2.0, 11.0, 28.0, 11.0), color);
            crate::props::oval(&mut icon, (9.0, 5.0, 14.0, 13.0), color);
            let mut path = tiny_skia::PathBuilder::new();
            path.move_to(6.0, 15.5);
            path.quad_to(16.0, 19.0, 26.0, 15.5);
            for x in [9.0, 16.0, 23.0] {
                path.move_to(x - 0.15, 20.8);
                path.line_to(x + 0.15, 20.8);
            }
            icon.stroke_path(
                &path.finish().unwrap(),
                &tiny_skia::Paint {
                    blend_mode: tiny_skia::BlendMode::Clear,
                    ..tiny_skia::Paint::default()
                },
                &tiny_skia::Stroke {
                    width: 1.8,
                    line_cap: tiny_skia::LineCap::Round,
                    ..tiny_skia::Stroke::default()
                },
                tiny_skia::Transform::identity(),
                None,
            );
            let mut scaled = tiny_skia::Pixmap::new(size, size).unwrap();
            scaled.draw_pixmap(
                0,
                0,
                icon.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                tiny_skia::Transform::from_scale(size as f32 / 32.0, size as f32 / 32.0),
                None,
            );
            let mut data = scaled.take();
            for pixel in data.as_chunks_mut::<4>().0 {
                let alpha = pixel[3];
                *pixel = [alpha, color[0], color[1], color[2]];
            }
            ksni::Icon {
                width: size as i32,
                height: size as i32,
                data,
            }
        })
        .into()
}

fn host_failure() -> Fault {
    Fault::new(
        "MAKO-UI-0009",
        "The desktop scene thread stopped unexpectedly",
    )
}

pub(crate) fn run(session: Session, launch: Launch) -> Result<(), Fault> {
    let Some(instance) = config::instance(launch)? else {
        return Ok(());
    };
    watch_shutdown()?;
    // Select exactly one display backend before starting worker threads.
    match session {
        Session::X11 => {
            std::env::remove_var("WAYLAND_DISPLAY");
            std::env::remove_var("WAYLAND_SOCKET");
        }
        Session::Wayland => std::env::remove_var("DISPLAY"),
    }
    let mut config = Settings::load()?;
    let (fullscreen, fullscreen_rx) = mpsc::channel();
    let _placement =
        matches!(session, Session::Wayland).then(|| crate::place::Kwin::track(fullscreen));
    let languages = i18n::languages();
    let catalog = Catalog::load(&languages, &config.language);

    let mut entries: Vec<_> = pack::installed().into_iter().map(Entry::new).collect();
    let first = entries
        .iter()
        .find(|entry| entry.pack.id == config.chibi)
        .map(|entry| entry.pack.clone())
        .unwrap_or_else(Pack::builtin);
    let world = crate::world::World::load(&first.id)?;
    let autostart_error = if config.autostart {
        match config::apply_autostart(true, false) {
            Ok(active) => {
                config.autostart = active;
                None
            }
            Err(error) => Some(error),
        }
    } else {
        None
    };
    if world.bob_unlocked() {
        entries.push(Entry::new(pack::bob()));
    }
    let packs: Vec<_> = world
        .chibis()
        .iter()
        .filter_map(|id| {
            entries
                .iter()
                .find(|entry| entry.pack.id == *id)
                .map(|entry| entry.pack.clone())
        })
        .collect();
    let (tx, rx) = unbounded_channel();
    let (commands, game_rx) = mpsc::channel();
    let palette = theme::system_palette(config.theme.key(), None);
    let tray = Tray {
        tx: tx.clone(),
        labels: [catalog.text(16).into(), catalog.text(ID_QUIT).into()],
        icon: tray_icon(palette.window.is_dark()),
        summary: String::new(),
    };
    let tray = match tray
        .assume_sni_available(true)
        .disable_dbus_name(std::env::var_os("FLATPAK_ID").is_some())
        .spawn()
    {
        Ok(handle) => Some(handle),
        Err(error) => {
            eprintln!("MAKO-UI-0004: Could not register the tray icon: {error}");
            None
        }
    };
    let show = launch == Launch::Settings || tray.is_none();
    let mut counts = HashMap::new();
    for pack in &packs {
        *counts.entry(pack.id.clone()).or_default() += 1;
    }
    let (lost_tx, lost_rx) = mpsc::channel();
    let (bob_tx, bob_rx) = mpsc::channel();
    let startup = Startup {
        packs,
        world,
        lost_chibi: Some(lost_tx),
        bob_arrival: Some(bob_tx),
    };
    let game_config = config.clone();
    let game_tx = tx.clone();
    let host = std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match session {
            Session::Wayland => {
                crate::host_wayland::run(game_config, startup, game_rx, fullscreen_rx, |active| {
                    let _ = game_tx.send(Action::Tracking(active));
                })
            }
            Session::X11 => crate::host_x11::run(game_config, startup, game_rx),
        }))
        .unwrap_or_else(|_| Err(host_failure()));
        let _ = game_tx.send(Action::HostFinished(result));
    });
    let weather = Weather::new(
        config.weather_location.clone(),
        config.precipitation == PrecipitationMode::Auto,
    );

    let backend = shell::backend();
    let (sender, commands_rx) = unbounded_channel();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| Fault::new("MAKO-UI-0011", e.to_string()))?;
    runtime.spawn(theme::portal::watch(sender.clone()));
    let font = theme::system_font();
    let settings = iced::Settings {
        id: Some(crate::channel::ID.into()),
        default_text_size: font.size_px.into(),
        default_font: iced::Font {
            family: iced::font::Family::Name(Box::leak(font.family.into_boxed_str())),
            weight: match font.weight {
                0..=349 => iced::font::Weight::Light,
                550.. => iced::font::Weight::Bold,
                _ => iced::font::Weight::Normal,
            },
            ..Default::default()
        },
        ..Default::default()
    };
    let font = settings.default_font;
    let font_size = settings.default_text_size;
    let layer = (backend == Backend::Layer).then(|| layer::start(settings.clone(), sender.clone()));

    let fault = Arc::new(std::sync::Mutex::new(None));
    if show {
        let _ = tx.send(Action::Configure(false));
    }
    if config.auto_updates {
        let _ = tx.send(Action::Check);
    }
    if launch == Launch::Window {
        let _ = tx.send(Action::Toggle(0, 0, None));
    }
    let mut app = Desktop {
        action_tx: tx,
        commands,
        weather,
        entries,
        counts,
        ordinary_counts: None,
        preview_generation: 0,
        tray,
        taps: LogoTaps::default(),
        updating: Status::Idle,
        removing: None,
        importing: false,
        import_result: None,
        save_at: None,
        fault: fault.clone(),
        instance,
        lost_rx,
        bob_rx,
        portal_palette: None,
        backend,
        ui: Panel {
            font,
            font_size,
            activation: None,
            panel: None,
            layout: None,
            config,
            scene_unavailable: false,
            rows: Vec::new(),
            catalog: Arc::new(catalog),
            pinned: false,
            palette,
            graphics: HashMap::new(),
            motion: None,
        },
        settings: None,
        layer,
        click: None,
        screens: Vec::new(),
        input: None,
        tab: 0,
        languages,
        icons_expanded: false,
        save_error: None,
        link_error: None,
        layer_error: None,
        dialog: None,
        drag: None,
        last_blur: None,
        panel_focused: false,
        last_toggle: None,
        autostart_error,
        tracking: matches!(session, Session::X11),
        parts: crate::about::parts(),
    };
    app.refresh_rows();
    let state = RefCell::new(Some((app, rx, commands_rx)));
    let boot = move || {
        let (app, rx, commands_rx) = state.take().expect("single event loop");
        let actions = Task::run(
            iced::futures::stream::unfold(rx, |mut rx| async move {
                rx.recv().await.map(|msg| (msg, rx))
            }),
            Message::Act,
        );
        let events = Task::run(
            iced::futures::stream::unfold(commands_rx, |mut rx| async move {
                rx.recv().await.map(|msg| (msg, rx))
            }),
            std::convert::identity,
        );
        (app, Task::batch([actions, events]))
    };
    let result = iced::daemon(boot, Desktop::update, Desktop::view)
        .settings(settings)
        .title(|app: &Desktop, id| {
            if app.ui.panel == Some(id) {
                crate::channel::TITLE.to_string()
            } else {
                crate::channel::NAME.to_string()
            }
        })
        .subscription(Desktop::subscription)
        .scale_factor(|app: &Desktop, id| app.ui.scale_factor(id))
        .theme(|app: &Desktop, id| app.ui.theme(id))
        .style(|app: &Desktop, t| app.ui.style(t))
        .run();

    host.join().map_err(|_| host_failure())?;
    if let Some(e) = fault.lock().unwrap().take() {
        return Err(e);
    }
    result.map_err(|e| Fault::new("MAKO-UI-0008", e.to_string()))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_in_both_directions_and_rapid_input_commit_the_previous_value() {
        let id = Id::unique();
        for shift in [false, true] {
            let key = iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab);
            assert!(Message::Key(id, key, shift).leaves_field(Some(id), 135));
        }
        assert!(Message::Input(136, "600".into()).leaves_field(Some(id), 135));
        assert!(!Message::Input(135, "650".into()).leaves_field(Some(id), 135));
        assert!(Message::Window(id, Win::Unfocused).leaves_field(Some(id), 135));
        assert!(Message::Window(id, Win::Closed).leaves_field(Some(id), 136));
    }

    #[test]
    fn settings_events_leave_the_pinned_panel_alone_until_its_content_changes() {
        use Message::*;
        let settings = Some(Id::unique());
        let events = [
            Tab(1),
            ShowDialog(ChibiDialog::Add),
            CloseDialog,
            Tab(3),
            Input(138, "105".into()),
            CheckInput,
            Focus(138, true),
            Icons,
            Release,
            Zoom(110),
            Columns(4),
        ];
        let updates: Vec<_> = events
            .iter()
            .enumerate()
            .filter_map(|(i, event)| (!event.settings_only(settings, None, false)).then_some(i))
            .collect();
        assert_eq!(updates, [9, 10]);
        assert!(!Release.settings_only(settings, None, true));
        assert!(!Tab(1).settings_only(settings, Some(126), false));
        assert!(!CommitInput.settings_only(settings, Some(127), false));
    }

    #[test]
    fn the_tray_icon_uses_the_same_monochrome_silhouette_in_both_themes() {
        let light = tray_icon(false);
        let dark = tray_icon(true);
        for (light, dark) in light.iter().zip(&dark) {
            assert_eq!(light.width, dark.width);
            assert!(light
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[0] == 255));
            for (a, b) in light
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .zip(dark.data.as_chunks::<4>().0)
            {
                assert_eq!(a[0], b[0]);
                if a[0] > 0 {
                    assert!(a[1] < b[1]);
                }
            }
        }
    }
}
