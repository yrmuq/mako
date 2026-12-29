use super::{Message, Settings as Config};
use iced::{window, Point, Size, Task};
use iced_exwlshell::reexport::{Anchor, LayerSize, Margin, NewLayerShellSettings, OutputOption};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, OnceLock,
};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{
    globals::registry_queue_init, protocol::wl_registry, Connection, Dispatch, QueueHandle,
};
use x11rb::{connection::Connection as _, protocol::randr::ConnectionExt as _};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Layer,
    Wayland,
    X11,
}

struct Registry;
impl Dispatch<wl_registry::WlRegistry, wayland_client::globals::GlobalListContents> for Registry {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &wayland_client::globals::GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

pub use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1 as Activation;
wayland_client::delegate_noop!(Registry: ignore Activation);

use wayland_protocols::wp::alpha_modifier::v1::client::{
    wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1 as AlphaSurface,
    wp_alpha_modifier_v1::WpAlphaModifierV1 as AlphaManager,
};
wayland_client::delegate_noop!(Registry: ignore AlphaManager);
wayland_client::delegate_noop!(Registry: ignore AlphaSurface);

#[derive(Clone)]
pub struct Fade {
    manager: AlphaManager,
    queue: QueueHandle<Registry>,
    surface: Arc<OnceLock<AlphaSurface>>,
}
impl Fade {
    fn attach(&self, surface: &WlSurface) {
        self.surface
            .get_or_init(|| self.manager.get_surface(surface, &self.queue, ()));
    }

    pub fn apply(&self, panel: &super::Panel) -> Option<Layout> {
        let alpha = self.surface.get()?;
        let layout = panel.layout?;
        let (height, opacity) = match panel.motion {
            Some(m) if m.height > 0 => {
                let line = iced::advanced::text::LineHeight::default().to_absolute(panel.font_size);
                m.slide(layout.height(), line.0 * layout.scale)
            }
            _ => (layout.height(), u32::MAX),
        };
        alpha.set_multiplier(opacity);
        Some(layout.cropped(height))
    }

    pub fn detach(&mut self) {
        if let Some(alpha) = std::mem::take(&mut self.surface).get() {
            alpha.destroy();
        }
    }
}

pub fn protocols() -> (Option<Activation>, Option<Fade>) {
    let connection = iced_exwlshell::get_wlconnection();
    let Ok((globals, queue)) = registry_queue_init::<Registry>(&connection) else {
        return (None, None);
    };
    let queue = queue.handle();
    let activation = globals.bind(&queue, 1..=1, ()).ok();
    let fade = globals.bind(&queue, 1..=1, ()).ok().map(|manager| Fade {
        manager,
        queue,
        surface: Default::default(),
    });
    (activation, fade)
}

fn with_surface(
    id: window::Id,
    f: impl FnOnce(Option<WlSurface>) + Send + 'static,
) -> Task<Message> {
    use raw_window_handle::RawWindowHandle;
    use wayland_client::{backend::ObjectId, Proxy};
    window::run(id, move |window| {
        let surface = || {
            let handle = window.window_handle().ok()?;
            let RawWindowHandle::Wayland(raw) = handle.as_raw() else {
                return None;
            };
            // SAFETY: window::run borrows the live layer surface and no raw handle escapes.
            let object =
                unsafe { ObjectId::from_ptr(WlSurface::interface(), raw.surface.as_ptr().cast()) }
                    .ok()?;
            WlSurface::from_id(&iced_exwlshell::get_wlconnection(), object).ok()
        };
        f(surface());
    })
    .discard()
}

// Pass the tray's one-shot activation token to the mapped layer without grabbing the keyboard.
pub fn activate(id: window::Id, protocol: Activation, token: Arc<str>) -> Task<Message> {
    with_surface(id, move |surface| {
        if let Some(surface) = surface {
            protocol.activate(token.to_string(), &surface);
        }
    })
}

// Wait for the compositor before moving a bottom-anchored surface with its previous buffer.
pub fn next_frame(
    id: window::Id,
    sender: tokio::sync::mpsc::UnboundedSender<Message>,
    fade: Option<Fade>,
    pending: Arc<AtomicBool>,
) -> Task<Message> {
    use wayland_client::{
        backend::{self, ObjectData, ObjectId},
        protocol::{wl_callback::WlCallback, wl_surface},
        Proxy,
    };
    struct Frame {
        id: window::Id,
        sender: tokio::sync::mpsc::UnboundedSender<Message>,
        pending: Arc<AtomicBool>,
    }
    impl Frame {
        fn ready(&self) {
            self.pending.store(false, Ordering::Relaxed);
            let _ = self.sender.send(Message::Frame(self.id));
        }
    }
    impl ObjectData for Frame {
        fn event(
            self: Arc<Self>,
            _: &backend::Backend,
            _: backend::protocol::Message<ObjectId, std::os::fd::OwnedFd>,
        ) -> Option<Arc<dyn ObjectData>> {
            self.ready();
            None
        }
        fn destroyed(&self, _: ObjectId) {}
    }
    with_surface(id, move |surface| {
        let frame = Arc::new(Frame {
            id,
            sender,
            pending,
        });
        if let Some(surface) = surface {
            if let Some(fade) = fade {
                fade.attach(&surface);
            }
            if surface
                .send_constructor::<WlCallback>(wl_surface::Request::Frame {}, frame.clone())
                .is_ok()
            {
                surface.commit();
                return;
            }
        }
        frame.ready();
    })
}

pub fn backend() -> Backend {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("WAYLAND_SOCKET").is_none()
    {
        return Backend::X11;
    }
    // A registry probe must not consume an inherited one-shot socket.
    if std::env::var_os("WAYLAND_SOCKET").is_none() {
        if let Ok(conn) = Connection::connect_to_env() {
            if let Ok((globals, _)) = registry_queue_init::<Registry>(&conn) {
                if globals.contents().with_list(|list| {
                    list.iter()
                        .any(|g| g.interface == "zwlr_layer_shell_v1" && g.version >= 4)
                }) {
                    return Backend::Layer;
                }
            }
        }
    }
    Backend::Wayland
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub id: u32,
    pub origin: (i32, i32),
    pub size: (i32, i32),
}

impl Screen {
    fn contains(&self, (x, y): (i32, i32)) -> bool {
        x >= self.origin.0
            && y >= self.origin.1
            && x < self.origin.0.saturating_add(self.size.0)
            && y < self.origin.1.saturating_add(self.size.1)
    }
}

pub fn x11_screens() -> Vec<Screen> {
    let Ok((conn, index)) = x11rb::connect(None) else {
        return vec![];
    };
    let root = &conn.setup().roots[index];
    if let Some(reply) = conn
        .randr_get_monitors(root.root, true)
        .ok()
        .and_then(|c| c.reply().ok())
    {
        if !reply.monitors.is_empty() {
            return reply
                .monitors
                .iter()
                .map(|m| Screen {
                    id: m.name,
                    origin: (m.x.into(), m.y.into()),
                    size: (m.width.into(), m.height.into()),
                })
                .collect();
        }
    }
    vec![Screen {
        id: 0,
        origin: (0, 0),
        size: (root.width_in_pixels.into(), root.height_in_pixels.into()),
    }]
}

pub const TILE: u32 = 92;
pub const GAP: u32 = 6;
pub const PADDING: u32 = 8;
pub const HEADER: u32 = 52;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub scale: f32,
    pub width: u32,
    pub devices: u32,
    layer_height: u32,
    height: u32,
    pub anchor: Anchor,
    pub margin: Margin,
    pub output: Option<u32>,
    pub point: Point,
}

impl Layout {
    pub fn same_surface(self, next: Self, backend: Backend) -> bool {
        // The compositor places anchored layers. Late monitor coordinates only affect X11.
        if backend == Backend::Layer {
            Self {
                point: next.point,
                ..self
            } == next
        } else {
            self == next
        }
    }

    // Surface dimensions include the tray zoom. Iced lays out widgets before zooming.
    pub fn logical(self, pixels: u32) -> f32 {
        pixels as f32 / self.scale
    }
    pub fn height(self) -> u32 {
        self.height
    }
    pub fn top(self) -> bool {
        self.anchor.contains(Anchor::Top)
    }
    pub fn cropped(mut self, height: u32) -> Self {
        if !self.top() {
            self.point.y += self.height as f32 - height as f32;
        }
        self.height = height;
        self
    }
    pub fn window_size(self) -> Size {
        Size::new(self.logical(self.width), self.logical(self.height))
    }
    pub fn layer_size(self) -> LayerSize {
        LayerSize::px(self.width, self.layer_height)
    }
    pub fn open_layer(self, id: window::Id) -> Task<Message> {
        let settings = NewLayerShellSettings {
            size: self.layer_size(),
            anchor: self.anchor,
            margin: Some(self.margin),
            exclusive_zone: Some(0),
            output_option: self
                .output
                .map(OutputOption::GlobalName)
                .unwrap_or_default(),
            namespace: Some(crate::channel::PANEL.into()),
            ..Default::default()
        };
        Task::done(Message::NewLayerShell { id, settings })
    }
    pub fn open(self, backend: Backend) -> (window::Id, Task<Message>) {
        let x11 = backend == Backend::X11;
        let (id, task) = window::open(window::Settings {
            size: self.window_size(),
            decorations: false,
            resizable: false,
            transparent: true,
            position: if x11 {
                window::Position::Specific(self.point)
            } else {
                window::Position::Default
            },
            level: window::Level::AlwaysOnTop,
            platform_specific: window::settings::PlatformSpecific {
                application_id: crate::channel::PANEL.into(),
                ..Default::default()
            },
            ..Default::default()
        });
        (id, task.map(Message::Mapped))
    }
    pub fn resize(self, backend: Backend, id: window::Id) -> Task<Message> {
        match backend {
            Backend::Layer => Task::batch([
                Task::done(Message::LayoutChange {
                    id,
                    anchor: self.anchor,
                    size: self.layer_size(),
                }),
                Task::done(Message::MarginChange {
                    id,
                    margin: self.margin,
                }),
            ]),
            Backend::X11 => Task::batch([
                window::resize(id, self.window_size()),
                window::move_to(id, self.point),
            ]),
            Backend::Wayland => window::resize(id, self.window_size()),
        }
    }
}

pub fn layout(cfg: &Config, count: u32, screens: &[Screen], click: Option<(i32, i32)>) -> Layout {
    let hit = click
        .filter(|p| *p != (0, 0))
        .and_then(|p| screens.iter().find(|m| m.contains(p)).map(|m| (*m, p)));
    let screen = hit
        .map(|(m, _)| m)
        .or_else(|| screens.first().copied())
        .unwrap_or(Screen {
            id: 0,
            origin: (0, 0),
            size: (1920, 1080),
        });
    let (w, h) = screen.size;
    let columns = cfg.tile_columns;
    let base_width = if cfg.tiles {
        2 * PADDING + columns * TILE + (columns - 1) * GAP
    } else {
        300
    };
    let available = (w - 16).max(1) as u32;
    let (numerator, denominator) = if (base_width * cfg.panel_scale).div_ceil(100) > available {
        (available, base_width)
    } else {
        (cfg.panel_scale, 100)
    };
    let scale = numerator as f32 / denominator as f32;
    let scaled = |n: u32| (n * numerator).div_ceil(denominator);
    let width = scaled(base_width);

    let content = if cfg.tiles {
        (count.div_ceil(columns) * (TILE + GAP)).saturating_sub(GAP)
    } else {
        count * (44 + GAP)
    };
    let devices = scaled(HEADER + content.clamp(88, 420)).min((h - 24).max(1) as u32);
    // Reserve room on the inward side of a side-mounted panel without moving its header.
    let side = matches!(cfg.panel_position, 4 | 5);
    let mut inset = 8;
    if side {
        inset = ((h - devices as i32) / 2).max(8);
    } else if let Some((m, (cx, cy))) = hit.filter(|_| cfg.panel_position == 0) {
        let (px, py) = (cx - m.origin.0, cy - m.origin.1);
        if px.min(w - px) < py.min(h - py) {
            inset = (py.min(h - py) - devices as i32 / 2).max(8);
        }
    }
    let height = devices;
    let layer_height = devices;
    let right = (w - width as i32 - 8).max(8);
    let bottom = (h - height as i32).max(8);
    let mut anchor = match cfg.panel_position {
        1 => Anchor::Top | Anchor::Left,
        2 => Anchor::Top,
        3 => Anchor::Top | Anchor::Right,
        4 => Anchor::Bottom | Anchor::Left,
        5 => Anchor::Bottom | Anchor::Right,
        6 => Anchor::Bottom | Anchor::Left,
        7 => Anchor::Bottom,
        _ => Anchor::Bottom | Anchor::Right,
    };
    let mut margin = Margin {
        top: 8,
        bottom: 0,
        left: 8,
        right: 8,
    };
    let mut x = if anchor.contains(Anchor::Left) {
        8
    } else if anchor.contains(Anchor::Right) {
        right
    } else {
        (right + 8) / 2
    };
    let mut y = if anchor.contains(Anchor::Top) {
        8
    } else if anchor.contains(Anchor::Bottom) {
        bottom
    } else {
        (bottom + 8) / 2
    };
    if side {
        margin.bottom = inset;
        y = h - height as i32 - inset;
    }
    if let Some((m, (cx, cy))) = hit.filter(|_| cfg.panel_position == 0) {
        let (px, py) = (cx - m.origin.0, cy - m.origin.1);
        if px.min(w - px) < py.min(h - py) {
            let left = px < w / 2;
            let top = py < h / 2;
            anchor = (if top { Anchor::Top } else { Anchor::Bottom })
                | if left { Anchor::Left } else { Anchor::Right };
            let offset = if top { 0 } else { (height - devices) as i32 };
            y = (py - devices as i32 / 2 - offset).clamp(8, bottom);
            if top {
                margin.top = y;
            } else {
                margin.bottom = h - y - height as i32;
            }
            x = if left {
                (px * 2 + 8).min(right)
            } else {
                (right - 2 * (w - px)).max(8)
            };
        } else {
            let top = py < h / 2;
            anchor = Anchor::Left | if top { Anchor::Top } else { Anchor::Bottom };
            x = (px - width as i32 / 2).clamp(8, right);
            margin.left = x;
            y = if top {
                (py * 2 + 8).min(bottom)
            } else {
                (bottom - 2 * (h - py)).max(8)
            };
        }
    }
    Layout {
        scale,
        width,
        devices,
        layer_height,
        height,
        anchor,
        margin,
        output: hit.map(|(m, _)| m.id),
        point: Point::new((screen.origin.0 + x) as f32, (screen.origin.1 + y) as f32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn late_monitor_coordinates_do_not_interrupt_layer_opening() {
        let cfg = Config::default();
        let initial = layout(&cfg, 1, &[], None);
        let monitor = Screen {
            id: 1,
            origin: (0, 0),
            size: (1280, 800),
        };
        let actual = layout(&cfg, 1, &[monitor], None);
        assert!(initial.same_surface(actual, Backend::Layer));
        assert!(!initial.same_surface(actual, Backend::X11));
        assert!(!initial.same_surface(layout(&cfg, 7, &[monitor], None), Backend::Layer));
    }

    #[test]
    fn slots_stay_square_and_rows_grow_up_from_panel() {
        let cfg = Config {
            tiles: true,
            ..Default::default()
        };
        let row = layout(&cfg, 2, &[], None);
        let full = layout(&cfg, 3, &[], None);
        let two = layout(&cfg, 4, &[], None);
        assert_eq!(row, full);
        assert_eq!(row.width, 2 * PADDING + 3 * TILE + 2 * GAP);
        assert_eq!(two.height() - row.height(), TILE + GAP);
        assert_eq!(two.margin.bottom, 0);
        assert_eq!(
            two.point.y + two.height() as f32,
            row.point.y + row.height() as f32
        );
    }
}
