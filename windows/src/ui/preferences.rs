use super::*;
use crate::{
    settings::{
        Change, Color, DEFAULT_SHORTCUT, DateFormat, FontSize, Settings, Theme, TimeFormat,
    },
    shortcut,
};
use std::{cell::Cell, rc::Rc};

const SECTIONS: [(&str, &str); 4] = [
    ("Clock", "clock-3"),
    ("Appearance", "palette"),
    ("Behavior", "zap"),
    ("About", "info"),
];

pub struct Preferences {
    pub settings: Settings,
    pub error: Option<String>,
    pub saving: bool,
    events: Events,
    readout: Entity<Readout>,
    focus: FocusHandle,
    nav: [FocusHandle; 4],
    section: usize,
    recording: bool,
    key_error: Option<String>,
    confirming: bool,
    drag: Option<Drag>,
}

#[derive(Clone, Copy)]
struct Drag {
    text: bool,
    bounds: Bounds<Pixels>,
}

impl Preferences {
    pub fn new(
        settings: Settings,
        events: Events,
        readout: Entity<Readout>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.drag = None;
                this.recording = false;
                cx.notify();
            }
        })
        .detach();
        Self {
            settings,
            events,
            readout,
            focus,
            nav: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            section: 0,
            recording: false,
            key_error: None,
            confirming: false,
            drag: None,
            error: None,
            saving: false,
        }
    }

    fn select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.section = index;
        self.confirming = false;
        self.recording = false;
        self.drag = None;
        window.focus(&self.nav[index], cx);
        cx.notify();
    }

    // Windows consumes the registered combination before GPUI receives it.
    pub fn finish_recording(&mut self, cx: &mut Context<Self>) -> bool {
        if self.recording {
            self.recording = false;
            self.key_error = None;
            cx.notify();
            true
        } else {
            false
        }
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &e.keystroke.key;
        if key == "escape" {
            if self.recording || self.confirming {
                self.recording = false;
                self.confirming = false;
                cx.notify();
            } else {
                window.remove_window();
            }
            cx.stop_propagation();
        } else if self.recording {
            cx.stop_propagation();
            if e.is_held {
                return;
            }
            let m = e.keystroke.modifiers;
            let mut parts = Vec::new();
            if m.control {
                parts.push("CommandOrControl");
            }
            if m.alt {
                parts.push("Alt");
            }
            if m.shift {
                parts.push("Shift");
            }
            let primary = key.to_ascii_uppercase();
            parts.push(&primary);
            let value = parts.join("+");
            match shortcut::Shortcut::parse(&value) {
                Ok(_) => {
                    self.recording = false;
                    self.events.send(Event::Edit(Change::Shortcut(value)));
                }
                Err(err) => self.key_error = Some(err.to_string()),
            }
            cx.notify();
        } else if self.nav[self.section].is_focused(window) && matches!(key.as_str(), "up" | "down")
        {
            let delta = if key == "down" { 1 } else { SECTIONS.len() - 1 };
            self.select((self.section + delta) % SECTIONS.len(), window, cx);
            cx.stop_propagation();
        } else {
            keyboard(e, window, cx);
        }
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        div()
            .w(px(164.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(10.))
            .py(px(16.))
            .border_r_1()
            .border_color(rgb(LINE))
            .bg(rgb(CHROME))
            .children(SECTIONS.iter().enumerate().map(|(index, &(name, symbol))| {
                let selected = self.section == index;
                button(name, name)
                    .track_focus(&self.nav[index])
                    .role(Role::Tab)
                    .aria_selected(selected)
                    .justify_start()
                    .h(px(36.))
                    .pl(px(11.))
                    .gap(px(10.))
                    .text_color(rgb(MUTED))
                    .when(selected, |b| b.bg(rgb(SELECTED)).text_color(rgb(ACCENT)))
                    .child(icon(symbol, 16.).when(selected, |i| i.text_color(rgb(ACCENT))))
                    .child(name)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.select(index, window, cx)),
                    )
            }))
            .child(div().flex_1())
            .child(
                row()
                    .gap(px(6.))
                    .pl(px(7.))
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .when(self.error.is_some(), |v| v.text_color(rgb(DANGER)))
                    .child(icon(
                        if self.error.is_some() {
                            "circle-alert"
                        } else {
                            "check"
                        },
                        14.,
                    ))
                    .child(if self.error.is_some() {
                        "Needs attention"
                    } else if self.saving {
                        "Saving…"
                    } else {
                        "Auto-save on"
                    }),
            )
    }

    fn preview(&self) -> Div {
        let s = &self.settings;
        let format = if s.time_format == TimeFormat::Twelve {
            "12-hour"
        } else {
            "24-hour"
        };
        let size = match s.font_size {
            FontSize::Small => "Small",
            FontSize::Medium => "Medium",
            FontSize::Large => "Large",
            FontSize::XLarge => "Huge",
        };
        let seconds = if s.show_seconds { " · Seconds" } else { "" };
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(9.))
            .pb(px(13.))
            .child(
                row()
                    .justify_between()
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .child("Live preview")
                    .child(format!("{format} · {size}{seconds}")),
            )
            .child(
                row()
                    .h(px(122.))
                    .rounded(px(12.))
                    .overflow_hidden()
                    .justify_center()
                    .relative()
                    .bg(linear_gradient(
                        104.,
                        linear_color_stop(rgb(0xe7ecf4), 0.),
                        linear_color_stop(rgb(0x10151d), 1.),
                    ))
                    .child(
                        div()
                            .absolute()
                            .left(px(12.))
                            .bottom(px(10.))
                            .child(icon("sun", 16.).text_color(rgb(0x3b4452))),
                    )
                    .child(
                        div()
                            .absolute()
                            .right(px(12.))
                            .bottom(px(10.))
                            .child(icon("moon", 15.).text_color(rgb(0xbac7da))),
                    )
                    .child(self.readout.clone()),
            )
    }

    fn choices<const N: usize>(
        &self,
        label: &'static str,
        values: [(&'static str, bool, Change); N],
    ) -> Stateful<Div> {
        let current = values
            .iter()
            .position(|(_, selected, _)| *selected)
            .unwrap_or(0);
        let actions = values.each_ref().map(|(_, _, action)| action.clone());
        let events = self.events.clone();
        row()
            .id(label)
            .focusable()
            .tab_stop(true)
            .role(Role::RadioGroup)
            .aria_label(label)
            .border_1()
            .border_color(transparent_black())
            .focus_visible(|v| v.border_color(rgb(ACCENT)))
            .on_key_down(move |e, _, cx| {
                let index = match e.keystroke.key.as_str() {
                    "left" | "up" => (current + N - 1) % N,
                    "right" | "down" => (current + 1) % N,
                    "home" => 0,
                    "end" => N - 1,
                    _ => return,
                };
                cx.stop_propagation();
                events.send(Event::Edit(actions[index].clone()));
            })
            .bg(rgb(0x0b0d10))
            .rounded(px(9.))
            .p(px(2.))
            .gap(px(2.))
            .children(values.into_iter().map(|(label, selected, value)| {
                let events = self.events.clone();
                let swatch = match value {
                    Change::Theme(Theme::Dark) => Some(0x101217),
                    Change::Theme(Theme::Light) => Some(0xfefefe),
                    Change::Theme(Theme::Neon) => Some(0x00ff88),
                    Change::Theme(Theme::Minimal) => Some(0x717987),
                    Change::Theme(Theme::Custom) => Some(self.settings.text_color.0),
                    _ => None,
                };
                button(label, label)
                    .tab_stop(false)
                    .role(Role::RadioButton)
                    .aria_toggled(if selected {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .h(px(30.))
                    .px(px(if swatch.is_some() { 7. } else { 11. }))
                    .gap(px(5.))
                    .when_some(swatch, |b, c| {
                        b.child(
                            div()
                                .size(px(10.))
                                .rounded_full()
                                .bg(rgb(c))
                                .border_1()
                                .border_color(rgba(0xffffff55)),
                        )
                    })
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .when(selected, |v| v.bg(rgb(SELECTED)).text_color(rgb(ACCENT)))
                    .child(label)
                    .on_click(move |_, _, _| events.send(Event::Edit(value.clone())))
            }))
    }

    fn switch(&self, label: &'static str, checked: bool, edit: Change) -> Stateful<Div> {
        let events = self.events.clone();
        control(label, label)
            .role(Role::Switch)
            .hover(move |s| s.bg(rgb(if checked { 0x5a88fa } else { 0x535b69 })))
            .active(|s| s.border_color(rgb(FG)))
            .aria_toggled(if checked {
                Toggled::True
            } else {
                Toggled::False
            })
            .w(px(40.))
            .h(px(24.))
            .p(px(3.))
            .rounded_full()
            .map(|v| {
                if checked {
                    v.bg(rgb(0x4978ed)).justify_end()
                } else {
                    v.bg(rgb(0x414854)).justify_start()
                }
            })
            .child(div().size(px(16.)).bg(rgb(0xffffff)).rounded_full())
            .on_click(move |_, _, _| events.send(Event::Edit(edit.clone())))
    }

    fn clock(&self) -> Div {
        let s = &self.settings;
        let twelve = s.time_format == TimeFormat::Twelve;
        div()
            .child(field(
                "Time format",
                "",
                self.choices(
                    "Time format",
                    [
                        ("12-hour", twelve, Change::Format(TimeFormat::Twelve)),
                        ("24-hour", !twelve, Change::Format(TimeFormat::TwentyFour)),
                    ],
                ),
            ))
            .child(field(
                "Show seconds",
                "",
                self.switch(
                    "Show seconds",
                    s.show_seconds,
                    Change::Seconds(!s.show_seconds),
                ),
            ))
            .child(field(
                "Date",
                "Below the time",
                self.choices(
                    "Date",
                    [
                        ("Off", DateFormat::None),
                        ("Short", DateFormat::Short),
                        ("Long", DateFormat::Long),
                        ("Full", DateFormat::Full),
                    ]
                    .map(|(name, f)| (name, s.date_format == f, Change::Date(f))),
                ),
            ))
    }

    fn color(&self, text: bool, color: Color) -> Stateful<Div> {
        let label = if text {
            "Text color"
        } else {
            "Background color"
        };
        let events = self.events.clone();
        button(label, format!("{label} {}", String::from(color)))
            .px(px(9.))
            .bg(rgb(RAISED))
            .border_color(rgb(LINE))
            .child(
                div()
                    .size(px(16.))
                    .rounded(px(4.))
                    .bg(rgb(color.0))
                    .border_1()
                    .border_color(rgba(0xffffff44)),
            )
            .child(String::from(color))
            .on_click(move |_, _, _| events.send(Event::PickColor(text)))
    }

    fn drag_to(&self, x: Pixels) {
        if let Some(Drag { text, bounds }) = self.drag {
            let value = (x - bounds.left()) / bounds.size.width;
            let value = if text { 0.1 + value * 0.9 } else { value };
            let value = ((value * 20.).round() / 20.).clamp(if text { 0.1 } else { 0. }, 1.);
            let current = if text {
                self.settings.text_opacity
            } else {
                self.settings.background_opacity
            };
            if value != current {
                self.events.send(Event::Edit(opacity(text, value)));
            }
        }
    }

    fn slider(&self, text: bool, cx: &mut Context<Self>) -> Div {
        let s = &self.settings;
        let (name, value, min) = if text {
            ("Text opacity", s.text_opacity, 0.1)
        } else {
            ("Background opacity", s.background_opacity, 0.)
        };
        let progress = (value - min) / (1. - min);
        let rect = Rc::new(Cell::new(Bounds::default()));
        let hitbox = rect.clone();
        let step = |delta: f32| (((value + delta) * 20.).round() / 20.).clamp(min, 1.);
        let up = self.events.clone();
        let down = self.events.clone();
        let inc = step(0.05);
        let dec = step(-0.05);
        let slider = row()
            .on_children_prepainted(move |children, _, _| {
                if let Some(&track) = children.first() {
                    rect.set(track);
                }
            })
            .id(name)
            .flex_1()
            .h(px(32.))
            .px(px(8.))
            .cursor_pointer()
            .focusable()
            .tab_stop(true)
            .role(Role::Slider)
            .aria_label(name)
            .aria_numeric_value((value * 100.).round() as f64)
            .aria_min_numeric_value((min * 100.) as f64)
            .aria_max_numeric_value(100.)
            .aria_numeric_value_step(5.)
            .on_a11y_action(AccessibleAction::Increment, move |_, _, _| {
                up.send(Event::Edit(opacity(text, inc)))
            })
            .on_a11y_action(AccessibleAction::Decrement, move |_, _, _| {
                down.send(Event::Edit(opacity(text, dec)))
            })
            .border_1()
            .border_color(transparent_black())
            .rounded(px(6.))
            .focus_visible(|v| v.border_color(rgb(ACCENT)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, _| {
                    this.drag = Some(Drag {
                        text,
                        bounds: hitbox.get(),
                    });
                    this.drag_to(e.position.x);
                }),
            )
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                let new_value = match e.keystroke.key.as_str() {
                    "left" | "down" => dec,
                    "right" | "up" => inc,
                    "home" => min,
                    "end" => 1.,
                    _ => return,
                };
                cx.stop_propagation();
                this.events.send(Event::Edit(opacity(text, new_value)));
            }))
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(4.))
                    .rounded_full()
                    .bg(rgb(0x3a414e))
                    .child(
                        div()
                            .w(relative(progress))
                            .h_full()
                            .rounded_full()
                            .bg(rgb(0x739afb)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(relative(progress))
                            .ml(px(-7.))
                            .top(px(-5.))
                            .size(px(14.))
                            .rounded_full()
                            .bg(rgb(FG)),
                    ),
            );
        row().gap(px(6.)).w(px(170.)).child(slider).child(
            div()
                .w(px(38.))
                .text_right()
                .text_color(rgb(MUTED))
                .text_size(px(12.))
                .child(format!("{:.0}%", value * 100.)),
        )
    }

    fn appearance(&self, cx: &mut Context<Self>) -> Div {
        let s = &self.settings;
        let themes = [
            ("Dark", Theme::Dark),
            ("Light", Theme::Light),
            ("Neon", Theme::Neon),
            ("Minimal", Theme::Minimal),
            ("Custom", Theme::Custom),
        ];
        let sizes = [
            ("Small", FontSize::Small),
            ("Medium", FontSize::Medium),
            ("Large", FontSize::Large),
            ("Huge", FontSize::XLarge),
        ];
        div()
            .child(field(
                "Size",
                "",
                self.choices(
                    "Font size",
                    sizes.map(|(name, f)| (name, s.font_size == f, Change::Size(f))),
                ),
            ))
            .child(field(
                "Theme",
                "",
                self.choices(
                    "Theme",
                    themes.map(|(name, t)| (name, s.active_theme == t, Change::Theme(t))),
                ),
            ))
            .children(
                [
                    (true, "Text", s.text_color),
                    (false, "Background", s.background_color),
                ]
                .map(|(text, label, color)| {
                    field(
                        label,
                        "Color and opacity",
                        row()
                            .gap(px(14.))
                            .child(self.color(text, color))
                            .child(self.slider(text, cx)),
                    )
                }),
            )
    }

    fn behavior(&self, cx: &mut Context<Self>) -> Div {
        let s = &self.settings;
        let shortcut = if self.recording {
            "Press a shortcut…".to_owned()
        } else {
            shortcut::display(&s.global_shortcut)
        };
        let recorder = row()
            .gap(px(6.))
            .child(
                button("change", "Change visibility shortcut")
                    .px(px(12.))
                    .bg(rgb(RAISED))
                    .when(self.recording, |b| {
                        b.bg(rgb(SELECTED)).border_color(rgb(ACCENT))
                    })
                    .child(icon("keyboard", 16.))
                    .child(shortcut)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.recording = !this.recording;
                        this.key_error = None;
                        cx.notify();
                    })),
            )
            .when(
                !self.recording && s.global_shortcut != DEFAULT_SHORTCUT,
                |v| {
                    v.child(
                        button("reset-shortcut", "Reset shortcut")
                            .size(px(30.))
                            .tooltip(hint("Restore Ctrl + Shift + C"))
                            .child(icon("rotate-ccw", 14.))
                            .on_click(cx.listener(|this, _, _, _| {
                                this.events
                                    .send(Event::Edit(Change::Shortcut(DEFAULT_SHORTCUT.into())))
                            })),
                    )
                },
            );
        let hint = "Pin the clock to keep it on top and let clicks pass through. Use the tray icon to open settings, unpin or quit.";
        div()
            .child(field("Show or hide clock", "Global shortcut", recorder))
            .when(self.recording, |v| {
                v.child(note(self.key_error.clone().unwrap_or_else(|| {
                    "Hold Ctrl, Alt or Shift and press a key. Escape cancels.".into()
                })))
            })
            .child(field(
                "Launch on startup",
                "Open the clock when you sign in.",
                self.switch(
                    "Launch on startup",
                    s.launch_on_startup,
                    Change::Startup(!s.launch_on_startup),
                ),
            ))
            .child(
                row()
                    .items_start()
                    .pt(px(18.))
                    .gap(px(10.))
                    .text_color(rgb(MUTED))
                    .child(icon("pin", 16.).text_color(rgb(ACCENT)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .whitespace_normal()
                            .line_height(px(20.))
                            .child(hint),
                    ),
            )
    }

    fn about(&self, cx: &mut Context<Self>) -> Div {
        let reset = if self.confirming {
            row()
                .gap(px(6.))
                .child(
                    button("cancel", "Cancel")
                        .px(px(10.))
                        .child("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.confirming = false;
                            cx.notify();
                        })),
                )
                .child(
                    button("reset", "Reset settings")
                        .px(px(12.))
                        .bg(rgb(0x422227))
                        .text_color(rgb(DANGER))
                        .child("Reset settings")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.confirming = false;
                            this.events.send(Event::Edit(Change::Reset));
                            cx.notify();
                        })),
                )
        } else {
            row().child(
                button("restore", "Restore defaults")
                    .bg(rgb(RAISED))
                    .px(px(12.))
                    .child(icon("rotate-ccw", 14.))
                    .child("Restore")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirming = true;
                        cx.notify();
                    })),
            )
        };
        let link = |label: &'static str, url: &'static str| {
            let events = self.events.clone();
            button(label, label)
                .px(px(10.))
                .text_color(rgb(ACCENT))
                .child(label)
                .child(icon("arrow-up-right", 14.))
                .on_click(move |_, _, _| events.send(Event::Link(url)))
        };
        div()
            .child(field(
                "Always On Clock",
                concat!("Version ", env!("CARGO_PKG_VERSION"), " for Windows"),
                link("Repository", "https://github.com/emmsixx/always-on-clock"),
            ))
            .child(field(
                "License",
                "",
                link(
                    "GPL-3.0",
                    "https://github.com/emmsixx/always-on-clock/blob/main/LICENSE",
                ),
            ))
            .child(field(
                "Restore defaults",
                "Keeps clock position and size.",
                reset,
            ))
    }
}

fn field(label: &'static str, detail: &'static str, control: impl IntoElement) -> Div {
    row()
        .justify_between()
        .min_h(px(53.))
        .py(px(6.))
        .gap(px(8.))
        .border_b_1()
        .border_color(rgb(LINE))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .child(div().font_weight(FontWeight::MEDIUM).child(label))
                .when(!detail.is_empty(), |v| {
                    v.child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED))
                            .child(detail),
                    )
                }),
        )
        .child(control)
}

fn note(text: String) -> Div {
    div().py(px(8.)).text_color(rgb(MUTED)).child(text)
}

fn opacity(text: bool, value: f32) -> Change {
    if text {
        Change::TextOpacity(value)
    } else {
        Change::BackgroundOpacity(value)
    }
}

impl Render for Preferences {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = match self.section {
            0 => self.clock(),
            1 => self.appearance(cx),
            2 => self.behavior(cx),
            _ => self.about(cx),
        };
        div()
            .size_full()
            .id("settings")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, _| {
                if e.pressed_button == Some(MouseButton::Left) {
                    this.drag_to(e.position.x);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.drag = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.drag = None),
            )
            .font_family(".SystemUIFont")
            .text_size(px(13.))
            .text_color(rgb(FG))
            .bg(rgb(CHROME))
            .flex()
            .flex_col()
            .child(
                row()
                    .h(px(46.))
                    .flex_none()
                    .border_b_1()
                    .border_color(rgb(LINE))
                    .pr(px(9.))
                    .child(
                        row()
                            .h_full()
                            .flex_1()
                            .window_control_area(WindowControlArea::Drag)
                            .pl(px(18.))
                            .gap(px(10.))
                            .child(icon("sliders-horizontal", 16.).text_color(rgb(ACCENT)))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Always On Clock"),
                            )
                            .child(div().w(px(1.)).h(px(14.)).bg(rgb(LINE)))
                            .child(div().text_color(rgb(MUTED)).child("Settings")),
                    )
                    .child(
                        button("close", "Close settings")
                            .size(px(30.))
                            .child(icon("x", 16.))
                            .on_click(|_, window, _| window.remove_window()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.sidebar(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .bg(rgb(CANVAS))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .id(("pane", self.section))
                                    .overflow_y_scroll()
                                    .flex_1()
                                    .px(px(24.))
                                    .pt(px(16.))
                                    .pb(px(20.))
                                    .child(self.preview())
                                    .child(
                                        div()
                                            .text_size(px(20.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .pb(px(6.))
                                            .child(SECTIONS[self.section].0),
                                    )
                                    .child(section),
                            )
                            .when_some(self.error.clone(), |v, error| {
                                v.child(
                                    div()
                                        .px(px(24.))
                                        .py(px(10.))
                                        .text_color(rgb(DANGER))
                                        .bg(rgb(0x301b20))
                                        .whitespace_normal()
                                        .child(error),
                                )
                            }),
                    ),
            )
    }
}
