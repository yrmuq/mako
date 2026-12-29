// Copyright (C) 2026 yrmuq
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ClipOrdering, ColormapAlloc, ConfigureWindowAux,
    ConnectionExt, CreateGCAux, CreateWindowAux, EventMask, Gcontext, ImageFormat, PropMode,
    Rectangle, Screen, StackMode, VisualClass, Window, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::wrapper::ConnectionExt as _;

use crate::app::{startup_room, App, Pointer};
use crate::config::Settings;
use crate::game::{Command, Game, PointerTarget, Startup};
use crate::season::OverlayImage;
use crate::x11_input::{Atoms, Fullscreen, InputRegion};
use crate::Fault;

struct PetWindow {
    center: f32,
    id: u32,
    gc: u32,
    input: InputRegion,
}

struct OverlayWindow {
    hits: Vec<(tiny_skia::Rect, f32)>,
    id: u32,
    gc: u32,
    shown: Vec<Rectangle>,
    input: InputRegion,
}

pub fn run(settings: Settings, startup: Startup, commands: Receiver<Command>) -> Result<(), Fault> {
    let (conn, screen_number) = x11rb::connect(None).map_err(|error| {
        Fault::new(
            "MAKO-X11-0004",
            format!("Could not connect to X11: {error}"),
        )
    })?;
    let screen = &conn.setup().roots[screen_number];
    let (visual, depth) = argb_visual(screen)
        .ok_or_else(|| Fault::new("MAKO-X11-0002", "The X11 screen has no 32-bit color visual"))?;
    let colormap = conn.generate_id().map_err(x11)?;
    conn.create_colormap(ColormapAlloc::NONE, colormap, screen.root, visual)
        .map_err(x11)?;
    let mut layout = Layout::query(&conn, screen)?;
    let mut game = Game::new(layout.room(), settings, startup, commands);
    game.set_sled_monitors(layout.spans());
    let mut check_layout = Instant::now() + Duration::from_secs(1);
    let mut fullscreen = Fullscreen::new(Atoms::new(&conn).map_err(x11)?.reply().map_err(x11)?);
    let mut windows: HashMap<u64, PetWindow> = HashMap::new();
    let mut snow: Option<OverlayWindow> = None;
    let mut last = Instant::now();
    let mut grab_offset = 0.0;
    while !game.exit {
        game.commands();
        if Instant::now() >= check_layout {
            check_layout = Instant::now() + Duration::from_secs(1);
            let next = Layout::query(&conn, screen)?;
            if next != layout {
                game.cancel_grab(|_, _| false);
                grab_offset = 0.0;
                game.set_room(next.room(), 0.0);
                game.set_sled_monitors(next.spans());
                if let Some(window) = snow.take() {
                    conn.free_gc(window.gc).map_err(x11)?;
                    conn.destroy_window(window.id).map_err(x11)?;
                }
                layout = next;
            }
        }
        let mode = game.input_mode();
        fullscreen.refresh(&conn, screen.root, mode);
        game.cancel_grab(|x, y| {
            fullscreen.accepts_at(
                mode,
                x + layout.left as f32,
                y + layout.origin_y(x + grab_offset) as f32,
            )
        });
        let removed: Vec<_> = windows
            .keys()
            .copied()
            .filter(|id| !game.pets.iter().any(|pet| pet.id == *id))
            .collect();
        for id in removed {
            let window = windows.remove(&id).unwrap();
            conn.free_gc(window.gc).map_err(x11)?;
            conn.destroy_window(window.id).map_err(x11)?;
        }
        while let Some(event) = conn.poll_for_event().map_err(x11)? {
            handle(
                &mut game,
                &fullscreen,
                &layout,
                &windows,
                snow.as_ref(),
                &mut grab_offset,
                event,
            );
        }
        let now = Instant::now();
        let dt = now.saturating_duration_since(last).as_secs_f32();
        game.tick_snow(dt, layout.width);
        game.tick(dt);
        last = now;
        if game.overlay_images().next().is_some() {
            if snow.is_none() {
                let window =
                    OverlayWindow::create(&conn, screen, &layout, visual, depth, colormap)?;
                if let Some(sibling) = game.pets.iter().find_map(|pet| windows.get(&pet.id)) {
                    conn.configure_window(
                        window.id,
                        &ConfigureWindowAux::new()
                            .sibling(sibling.id)
                            .stack_mode(StackMode::BELOW),
                    )
                    .map_err(x11)?;
                }
                snow = Some(window);
            }
            if let Some(window) = &mut snow {
                window.hits.clear();
                window
                    .hits
                    .extend(game.prop_input_bounds().filter_map(|(rect, center)| {
                        layout.translate(rect, center).map(|rect| (rect, center))
                    }));
                let input =
                    fullscreen.overlay_region(mode, window.hits.iter().map(|&(rect, _)| rect));
                if window.input != input {
                    input.apply(&conn, window.id).map_err(input_error)?;
                    window.input = input;
                }
                window.present(
                    &conn,
                    game.overlay_images().map(|(x, y, image)| {
                        (
                            x + layout.left,
                            y + layout.origin_y(x as f32 + image.width as f32 * 0.5),
                            image,
                        )
                    }),
                )?;
            }
        } else if let Some(window) = snow.take() {
            conn.free_gc(window.gc).map_err(x11)?;
            conn.destroy_window(window.id).map_err(x11)?;
        }
        for pet in &mut game.pets {
            match windows.entry(pet.id) {
                std::collections::hash_map::Entry::Occupied(mut entry) => {
                    present(
                        &conn,
                        entry.get_mut(),
                        &mut pet.app,
                        &fullscreen,
                        mode,
                        &layout,
                    )?;
                }
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let mut window =
                        create_window(&conn, screen, visual, depth, colormap, &pet.app)?;
                    present(&conn, &mut window, &mut pet.app, &fullscreen, mode, &layout)?;
                    conn.map_window(window.id).map_err(x11)?;
                    entry.insert(window);
                }
            }
        }
        conn.flush().map_err(x11)?;
        thread::sleep(Duration::from_millis(16));
    }
    Ok(())
}

fn create_window(
    conn: &impl Connection,
    screen: &Screen,
    visual: u32,
    depth: u8,
    colormap: u32,
    app: &App,
) -> Result<PetWindow, Fault> {
    let window = conn.generate_id().map_err(x11)?;
    let gc = conn.generate_id().map_err(x11)?;
    conn.create_window(
        depth,
        window,
        screen.root,
        app.origin_x as i16,
        app.origin_y as i16,
        app.logical_w as u16,
        app.logical_h as u16,
        0,
        WindowClass::INPUT_OUTPUT,
        visual,
        &CreateWindowAux::new()
            .colormap(colormap)
            .background_pixmap(x11rb::NONE)
            .border_pixel(0)
            .override_redirect(1)
            .event_mask(
                EventMask::EXPOSURE
                    | EventMask::BUTTON_PRESS
                    | EventMask::BUTTON_RELEASE
                    | EventMask::POINTER_MOTION
                    | EventMask::STRUCTURE_NOTIFY,
            ),
    )
    .map_err(x11)?;
    conn.create_gc(gc, window, &CreateGCAux::new().foreground(0))
        .map_err(x11)?;
    set_title(conn, window)?;
    Ok(PetWindow {
        center: app.pet.x,
        id: window,
        gc,
        input: InputRegion::Full,
    })
}

fn present(
    conn: &impl Connection,
    window: &mut PetWindow,
    app: &mut App,
    fullscreen: &Fullscreen,
    mode: crate::config::InputMode,
    layout: &Layout,
) -> Result<(), Fault> {
    app.prepare();
    let frame = app.render();
    let x = app.origin_x + layout.left;
    window.center = app.pet.x;
    let y = app.origin_y + layout.origin_y(window.center);
    conn.configure_window(
        window.id,
        &ConfigureWindowAux::new()
            .x(x)
            .y(y)
            .width(frame.width)
            .height(frame.height),
    )
    .map_err(x11)?;
    let input = fullscreen.chibi_region(mode, x, y, &frame);
    if window.input != input {
        input.apply(conn, window.id).map_err(input_error)?;
        window.input = input;
    }
    let rect = Rectangle {
        x: 0,
        y: 0,
        width: frame.width as u16,
        height: frame.height as u16,
    };
    put_bgra(conn, window.id, window.gc, rect, &frame.bgra)?;
    app.note_committed();
    Ok(())
}

fn put_bgra(
    conn: &impl Connection,
    id: Window,
    gc: Gcontext,
    rect: Rectangle,
    bgra: &[u8],
) -> Result<(), Fault> {
    let stride = usize::from(rect.width) * 4;
    let rows = (conn.maximum_request_bytes().saturating_sub(64) / stride).max(1);
    for (index, stripe) in bgra.chunks(rows * stride).enumerate() {
        conn.put_image(
            ImageFormat::Z_PIXMAP,
            id,
            gc,
            rect.width,
            (stripe.len() / stride) as u16,
            rect.x,
            rect.y + (index * rows) as i16,
            0,
            32,
            stripe,
        )
        .map_err(x11)?;
    }
    Ok(())
}

fn handle(
    game: &mut Game,
    fullscreen: &Fullscreen,
    layout: &Layout,
    windows: &HashMap<u64, PetWindow>,
    overlay: Option<&OverlayWindow>,
    grab_offset: &mut f32,
    event: Event,
) {
    let (window, x, y, kind) = match event {
        Event::ButtonPress(e)
            if e.detail == 1
                && fullscreen.accepts_at(
                    game.input_mode(),
                    f32::from(e.root_x),
                    f32::from(e.root_y),
                ) =>
        {
            (e.event, e.root_x, e.root_y, Pointer::LeftDown)
        }
        Event::ButtonRelease(e) if e.detail == 1 => (e.event, e.root_x, e.root_y, Pointer::LeftUp),
        Event::MotionNotify(e) => (e.event, e.root_x, e.root_y, Pointer::Motion),
        _ => return,
    };
    let (x, y) = (f32::from(x), f32::from(y));
    let local = x - layout.left as f32;
    let mut target = PointerTarget::Props;
    if matches!(kind, Pointer::LeftDown) {
        let center = if let Some((&id, pet)) = windows.iter().find(|(_, pet)| pet.id == window) {
            target = PointerTarget::Pet(id);
            pet.center
        } else if let Some(layer) = overlay.filter(|layer| layer.id == window) {
            let Some((_, center)) = layer.hits.iter().rev().find(|(rect, _)| {
                (rect.left().floor()..rect.right().ceil()).contains(&x)
                    && (rect.top().floor()..rect.bottom().ceil()).contains(&y)
            }) else {
                return;
            };
            *center
        } else {
            return;
        };
        *grab_offset = center - local;
    }
    let scene_y = layout.scene_y(local, y, *grab_offset);
    if matches!(kind, Pointer::LeftUp) {
        *grab_offset = 0.0;
    }
    game.pointer_on_window(local, scene_y, kind, target);
}

impl OverlayWindow {
    fn create(
        conn: &impl Connection,
        screen: &Screen,
        layout: &Layout,
        visual: u32,
        depth: u8,
        colormap: u32,
    ) -> Result<Self, Fault> {
        let id = conn.generate_id().map_err(x11)?;
        let gc = conn.generate_id().map_err(x11)?;
        conn.create_window(
            depth,
            id,
            screen.root,
            0,
            0,
            layout.root_width,
            layout.root_height,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &CreateWindowAux::new()
                .colormap(colormap)
                .background_pixel(0)
                .border_pixel(0)
                .override_redirect(1)
                .event_mask(
                    EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION,
                ),
        )
        .map_err(x11)?;
        InputRegion::Restricted(Vec::new())
            .apply(conn, id)
            .map_err(input_error)?;
        conn.shape_rectangles(SO::SET, SK::BOUNDING, ClipOrdering::UNSORTED, id, 0, 0, &[])
            .map_err(x11)?;
        conn.create_gc(gc, id, &CreateGCAux::new()).map_err(x11)?;
        conn.map_window(id).map_err(x11)?;
        Ok(Self {
            id,
            gc,
            shown: Vec::new(),
            hits: Vec::new(),
            input: InputRegion::Restricted(Vec::new()),
        })
    }

    fn present<'a>(
        &mut self,
        conn: &impl Connection,
        images: impl Iterator<Item = (i32, i32, &'a OverlayImage)> + Clone,
    ) -> Result<(), Fault> {
        for rect in self.shown.drain(..) {
            conn.clear_area(false, self.id, rect.x, rect.y, rect.width, rect.height)
                .map_err(x11)?;
        }
        let visible = images.filter(|(_, y, image)| *y > -(image.height as i32));
        // Shape visible ink on displays where X11 compositing is disabled.
        let ink: Vec<_> = visible
            .clone()
            .flat_map(|(x, y, image)| {
                image.ink.iter().map(move |&(left, top, width)| Rectangle {
                    x: x as i16 + left,
                    y: y as i16 + top,
                    width,
                    height: 1,
                })
            })
            .collect();
        conn.shape_rectangles(
            SO::SET,
            SK::BOUNDING,
            ClipOrdering::UNSORTED,
            self.id,
            0,
            0,
            &ink,
        )
        .map_err(x11)?;
        let layers: Vec<_> = visible.collect();
        let mut scratch = Vec::new();
        for (i, &(x, y, image)) in layers.iter().enumerate() {
            let rect = Rectangle {
                x: x as i16,
                y: y as i16,
                width: image.width as u16,
                height: image.height as u16,
            };
            let bytes = composite(&layers[..i], (x, y, image), &mut scratch);
            put_bgra(conn, self.id, self.gc, rect, bytes)?;
            self.shown.push(rect);
        }
        Ok(())
    }
}

// PutImage replaces a rectangle. Reconstruct the background where layers overlap.
fn composite<'a>(
    below: &[(i32, i32, &OverlayImage)],
    top: (i32, i32, &'a OverlayImage),
    scratch: &'a mut Vec<u8>,
) -> &'a [u8] {
    let (x, y, image) = top;
    let mut overlapping = false;
    for &(left, up, other) in below {
        if left >= x + image.width as i32
            || up >= y + image.height as i32
            || left + other.width as i32 <= x
            || up + other.height as i32 <= y
        {
            continue;
        }
        if !overlapping {
            scratch.clear();
            scratch.resize(image.bgra.len(), 0);
            overlapping = true;
        }
        crate::host_wayland::blit(
            scratch,
            image.width,
            image.height,
            &other.bgra,
            other.width,
            other.height,
            left - x,
            up - y,
        );
    }
    if !overlapping {
        return &image.bgra;
    }
    crate::host_wayland::blit(
        scratch,
        image.width,
        image.height,
        &image.bgra,
        image.width,
        image.height,
        0,
        0,
    );
    scratch
}

#[derive(PartialEq, Debug)]
struct Layout {
    root_width: u16,
    root_height: u16,
    left: i32,
    width: u32,
    height: u32,
    top: i32,
    // Horizontal spans in scene coordinates, with their floor in root coordinates.
    monitors: Vec<(i32, i32, i32)>,
}

impl Layout {
    fn query(conn: &impl Connection, screen: &Screen) -> Result<Self, Fault> {
        let root = conn
            .get_geometry(screen.root)
            .map_err(x11)?
            .reply()
            .map_err(x11)?;
        let property = |name: &[u8], offset: u32, len: u32| -> Option<Vec<u32>> {
            let atom = conn.intern_atom(true, name).ok()?.reply().ok()?.atom;
            if atom == 0 {
                return None;
            }
            let reply = conn
                .get_property(false, screen.root, atom, AtomEnum::CARDINAL, offset, len)
                .ok()?
                .reply()
                .ok()?;
            let values = reply.value32()?.collect();
            Some(values)
        };
        let desktop = property(b"_NET_CURRENT_DESKTOP", 0, 1)
            .and_then(|v| v.first().copied())
            .unwrap_or_default();
        let area = property(b"_NET_WORKAREA", desktop.saturating_mul(4), 4)
            .and_then(|v| v.try_into().ok());
        let outputs = conn
            .randr_get_monitors(screen.root, true)
            .ok()
            .and_then(|q| q.reply().ok())
            .map(|r| {
                r.monitors
                    .into_iter()
                    .map(|m| {
                        (
                            i32::from(m.x),
                            i32::from(m.x) + i32::from(m.width),
                            i32::from(m.y) + i32::from(m.height),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(Self::new(root.width, root.height, area, outputs))
    }

    fn new(
        root_width: u16,
        root_height: u16,
        area: Option<[u32; 4]>,
        outputs: Vec<(i32, i32, i32)>,
    ) -> Self {
        let w = u32::from(root_width);
        let h = u32::from(root_height);
        let [x, y, width, height] = area
            .filter(|&[x, y, a, b]| x < w && y < h && a > 0 && b > 0)
            .unwrap_or([0, 0, w, h]);
        let width = width.min(w - x);
        let height = height.min(h - y);
        let left = x as i32;
        let top = y as i32;
        let mut monitors: Vec<_> = outputs
            .into_iter()
            .filter_map(|(a, b, floor)| {
                let a = (a - left).max(0);
                let b = (b - left).min(width as i32);
                (a < b && floor > top).then_some((a, b, floor.min(top + height as i32)))
            })
            .collect();
        monitors.sort_unstable();
        Self {
            root_width,
            root_height,
            left,
            width,
            height,
            top,
            monitors,
        }
    }

    fn room(&self) -> crate::sim::Room {
        startup_room(self.width as f32, self.height as f32)
    }

    fn spans(&self) -> Vec<(f32, f32)> {
        self.monitors
            .iter()
            .map(|&(a, b, _)| (a as f32, b as f32))
            .collect()
    }

    fn origin_y(&self, x: f32) -> i32 {
        self.monitors
            .iter()
            .filter(|&&(a, b, _)| x >= a as f32 && x < b as f32)
            .map(|&(_, _, bottom)| bottom - self.height as i32)
            .max()
            .unwrap_or(self.top)
    }

    fn scene_y(&self, local: f32, root_y: f32, offset: f32) -> f32 {
        root_y - self.origin_y(local + offset) as f32
    }

    fn translate(&self, rect: tiny_skia::Rect, center: f32) -> Option<tiny_skia::Rect> {
        tiny_skia::Rect::from_xywh(
            rect.left() + self.left as f32,
            rect.top() + self.origin_y(center) as f32,
            rect.width(),
            rect.height(),
        )
    }
}

fn set_title(conn: &impl Connection, window: u32) -> Result<(), Fault> {
    let utf8 = conn
        .intern_atom(false, b"UTF8_STRING")
        .map_err(x11)?
        .reply()
        .map_err(x11)?
        .atom;
    let name = conn
        .intern_atom(false, b"_NET_WM_NAME")
        .map_err(x11)?
        .reply()
        .map_err(x11)?
        .atom;
    let class = conn
        .intern_atom(false, b"WM_CLASS")
        .map_err(x11)?
        .reply()
        .map_err(x11)?
        .atom;
    conn.change_property8(
        PropMode::REPLACE,
        window,
        name,
        utf8,
        crate::channel::NAME.as_bytes(),
    )
    .map_err(x11)?;
    conn.change_property8(
        PropMode::REPLACE,
        window,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        crate::channel::NAME.as_bytes(),
    )
    .map_err(x11)?;
    let mut class_bytes = crate::channel::SLUG.as_bytes().to_vec();
    class_bytes.push(0);
    class_bytes.extend_from_slice(crate::channel::SLUG.as_bytes());
    class_bytes.push(0);
    conn.change_property8(
        PropMode::REPLACE,
        window,
        class,
        AtomEnum::STRING,
        &class_bytes,
    )
    .map_err(x11)?;
    conn.change_window_attributes(window, &ChangeWindowAttributesAux::new())
        .map_err(x11)?;
    Ok(())
}

fn argb_visual(screen: &Screen) -> Option<(u32, u8)> {
    for depth in &screen.allowed_depths {
        if depth.depth != 32 {
            continue;
        }
        for visual in &depth.visuals {
            if visual.class == VisualClass::TRUE_COLOR {
                return Some((visual.visual_id, depth.depth));
            }
        }
    }
    None
}

fn x11(error: impl std::fmt::Display) -> Fault {
    Fault::new("MAKO-X11-0001", format!("The X11 request failed: {error}"))
}

fn input_error(error: impl std::fmt::Display) -> Fault {
    Fault::new(
        "MAKO-X11-0003",
        format!("Could not update the X11 input region: {error}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn side_panel_and_shorter_output() {
        let l = Layout::new(
            3200,
            1080,
            Some([40, 20, 3160, 1020]),
            vec![(0, 1920, 1080), (1920, 3200, 900)],
        );
        assert_eq!(l.spans(), [(0., 1880.), (1880., 3160.)]);
        assert_eq!(l.origin_y(1400.) + 1020, 1040);
        assert_eq!(l.origin_y(2000.) + 1020, 900);
        assert_eq!(l.left, 40);
    }

    #[test]
    fn grab_and_overlay_rows_follow_the_rendered_center_across_the_seam() {
        let layout = Layout::new(3840, 1440, None, vec![(0, 1920, 1080), (1920, 3840, 1440)]);
        let offset = 1910.0 - 1925.0;
        assert_eq!(layout.scene_y(1925.0, 990.0, offset), 1350.0);
        assert_eq!(layout.scene_y(1930.0, 990.0, offset), 1350.0);
        assert_eq!(layout.scene_y(1940.0, 990.0, offset), 990.0);
        let row = tiny_skia::Rect::from_xywh(1923., 1350., 5., 1.).unwrap();
        assert_eq!(layout.translate(row, 1910.).unwrap().top(), 990.);
    }

    #[test]
    fn transparent_pixels_preserve_underlying_art() {
        let image = |bgra| OverlayImage {
            width: 2,
            height: 1,
            bgra,
            ink: vec![],
        };
        let lower = image(vec![255, 0, 0, 255, 255, 0, 0, 255]);
        let top = image(vec![0, 0, 0, 0, 0, 0, 128, 128]);
        assert_eq!(
            composite(&[(0, 0, &lower)], (0, 0, &top), &mut vec![]),
            [255, 0, 0, 255, 127, 0, 128, 255]
        );
    }
}
