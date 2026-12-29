use super::*;
use iced::{
    widget::{
        button, checkbox, column, container, image, mouse_area, opaque, pick_list, row, scrollable,
        slider, space, stack, svg, text, text_input,
    },
    Alignment::Center,
    Border, Color, Element, Fill, Font, Length, Theme,
};
use theme::Rgb;
use Message as M;
type El<'a> = Element<'a, Message>;

#[derive(Clone, Copy)]
enum ButtonKind {
    Control,
    Tool,
    Tab,
}

fn surface(theme: &Theme, amount: f32) -> Color {
    let palette = theme.palette();
    let mix = |a: f32, b: f32| (a + (b - a) * amount).clamp(0., 1.);
    let (a, b) = (palette.background, palette.text);
    Color::from_rgb(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b))
}

fn input_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let mut style = text_input::default(theme, status);
    let focused = matches!(status, text_input::Status::Focused { .. });
    style.background = if matches!(status, text_input::Status::Disabled) {
        surface(theme, 0.08)
    } else if theme.extended_palette().is_dark {
        surface(theme, -0.035)
    } else {
        Color::WHITE
    }
    .into();
    style.border.color = surface(theme, if focused { 0.8 } else { 0.23 });
    style.border.width = if focused { 2. } else { 1. };
    style
}

fn menu_style(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let mut style = pick_list::default(theme, status);
    style.background = surface(theme, 0.065).into();
    style.border.color = surface(
        theme,
        if matches!(status, pick_list::Status::Active) {
            0.22
        } else {
            0.5
        },
    );
    style
}

fn dropdown_style(theme: &Theme) -> iced::widget::overlay::menu::Style {
    let mut style = iced::widget::overlay::menu::default(theme);
    style.background = if theme.extended_palette().is_dark {
        surface(theme, 0.13)
    } else {
        Color::WHITE
    }
    .into();
    style.border.color = surface(theme, 0.45);
    style.selected_background = surface(theme, 0.24).into();
    style.selected_text_color = theme.palette().text;
    style
}

fn check_style(theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    let mut style = checkbox::primary(theme, status);
    style.border.color = theme.extended_palette().background.strong.color;
    style
}

fn button_style(
    p: &theme::UiPalette,
    status: button::Status,
    selected: bool,
    kind: ButtonKind,
) -> button::Style {
    let flat = matches!(kind, ButtonKind::Tool);
    let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let active = selected || matches!(status, button::Status::Pressed);
    let visible = hover || selected || !flat;
    button::Style {
        text_color: color(if active {
            p.accent_text
        } else if status == button::Status::Disabled {
            p.inactive
        } else {
            p.text
        }),
        background: visible.then(|| {
            color(if active {
                p.accent
            } else if hover {
                p.button_hover
            } else {
                p.button
            })
            .into()
        }),
        border: Border {
            color: if visible {
                color(match kind {
                    ButtonKind::Tab if selected => p.outline,
                    _ if hover => p.inactive,
                    _ => p.frame,
                })
            } else {
                Color::TRANSPARENT
            },
            width: 1.,
            radius: 4.into(),
        },
        ..Default::default()
    }
}
fn scroll<'a>(content: impl Into<El<'a>>) -> scrollable::Scrollable<'a, Message> {
    // The invisible margins preserve the original ten-pixel grab area.
    let width = 10. / 3.;
    let rail = scrollable::Scrollbar::new()
        .width(width)
        .scroller_width(width)
        .margin(width);
    scrollable(content).direction(scrollable::Direction::Vertical(rail))
}

fn color(c: Rgb) -> Color {
    Color::from_rgb8(c.r, c.g, c.b)
}
fn frame(bg: Rgb, line: Rgb) -> container::Style {
    container::Style {
        background: Some(color(bg).into()),
        border: Border {
            color: color(line),
            width: 1.,
            radius: 5.into(),
        },
        ..Default::default()
    }
}

impl Panel {
    fn bold(&self) -> Font {
        Font {
            weight: iced::font::Weight::Bold,
            ..self.font
        }
    }

    fn label(&self, name: &str, font: Font) -> impl iced::advanced::text::Paragraph {
        use iced::advanced::text::{self, Paragraph};
        type Label = <iced::Renderer as text::Renderer>::Paragraph;
        Label::with_text(text::Text {
            content: name,
            bounds: Size::new(f32::INFINITY, f32::INFINITY),
            size: self.font_size,
            font,
            align_x: Default::default(),
            align_y: iced::alignment::Vertical::Top,
            line_height: Default::default(),
            shaping: Default::default(),
            wrapping: text::Wrapping::None,
        })
    }

    fn fit_name(&self, name: &str, width: f32) -> String {
        use iced::advanced::text::Paragraph;
        let paragraph = self.label(name, self.font);
        if paragraph.min_width() <= width {
            return name.to_owned();
        }
        let end = paragraph
            .hit_test(iced::Point::new(
                (width - self.font_size.0 * 1.35).max(0.),
                1.,
            ))
            .map_or(0, |hit| hit.cursor());
        format!("{}…", name.get(..end).unwrap_or_default().trim_end())
    }

    pub fn scale_factor(&self, id: Id) -> f32 {
        self.layout
            .filter(|_| self.panel == Some(id))
            .map_or(1., |l| l.scale)
    }

    pub fn theme(&self, id: Id) -> Theme {
        let p = &self.palette;
        Theme::custom_with_fn(
            if self.panel == Some(id) {
                "Breeze tray"
            } else {
                "Breeze"
            },
            iced::theme::Palette {
                background: color(p.window),
                text: color(p.text),
                primary: color(p.accent),
                ..Theme::Light.palette()
            },
            |palette| {
                let mut colors = iced::theme::palette::Extended::generate(palette);
                colors.background.weak.color = color(p.button);
                colors.background.strong.color = color(p.frame);
                colors.background.strongest.color = color(p.inactive);
                colors
            },
        )
    }
    pub fn style(&self, theme: &Theme) -> iced::theme::Style {
        use iced::theme::Base;
        iced::theme::Style {
            background_color: if theme.name() == "Breeze tray" {
                Color::TRANSPARENT
            } else {
                color(self.palette.window)
            },
            text_color: color(self.palette.text),
        }
    }

    pub fn reload_graphics(&mut self) {
        let theme = icons::Theme::load();
        for (name, data) in [
            (
                "edit-delete",
                include_bytes!("../../ui/icons/edit-delete.svg").as_slice(),
            ),
            (
                "configure",
                include_bytes!("../../ui/icons/configure.svg").as_slice(),
            ),
            (
                "window-pin",
                include_bytes!("../../ui/icons/window-pin.svg").as_slice(),
            ),
        ] {
            self.graphics.insert(
                name,
                theme.icon(name).unwrap_or_else(|| icons::Icon {
                    image: icons::Graphic::Svg(svg::Handle::from_memory(data)),
                    tint: true,
                    source: None,
                }),
            );
        }
    }
    fn icon(&self, name: &str, size: u32, ink: Rgb) -> El<'static> {
        let Some(icon) = self.graphics.get(name) else {
            return space().width(size).into();
        };
        match &icon.image {
            icons::Graphic::Svg(h) => {
                let color = icon.tint.then(|| color(ink));
                svg(h.clone())
                    .width(size)
                    .height(size)
                    .style(move |_, _| svg::Style { color })
                    .into()
            }
            icons::Graphic::Bitmap(h) => image(h.clone()).width(size).height(size).into(),
        }
    }

    pub(super) fn tr(&self, id: u32) -> String {
        self.catalog.text(id).to_owned()
    }
    fn heading(&self, id: u32) -> El<'static> {
        text(self.tr(id)).font(self.bold()).into()
    }
    fn action(&self, id: u32, msg: Option<Message>) -> El<'_> {
        button(text(self.tr(id)).center().width(Fill))
            .width(Fill)
            .padding(6)
            .on_press_maybe(msg)
            .style(|_, s| button_style(&self.palette, s, false, ButtonKind::Control))
            .into()
    }
    fn tool(&self, id: &str, on: bool, msg: Action) -> El<'_> {
        button(self.icon(
            id,
            20,
            if on {
                self.palette.accent_text
            } else {
                self.palette.text
            },
        ))
        .padding(6)
        .on_press(M::Act(msg))
        .style(move |_, s| button_style(&self.palette, s, on, ButtonKind::Tool))
        .into()
    }
    fn copies(&self, r: &ChibiRow) -> El<'_> {
        let control = |label: &'static str, action, enabled: bool| {
            button(text(label).center().width(18))
                .padding(3)
                .on_press_maybe(enabled.then_some(M::Act(action)))
                .style(|_, s| button_style(&self.palette, s, false, ButtonKind::Tool))
        };
        row![
            control("−", Action::Remove(r.id.clone()), r.count > 0),
            text(r.count.to_string()).center().width(30),
            control("+", Action::Add(r.id.clone()), true)
        ]
        .align_y(Center)
        .into()
    }
    fn card(&self, r: &ChibiRow) -> El<'_> {
        let face = image(r.face.clone());
        let p = &self.palette;
        let content: El = if self.config.tiles {
            container(
                column![face.width(54).height(54), self.copies(r)]
                    .spacing(2)
                    .align_x(Center),
            )
            .center(shell::TILE)
            .into()
        } else {
            container(
                row![
                    face.height(36).width(36),
                    text(self.fit_name(&r.name, 142.)).width(Fill),
                    self.copies(r)
                ]
                .align_y(Center)
                .spacing(6),
            )
            .padding([0, 6])
            .center_y(44)
            .width(Fill)
            .into()
        };
        container(content)
            .style(|_| frame(p.button, p.frame))
            .into()
    }
    pub fn panel_view(&self, layout: Layout, backend: Backend) -> El<'_> {
        let header = row![
            container(self.heading(13)).padding([0, 8]).width(Fill),
            self.tool("configure", false, Action::Configure(false)),
            self.tool("window-pin", self.pinned, Action::Pin)
        ]
        .spacing(4)
        .align_y(Center)
        .height(32);
        let mut cards = column![].spacing(shell::GAP);
        if self.scene_unavailable {
            cards = cards.push(text(self.tr(148)));
        } else if self.rows.is_empty() {
            cards = cards.push(
                container(self.action(18, Some(M::Act(Action::Configure(true))))).center_y(80),
            );
        } else if self.config.tiles {
            for chunk in self.rows.chunks(self.config.tile_columns as usize) {
                let mut items = row![].spacing(shell::GAP);
                for r in chunk {
                    items = items.push(self.card(r));
                }
                cards = cards.push(items);
            }
        } else {
            for r in &self.rows {
                cards = cards.push(self.card(r));
            }
        }
        let panel = container(column![header, scroll(cards.width(Fill)).height(Fill)].spacing(4))
            .padding(shell::PADDING as f32)
            .width(Fill)
            .height(Fill)
            .style(|_| frame(self.palette.window, self.palette.frame));
        viewport::Viewport::view(self, layout, backend, panel.into())
    }
}
fn resize_edges(content: El<'_>, locked: bool) -> El<'_> {
    if locked {
        return content;
    }
    use iced::mouse::Interaction::*;
    use window::Direction::*;
    let grip = |direction, width: Length, height: Length| {
        let cursor = match direction {
            North | South => ResizingVertically,
            West | East => ResizingHorizontally,
            NorthWest | SouthEast => ResizingDiagonallyDown,
            NorthEast | SouthWest => ResizingDiagonallyUp,
        };
        mouse_area(space().width(width).height(height))
            .interaction(cursor)
            .on_press(M::Resize(direction))
    };
    let edge = Length::Fixed(6.0);
    stack![
        content,
        column![
            row![
                grip(NorthWest, edge, edge),
                grip(North, Fill, edge),
                grip(NorthEast, edge, edge)
            ],
            row![
                grip(West, edge, Fill),
                space().width(Fill).height(Fill),
                grip(East, edge, Fill)
            ]
            .height(Fill),
            row![
                grip(SouthWest, edge, edge),
                grip(South, Fill, edge),
                grip(SouthEast, edge, edge)
            ],
        ]
        .width(Fill)
        .height(Fill)
    ]
    .into()
}

impl Desktop {
    pub fn view(&self, id: Id) -> El<'_> {
        if self.ui.panel == Some(id) {
            if let Some(layout) = self.ui.surface() {
                return self.ui.panel_view(layout, self.backend);
            }
        }
        if self.settings != Some(id) {
            return space().into();
        }
        let mut tabs = row![].spacing(3);
        for i in 0..if self.ui.config.dev_tab { 4 } else { 3 } {
            tabs = tabs.push(
                button(text(self.ui.tr(12 + i as u32)).center().width(Fill))
                    .width(Fill)
                    .padding([7, 3])
                    .on_press(M::Tab(i))
                    .style(move |_, s| {
                        button_style(&self.ui.palette, s, self.tab == i, ButtonKind::Tab)
                    }),
            );
        }
        let content = match self.tab {
            1 => self.chibis(),
            2 => self.about(),
            3 if self.ui.config.dev_tab => self.development(),
            _ => self.general(),
        };
        let content: El = if self.tab != 0 {
            content
        } else {
            scroll(container(content).padding([0, 10]).width(Fill))
                .height(Fill)
                .into()
        };
        let mut base = column![tabs, content].spacing(12).padding(12).height(Fill);
        for error in [&self.save_error, &self.link_error, &self.layer_error]
            .into_iter()
            .flatten()
        {
            base =
                base.push(text(self.ui.catalog.fault(error)).wrapping(text::Wrapping::WordOrGlyph));
        }
        if self.tab == 0 {
            base = base.push(self.ui.action(130, Some(M::Reset)));
        }
        let Some(dialog) = &self.dialog else {
            return resize_edges(base.into(), self.ui.config.lock_window_size);
        };
        let (body, width): (El, u32) = match dialog {
            ChibiDialog::Add => (self.add_chibi(), 548),
            ChibiDialog::Uninstall(id) => {
                let name = self
                    .entries
                    .iter()
                    .find(|e| e.pack.id == *id)
                    .map_or("", |e| &e.pack.name);
                (
                    column![
                        text(name)
                            .font(self.ui.bold())
                            .wrapping(text::Wrapping::WordOrGlyph),
                        text(self.ui.tr(59)),
                        row![
                            self.ui.action(60, Some(M::CloseDialog)),
                            self.ui
                                .action(61, Some(M::Act(Action::Uninstall(id.clone()))))
                        ]
                        .spacing(8)
                    ]
                    .spacing(16)
                    .into(),
                    420,
                )
            }
        };
        let overlay = container(body)
            .padding(16)
            .max_width(width)
            .max_height(456)
            .width(Fill)
            .style(|_| frame(self.ui.palette.window, self.ui.palette.frame));
        let backdrop = mouse_area(
            container(opaque(overlay))
                .padding(12)
                .center(Fill)
                .style(|_| container::background(Color::BLACK.scale_alpha(0.35))),
        )
        .on_press(M::CloseDialog);
        resize_edges(
            stack![base, opaque(backdrop)].into(),
            self.ui.config.lock_window_size,
        )
    }
    fn field<'a>(&self, label: u32, control: impl Into<El<'a>>) -> El<'a> {
        row![
            text(self.ui.tr(label)).width(Length::FillPortion(4)),
            container(control).width(Length::FillPortion(5))
        ]
        .spacing(8)
        .align_y(Center)
        .into()
    }
    fn choices(
        &self,
        items: &[u32],
        index: usize,
        message: impl Fn(usize) -> Message + 'static,
    ) -> El<'static> {
        Self::menu(
            items.iter().map(|s| self.ui.tr(*s)).collect(),
            index,
            message,
        )
    }
    fn menu(
        items: Vec<String>,
        index: usize,
        message: impl Fn(usize) -> Message + 'static,
    ) -> El<'static> {
        let selected = items.get(index).cloned();
        pick_list(items.clone(), selected, move |s| {
            message(items.iter().position(|v| *v == s).unwrap_or(0))
        })
        .style(menu_style)
        .menu_style(dropdown_style)
        .width(Fill)
        .padding(6)
        .into()
    }
    fn number(&self, label: u32, n: u32, value: impl Into<i64>) -> El<'_> {
        let value = value.into() as i32;
        let enabled = (n != 127 || self.ui.config.tiles)
            && (!matches!(n, 54..=56) || self.ui.config.preview_date.is_some());
        let step = if n == 126 { 5 } else { 1 };
        let current = self
            .input
            .as_ref()
            .filter(|(k, _)| *k == n)
            .map(|(_, s)| s.clone())
            .unwrap_or_else(|| value.to_string());
        let value = current.parse::<i32>().unwrap_or(value);
        let delta = |caption: &'static str, v| {
            button(text(caption).center().width(22))
                .padding(6)
                .style(|_, s| button_style(&self.ui.palette, s, false, ButtonKind::Control))
                .on_press_maybe(enabled.then_some(M::Change(n, v)))
        };
        let input = text_input("", &current)
            .style(input_style)
            .id(format!("{n:?}"))
            .on_input_maybe(enabled.then_some(move |s| M::Input(n, s)))
            .on_submit(M::CommitInput)
            .padding(6);
        self.field(
            label,
            row![
                input,
                delta("−", value.saturating_sub(step)),
                delta("+", value.saturating_add(step))
            ]
            .spacing(3),
        )
    }

    fn num(&self, id: u32, v: impl Into<i64>) -> El<'_> {
        self.number(id, id, v)
    }
    fn toggle(&self, id: u32, value: bool, msg: impl Fn(bool) -> Message + 'static) -> El<'static> {
        self.field(id, checkbox(value).on_toggle(msg).style(check_style))
    }
    fn general(&self) -> El<'_> {
        let c = &self.ui.config;
        let languages = i18n::choices(&self.languages, self.ui.tr(144));
        let selected = languages
            .iter()
            .find(|l| l.code == c.language)
            .or_else(|| languages.first())
            .cloned();
        let mut form = column![
            self.ui.heading(112),
            self.field(
                2,
                pick_list(languages, selected, |choice| M::Act(Action::Language(
                    choice.code
                )))
                .style(menu_style)
                .menu_style(dropdown_style)
                .width(Fill)
                .padding(6)
            ),
            self.field(
                3,
                self.choices(&[4, 7, 8], c.theme as usize, |i| M::Act(Action::Theme(
                    i as i32
                )))
            ),
            self.field(
                132,
                self.choices(&[133, 134], usize::from(c.tiles), |i| M::Tiles(i == 1))
            ),
            self.field(
                113,
                self.choices(
                    &[114, 115, 116, 117, 118, 119, 120, 121, 122],
                    c.panel_position as usize,
                    M::Position
                )
            ),
            self.field(
                123,
                self.choices(&[124, 125], usize::from(c.tray_animations), |i| M::Animate(
                    i == 1
                ))
            ),
            self.num(126, c.panel_scale),
            self.num(127, c.tile_columns),
            self.toggle(128, c.autostart, M::Autostart)
        ]
        .spacing(9)
        .width(Fill);
        if let Some(error) = &self.autostart_error {
            form =
                form.push(text(self.ui.catalog.fault(error)).wrapping(text::Wrapping::WordOrGlyph));
        }
        let (min, max) = c.size_range_px();
        form = form
            .push(iced::widget::rule::horizontal(1))
            .push(self.ui.heading(131))
            .push(self.field(
                46,
                self.choices(&[47, 48, 49], c.input_mode as usize, |i| {
                    M::Act(Action::InputMode(i as i32))
                }),
            ));
        if c.input_mode == InputMode::Auto && !self.tracking && !self.ui.scene_unavailable {
            form = form.push(
                text(format!("MAKO-UI-0003 · {}", self.ui.tr(169)))
                    .wrapping(text::Wrapping::WordOrGlyph),
            );
        }
        form = form
            .push(
                self.field(
                    145,
                    row![
                        slider(min..=max, c.size_px(), |v| M::Act(Action::Scale(v))).step(1.0_f32),
                        text(format!("{:.0}", c.size_px())).width(38)
                    ]
                    .spacing(10)
                    .align_y(Center),
                ),
            )
            .push(iced::widget::rule::horizontal(1))
            .push(self.ui.heading(141))
            .push(self.field(
                52,
                self.choices(&[69, 70, 71], c.precipitation.index() as usize, |i| {
                    M::Act(Action::Precipitation(i as i32))
                }),
            ));
        if c.precipitation == PrecipitationMode::Auto {
            form = form.push(
                self.field(
                    72,
                    text_input(&self.ui.tr(73), self.weather.query())
                        .padding(6)
                        .style(input_style)
                        .on_input(|s| M::Act(Action::SearchCity(s))),
                ),
            );
            for (i, place) in self.weather.matches().iter().enumerate() {
                form = form.push(
                    button(text(place.label()).width(Fill))
                        .on_press(M::Act(Action::ChooseCity(i as i32)))
                        .style(|_, s| {
                            button_style(&self.ui.palette, s, false, ButtonKind::Control)
                        }),
                );
            }
            let status = match self.weather.status() {
                weather::Status::Idle => String::new(),
                weather::Status::Searching => self.ui.tr(74),
                weather::Status::NoMatches => self.ui.tr(75),
                weather::Status::Loading => self.ui.tr(77),
                weather::Status::Ready => self.ui.tr(78),
                weather::Status::Failed(e) => self.ui.catalog.fault(e),
            };
            form = form.push(text(status));
        }
        form.into()
    }
    fn chibi_status(&self) -> Option<String> {
        self.import_result.as_ref().map(|result| match result {
            Ok(id) => self.ui.tr(*id),
            Err(e) => self.ui.catalog.fault(e),
        })
    }

    fn chibis(&self) -> El<'_> {
        let p = &self.ui.palette;
        let mut rows = column![].spacing(6).padding([0, 8]);
        if self.ui.scene_unavailable {
            rows = rows.push(text(self.ui.tr(148)));
        }
        if self.dialog.is_none() {
            if let Some(status) = self.chibi_status() {
                rows = rows.push(text(status));
            }
        }
        if self.ui.rows.is_empty() {
            rows = rows.push(text(self.ui.tr(24)));
        }
        for (index, r) in self.ui.rows.iter().enumerate() {
            let body = row![
                image(r.face.clone()).width(46).height(46),
                text(&r.name)
                    .width(Fill)
                    .wrapping(text::Wrapping::WordOrGlyph),
            ]
            .spacing(14)
            .align_y(Center);
            let area = mouse_area(container(body).width(Fill).center_y(56))
                .interaction(iced::mouse::Interaction::Grab)
                .on_press(M::Drag(index));
            let remove = button(
                container(text("×").size(21).color(Color::from_rgb8(218, 68, 83))).center(32),
            )
            .padding(0)
            .on_press(M::Act(Action::Favorite(r.id.clone(), false)))
            .style(move |_, s| button_style(p, s, false, ButtonKind::Tool));
            let target = self.drag.is_some_and(|(_, to)| to == index);
            let card = container(row![area, remove].spacing(10).align_y(Center))
                .padding(iced::Padding {
                    left: 16.,
                    right: 8.,
                    top: 1.,
                    bottom: 1.,
                })
                .style(move |_| {
                    if target {
                        frame(p.button_hover, p.inactive)
                    } else {
                        frame(p.button, p.frame)
                    }
                });
            rows = rows.push(mouse_area(card).on_enter(M::Hover(index)));
        }
        let idle = !self.importing && self.removing.is_none();
        column![
            scroll(rows).height(Fill),
            row![
                self.ui.action(22, idle.then_some(M::Act(Action::Import))),
                self.ui
                    .action(18, idle.then_some(M::ShowDialog(ChibiDialog::Add)))
            ]
            .spacing(8)
        ]
        .spacing(8)
        .into()
    }

    fn add_chibi(&self) -> El<'_> {
        let p = &self.ui.palette;
        let mut rows = column![].spacing(6).padding([0, 8]);
        let mut empty = true;
        for r in self
            .entries
            .iter()
            .map(|e| self.row(e))
            .filter(|r| !r.added)
        {
            empty = false;
            let body = row![
                image(r.face).width(38).height(38),
                text(r.name)
                    .width(Fill)
                    .wrapping(text::Wrapping::WordOrGlyph),
                text(self.ui.tr(18))
            ]
            .align_y(Center)
            .spacing(10);
            let select = button(body)
                .width(Fill)
                .padding(9)
                .on_press_maybe(
                    self.removing
                        .is_none()
                        .then(|| M::Act(Action::Favorite(r.id.clone(), true))),
                )
                .style(move |_, s| button_style(p, s, false, ButtonKind::Control));
            let mut item = row![select].align_y(Center).spacing(6);
            if !r.builtin && !self.ui.scene_unavailable {
                item = item.push(
                    button(container(self.ui.icon("edit-delete", 20, p.text)).center(32))
                        .padding(0)
                        .on_press_maybe(
                            self.removing
                                .is_none()
                                .then_some(M::ShowDialog(ChibiDialog::Uninstall(r.id))),
                        )
                        .style(move |_, s| button_style(p, s, false, ButtonKind::Tool)),
                );
            }
            rows = rows.push(item);
        }
        if empty {
            rows = rows.push(text(self.ui.tr(149)));
        }
        let mut body = column![self.ui.heading(23), scroll(rows).height(Fill)].spacing(10);
        if let Some(status) = self.chibi_status() {
            body = body.push(text(status));
        }
        body.push(self.ui.action(33, Some(M::CloseDialog))).into()
    }

    fn link(label: String, url: String) -> El<'static> {
        button(text(label).wrapping(text::Wrapping::WordOrGlyph))
            .style(|theme: &Theme, s| button::Style {
                text_color: theme.extended_palette().primary.strong.color,
                ..button::text(theme, s)
            })
            .padding(0)
            .on_press(M::Act(Action::Link(url)))
            .into()
    }
    fn about(&self) -> El<'_> {
        use updates::Status::*;
        let repo = "https://github.com/yrmuq/mako";
        let cfg = &self.ui.config;
        let padding = if cfg.settings_width < 540 { 12. } else { 23. };
        let width = cfg.settings_width as f32 - 24. - 2. * padding;
        let narrow = width < 470.;
        let logo = svg(svg::Handle::from_memory(
            include_bytes!("../../resources/icon.svg").as_slice(),
        ))
        .width(cfg.logo_size as f32)
        .height(cfg.logo_size as f32);
        let branding = column![
            mouse_area(logo).on_press(M::Act(Action::Logo)),
            text(crate::channel::NAME).font(self.ui.bold()).size(16)
        ]
        .align_x(Center)
        .spacing(8)
        .width(Fill);
        let mut info = column![
            row![
                text(format!("{}:", self.ui.tr(27))),
                Self::link("github".into(), repo.into())
            ]
            .spacing(6)
            .align_y(Center),
            row![
                text(format!("{}:", self.ui.tr(28))),
                Self::link("GPL-3.0-only".into(), format!("{repo}/blob/main/LICENSE"))
            ]
            .spacing(6)
            .align_y(Center)
        ]
        .spacing(8)
        .width(Fill);
        let version = text(format!("{}: {}", self.ui.tr(29), env!("CARGO_PKG_VERSION")));
        if !cfg.auto_updates || matches!(self.updating, Failed(_)) {
            let check = button(text(self.ui.tr(35)).center())
                .padding([5, 8])
                .style(|_, s| button_style(&self.ui.palette, s, false, ButtonKind::Control))
                .on_press_maybe(
                    (!matches!(self.updating, Checking)).then_some(M::Act(Action::Check)),
                );
            if width >= 680. || narrow && width >= 340. {
                info = info.push(row![version, check].spacing(6).align_y(Center));
            } else {
                info = info.push(version).push(check);
            }
        } else {
            info = info.push(version);
        }
        let status = match &self.updating {
            Idle => None,
            Checking => Some(text(self.ui.tr(36))),
            Current => Some(text(self.ui.tr(37)).color(Color::from_rgb8(39, 174, 96))),
            Available(v) => Some(text(format!("{}: {v}", self.ui.tr(39)))),
            Failed(e) => Some(text(self.ui.catalog.fault(e))),
        };
        if let Some(status) = status {
            info = info.push(status);
        }
        if matches!(self.updating, Available(_)) {
            info = info.push(self.ui.action(
                34,
                Some(M::Act(Action::Link(format!("{repo}/releases/latest")))),
            ));
        }
        let header: El = if narrow {
            column![branding, info].spacing(16).into()
        } else {
            row![branding, info].spacing(20).align_y(Center).into()
        };
        let line = |a: El<'static>, b: El<'static>, c: El<'static>| {
            row![
                container(a).width((width * 0.30).min(106.)),
                container(b).width((width * 0.30).min(154.)),
                container(c).width(Fill)
            ]
            .spacing(8)
            .align_y(Center)
        };
        let label = |s: String| text(s).wrapping(text::Wrapping::WordOrGlyph);
        let heading = |id| label(self.ui.tr(id)).font(self.ui.bold()).into();
        let mut table = column![
            line(heading(30), heading(31), heading(32)),
            iced::widget::rule::horizontal(1)
        ]
        .spacing(5)
        .width(Fill);
        for part in &self.parts {
            table = table
                .push(line(
                    text(if part.name == "Weather data" {
                        self.ui.tr(171)
                    } else {
                        part.name.clone()
                    })
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .into(),
                    Self::link(part.upstream.clone(), part.url.clone()),
                    label(self.ui.catalog.by_original(&part.detail).to_owned()).into(),
                ))
                .push(iced::widget::rule::horizontal(1));
        }
        scroll(
            column![header, table]
                .spacing(self.ui.font_size.0 * 2. + 16.)
                .padding([23., padding])
                .width(Fill),
        )
        .height(Fill)
        .into()
    }
    fn development(&self) -> El<'_> {
        let c = &self.ui.config;
        let d = c.preview_date.unwrap_or_else(Date::today);
        let mut body = column![
            self.num(135, c.settings_width),
            self.num(136, c.settings_height),
            self.num(138, c.logo_size),
            self.toggle(137, c.lock_window_size, M::LockSize),
            self.toggle(129, c.auto_updates, M::Automatic),
            iced::widget::rule::horizontal(1),
            self.ui.heading(131),
            self.num(25, c.width),
            self.num(26, c.height),
            self.num(50, c.snow_size),
            self.num(51, c.snow_speed),
            self.toggle(53, c.preview_date.is_some(), |b| M::Act(Action::Preview(b))),
            self.num(54, d.day),
            self.num(55, d.month),
            self.num(56, d.year),
            self.ui.heading(140),
            self.ui
                .action(66, Some(M::Act(Action::CallVisitor(VisitorKind::Santa)))),
            self.ui
                .action(67, Some(M::Act(Action::CallVisitor(VisitorKind::Ufo)))),
            self.ui.action(80, Some(M::Act(Action::TestEvent(0)))),
            self.ui.action(81, Some(M::Act(Action::TestEvent(1)))),
            self.ui.action(82, Some(M::Act(Action::TestEvent(2))))
        ]
        .spacing(10)
        .padding([2, 8])
        .push(self.ui.action(166, Some(M::Icons)));
        if self.icons_expanded {
            let mut names: Vec<_> = self.ui.graphics.keys().copied().collect();
            names.sort_unstable();
            for name in names {
                let icon = &self.ui.graphics[name];
                let source = icon
                    .source
                    .as_deref()
                    .unwrap_or_else(|| self.ui.catalog.text(167));
                body = body.push(
                    row![
                        self.ui.icon(name, 20, self.ui.palette.text),
                        text(format!("{name}: {source}")).wrapping(text::Wrapping::WordOrGlyph)
                    ]
                    .align_y(Center)
                    .spacing(8),
                );
            }
        }
        scroll(body.push(self.ui.action(130, Some(M::ResetDev))))
            .height(Fill)
            .into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menus_and_inputs_use_distinct_opaque_surfaces() {
        for theme in [Theme::Light, Theme::Dark] {
            let menu = dropdown_style(&theme);
            assert_eq!(menu.shadow.color.a, 0.);
            let button = menu_style(&theme, pick_list::Status::Active);
            assert_ne!(menu.background, button.background);
            for background in [
                button.background,
                menu.background,
                menu.selected_background,
                input_style(&theme, text_input::Status::Active).background,
                input_style(&theme, text_input::Status::Disabled).background,
            ] {
                assert!(matches!(background, iced::Background::Color(c) if c.a == 1.));
            }
        }
    }

    #[test]
    fn only_selected_settings_tabs_get_accent_borders() {
        for theme in ["light", "dark"] {
            let p = theme::system_palette(theme, None);
            for status in [
                button::Status::Active,
                button::Status::Hovered,
                button::Status::Pressed,
                button::Status::Disabled,
            ] {
                for selected in [true, false] {
                    let tab = button_style(&p, status, selected, ButtonKind::Tab);
                    assert_eq!(tab.border.color == color(p.outline), selected);
                    for kind in [ButtonKind::Control, ButtonKind::Tool] {
                        let style = button_style(&p, status, selected, kind);
                        assert_ne!(style.border.color, color(p.accent));
                        assert_ne!(style.border.color, color(p.outline));
                        if selected {
                            assert_eq!(style.background, Some(color(p.accent).into()));
                        }
                    }
                }
            }
        }
    }
}
