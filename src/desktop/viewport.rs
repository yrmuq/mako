// Lay out the panel at full size and reveal only the area configured by the compositor.
use super::{Backend, Layout as PanelLayout, Message, Panel, Transition};
use iced::{
    advanced::{
        layout, mouse, overlay, renderer,
        widget::{tree, Tree},
        Clipboard, Layout, Renderer as _, Shell, Widget,
    },
    window, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
};

pub struct Viewport<'a> {
    children: [Element<'a, Message>; 1],
    geometry: PanelLayout,
    backend: Backend,
    requested: f32,
    transition: Option<Transition>,
    animate: Option<window::Id>,
}

#[derive(Default)]
struct Pointer {
    sample: Option<(Point, f32)>,
    sizes: Vec<f32>,
}

impl Pointer {
    // Wayland may deliver motion from an intermediate resize with the next button press.
    fn resized(&mut self, height: f32) {
        if !self.sizes.contains(&height) {
            self.sizes.push(height);
        }
    }

    fn observe(&mut self, cursor: mouse::Cursor, height: f32) {
        if let mouse::Cursor::Available(p) = cursor {
            self.resized(height);
            if self.sample.is_none_or(|(last, h)| {
                let at = h + (p.y - last.y);
                let matches = |size: &f32| (at - size).abs() < 0.01;
                last.x != p.x
                    || !self.sizes.iter().any(matches)
                    || (matches(&height) && h != height)
            }) {
                self.sizes.clear();
                self.sizes.push(height);
                self.sample = Some((p, height));
            }
        }
    }

    fn local(&self, cursor: mouse::Cursor, height: f32, top: bool) -> mouse::Cursor {
        match (cursor, self.sample) {
            (mouse::Cursor::Available(_), Some((last, h))) if !top => {
                mouse::Cursor::Available(Point::new(last.x, last.y + height - h))
            }
            _ => cursor,
        }
    }
}

impl<'a> Viewport<'a> {
    pub fn view(
        panel: &Panel,
        surface: PanelLayout,
        backend: Backend,
        devices: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let geometry = panel.layout.unwrap_or(surface);
        let visible = if backend == Backend::Layer {
            surface.height()
        } else {
            panel.motion.map_or(geometry.height(), |m| m.height.max(1))
        };
        Element::new(Self {
            children: [devices],
            geometry,
            backend,
            requested: geometry.logical(visible),
            transition: panel.motion.map(|m| m.kind),
            animate: panel
                .panel
                .filter(|_| panel.motion.is_some_and(|m| m.height > 0)),
        })
    }

    fn visible(&self, mut bounds: Rectangle) -> Rectangle {
        if self.backend == Backend::Layer {
            let height = self.requested.min(bounds.height);
            if !self.geometry.top() {
                bounds.y += bounds.height - height;
            }
            bounds.height = height;
        }
        bounds
    }

    fn offsets(&self, h: f32) -> [f32; 1] {
        let d = self.geometry.logical(self.geometry.devices);
        if self.transition.is_some() && self.geometry.top() {
            [h - d]
        } else {
            [0.]
        }
    }
    fn clips(&self, layout: Layout<'_>) -> [Rectangle; 1] {
        [self.visible(layout.bounds())]
    }
    fn cursor(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor) -> mouse::Cursor {
        tree.state.downcast_ref::<Pointer>().local(
            cursor,
            layout.bounds().height,
            self.backend != Backend::X11 || self.geometry.top(),
        )
    }
}

impl Widget<Message, Theme, Renderer> for Viewport<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Pointer>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Pointer::default())
    }
    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children)
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.max();
        tree.state.downcast_mut::<Pointer>().resized(self.requested);
        let visible = self.visible(Rectangle::with_size(size));
        let offsets = self.offsets(visible.height);
        let heights = [if self.backend == Backend::Wayland {
            size.height
        } else {
            self.geometry.logical(self.geometry.devices)
        }];
        let nodes = self
            .children
            .iter_mut()
            .enumerate()
            .map(|(i, child)| {
                let dims = Size::new(size.width, heights[i]);
                child
                    .as_widget_mut()
                    .layout(
                        &mut tree.children[i],
                        renderer,
                        &layout::Limits::new(dims, dims),
                    )
                    .move_to(Point::new(0., visible.y + offsets[i]))
            })
            .collect();
        layout::Node::with_children(size, nodes)
    }
    fn operate(
        &mut self,
        _: &mut Tree,
        layout: Layout<'_>,
        _: &Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        use iced_exwlshell::{InputRegionActions, IntoRegionAction};
        if self.backend == Backend::Layer {
            let visible = self.visible(layout.bounds());
            let mut input = visible * self.geometry.scale;
            input.y = input.y.round();
            input.width = input.width.round();
            input.height = input.height.round();
            if let Ok(region) = input.to_add() {
                operation.custom(None, visible, &mut InputRegionActions(vec![region]));
            }
        }
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let pointer = tree.state.downcast_mut::<Pointer>();
        if matches!(
            event,
            Event::Mouse(mouse::Event::CursorLeft | mouse::Event::CursorEntered)
        ) {
            *pointer = Pointer::default();
        }
        pointer.observe(cursor, layout.bounds().height);
        if self.backend != Backend::X11
            && matches!(event, Event::Window(window::Event::RedrawRequested(_)))
        {
            if let Some(id) = self.animate {
                shell.publish(Message::Frame(id));
            }
        }
        let cursor = self.cursor(tree, layout, cursor);
        let clips = self.clips(layout);
        for (i, node) in layout.children().enumerate() {
            if let Some(clip) = clips[i].intersection(viewport) {
                let pointer = if cursor.is_over(clip) {
                    cursor
                } else {
                    mouse::Cursor::Unavailable
                };
                self.children[i].as_widget_mut().update(
                    &mut tree.children[i],
                    event,
                    node,
                    pointer,
                    renderer,
                    clipboard,
                    shell,
                    &clip,
                );
            }
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let cursor = self.cursor(tree, layout, cursor);
        let clips = self.clips(layout);
        for (i, node) in layout.children().enumerate() {
            if let Some(clip) = clips[i].intersection(viewport) {
                renderer.with_layer(clip, |renderer| {
                    self.children[i].as_widget().draw(
                        &tree.children[i],
                        renderer,
                        theme,
                        style,
                        node,
                        cursor,
                        &clip,
                    )
                });
            }
        }
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let cursor = self.cursor(tree, layout, cursor);
        let clips = self.clips(layout);
        for (i, node) in layout.children().enumerate() {
            if cursor.is_over(clips[i]) {
                return self.children[i].as_widget().mouse_interaction(
                    &tree.children[i],
                    node,
                    cursor,
                    viewport,
                    renderer,
                );
            }
        }
        mouse::Interaction::None
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        if self.animate.is_some() {
            return None;
        }
        overlay::from_children(
            &mut self.children,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
