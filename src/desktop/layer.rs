use super::*;
use iced::{widget::space, Element, Theme};
use iced_exwlshell::{redraw::Scope, shell::ShellReceiver};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::watch;

type Snapshot = Option<Arc<Panel>>;

// Only the layer renderer owns Wayland surfaces. The main daemon owns all mutable application state.
struct Renderer {
    current: Snapshot,
    sender: UnboundedSender<Message>,
    events: ShellReceiver,
    activation: Option<shell::Activation>,
    fade: Option<shell::Fade>,
    requested: Option<Layout>,
    pending: Arc<AtomicBool>,
}
impl Renderer {
    fn update(&mut self, msg: Message) -> Task<Message> {
        if let Message::Shell(ShellEvent::NewShell(info)) = &msg {
            if let Some(panel) = self
                .current
                .as_ref()
                .filter(|p| p.panel == Some(info.window))
            {
                if let (Some(protocol), Some(token)) = (&self.activation, &panel.activation) {
                    return shell::activate(info.window, protocol.clone(), token.clone());
                }
            }
        }
        if let Message::Frame(id) = msg {
            let Some(p) = self.current.as_ref().filter(|p| p.panel == Some(id)) else {
                return Task::none();
            };
            if p.motion.is_none() || self.pending.swap(true, Ordering::Relaxed) {
                return Task::none();
            }
            let fade = self.fade.clone();
            return shell::next_frame(id, self.sender.clone(), fade, self.pending.clone());
        }
        let Message::Render(next) = msg else {
            let _ = self.sender.send(msg);
            return Task::none();
        };
        let old = self.current.take();
        self.current = next;
        let old_id = old.as_ref().and_then(|p| p.panel);
        let id = self.current.as_ref().and_then(|p| p.panel);
        let done = |p: &Arc<Panel>| {
            p.motion
                .is_some_and(|m| m.kind == Transition::Close && m.height == 0)
        };
        let close = self.current.as_ref().is_some_and(done);
        if old_id != id || close {
            self.pending = Default::default();
            self.requested = None;
            if let Some(fade) = &mut self.fade {
                fade.detach();
            }
        }
        if close {
            return match id {
                Some(id) if !old.as_ref().is_some_and(done) => window::close(id),
                _ => Task::none(),
            };
        }
        let layout = self.current.as_ref().and_then(|p| {
            self.fade
                .as_ref()
                .and_then(|f| f.apply(p))
                .or_else(|| p.surface())
        });
        let previous = std::mem::replace(&mut self.requested, layout);
        if old_id != id {
            return id
                .zip(layout)
                .map_or_else(Task::none, |(id, layout)| layout.open_layer(id));
        }
        if let (Some(id), Some(layout)) = (id, layout) {
            if let Some(p) = previous.filter(|p| {
                p.layer_size() != layout.layer_size()
                    || p.anchor != layout.anchor
                    || p.margin != layout.margin
            }) {
                if p.margin == layout.margin {
                    return Task::done(Message::LayoutChange {
                        id,
                        anchor: layout.anchor,
                        size: layout.layer_size(),
                    });
                }
                return layout.resize(Backend::Layer, id);
            }
            if !self.pending.load(Ordering::Relaxed) {
                return Task::done(Message::RedrawWindow(id));
            }
        }
        Task::none()
    }
    fn view(&self, id: Id) -> Element<'_, Message> {
        if let Some(p) = self.current.as_ref().filter(|p| p.panel == Some(id)) {
            if let Some(layout) = self.requested {
                return p.panel_view(layout, Backend::Layer);
            }
        }
        space().into()
    }
    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            self.events.listen().map(Message::Shell),
            iced::event::listen_with(|event, _, id| match event {
                iced::Event::Window(
                    window::Event::Resized(_) | window::Event::RedrawRequested(_),
                ) => None,
                iced::Event::Window(e) => Some(Message::Window(id, e)),
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key, modifiers, ..
                }) => Some(Message::Key(id, key, modifiers.shift())),
                _ => None,
            }),
        ])
    }
    fn theme(&self, id: Id) -> Theme {
        self.current.as_ref().map_or(Theme::Light, |p| p.theme(id))
    }
    fn style(&self, theme: &Theme) -> iced::theme::Style {
        self.current
            .as_ref()
            .map_or_else(|| iced::theme::default(theme), |p| p.style(theme))
    }
}
pub fn start(
    settings: iced::Settings,
    sender: UnboundedSender<Message>,
) -> watch::Sender<Snapshot> {
    let (tx, rx) = watch::channel(None);
    std::thread::spawn(move || {
        let (shell_broadcast, events) = iced_exwlshell::shell::channel();
        let errors = sender.clone();
        let init = move || {
            let changes = iced::futures::stream::unfold(rx.clone(), |mut rx| async move {
                rx.changed().await.ok()?;
                let panel = rx.borrow_and_update().clone();
                Some((panel, rx))
            });
            let (activation, fade) = shell::protocols();
            (
                Renderer {
                    current: None,
                    sender: sender.clone(),
                    events: events.clone(),
                    activation,
                    fade,
                    requested: None,
                    pending: Default::default(),
                },
                Task::run(changes, Message::Render),
            )
        };
        if let Err(e) =
            iced_exwlshell::daemon(init, || "mako".into(), Renderer::update, Renderer::view)
                .settings(settings)
                // Let configure trigger the redraw so we never paint the previous size ahead of it.
                .redraw_scope(|msg| match msg {
                    Message::Frame(_) | Message::Window(_, _) | Message::Render(_) => Scope::None,
                    _ => Scope::All,
                })
                .subscription(Renderer::subscription)
                .scale_factor(|r: &Renderer, id| {
                    r.current.as_ref().map_or(1., |p| p.scale_factor(id))
                })
                .theme(Renderer::theme)
                .style(Renderer::style)
                .wl_settings(ExWlSettings {
                    shell_broadcast,
                    keep_compositor_alive: true,
                    layer_settings: LayerShellSettings {
                        start_mode: StartMode::Background,
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .run()
        {
            let _ = errors.send(Message::LayerStopped(e.to_string()));
        }
    });
    tx
}
