mod preferences;
use crate::event::{Event, Events};
use gpui::{prelude::*, *};
pub use preferences::Preferences;
use std::{borrow::Cow, sync::Arc};

const CHROME: u32 = 0x0b0c0e;
const CANVAS: u32 = 0x121316;
const RAISED: u32 = 0x1b1e23;
const HOVER: u32 = 0x252932;
const LINE: u32 = 0x2a2d34;
const FG: u32 = 0xeff1f6;
const MUTED: u32 = 0xa8afbc;
const ACCENT: u32 = 0x9bbaff;
const SELECTED: u32 = 0x202e4f;
const DANGER: u32 = 0xff958e;

pub struct Icons;
impl AssetSource for Icons {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        macro_rules! icons {
            ($($name:literal),+) => {
                match path {
                    $($name => include_bytes!(concat!("../../icons/", $name, ".svg")).as_slice(),)+
                    _=>return Ok(None),
                }
            }
        }
        Ok(Some(Cow::Borrowed(icons!(
            "clock-3",
            "sliders-horizontal",
            "settings",
            "pin",
            "palette",
            "zap",
            "info",
            "x",
            "check",
            "keyboard",
            "arrow-up-right",
            "rotate-ccw",
            "sun",
            "moon",
            "circle-alert"
        ))))
    }

    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

fn icon(name: &'static str, size: f32) -> Svg {
    svg()
        .path(name)
        .size(px(size))
        .flex_none()
        .text_color(rgb(MUTED))
}

fn row() -> Div {
    div().flex().items_center()
}

struct Hint(&'static str);
impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(rgb(RAISED))
            .text_color(rgb(FG))
            .text_size(px(12.))
            .max_w(px(196.))
            .whitespace_normal()
            .rounded(px(6.))
            .px(px(9.))
            .py(px(5.))
            .border_1()
            .border_color(rgb(LINE))
            .child(self.0)
    }
}

fn hint(label: &'static str) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |_, cx| cx.new(|_| Hint(label)).into()
}

fn control(id: &'static str, label: impl Into<SharedString>) -> Stateful<Div> {
    row()
        .id(id)
        .focusable()
        .tab_stop(true)
        .role(Role::Button)
        .aria_label(label)
        .justify_center()
        .gap(px(7.))
        .h(px(32.))
        .rounded(px(7.))
        .cursor_pointer()
        .border_1()
        .border_color(transparent_black())
        .text_size(px(13.))
        .text_color(rgb(FG))
        .font_weight(FontWeight::MEDIUM)
        .focus_visible(|s| s.border_color(rgb(ACCENT)))
}

fn button(id: &'static str, label: impl Into<SharedString>) -> Stateful<Div> {
    control(id, label)
        .hover(move |s| {
            if id == "quit" || id == "close" {
                s.bg(rgb(0x56272e))
            } else {
                s.bg(rgb(HOVER))
            }
        })
        .active(|s| s.bg(rgb(SELECTED)))
}

fn keyboard(e: &KeyDownEvent, window: &mut Window, cx: &mut App) {
    if e.keystroke.key == "tab" {
        if e.keystroke.modifiers.shift {
            window.focus_prev(cx)
        } else {
            window.focus_next(cx)
        }
        cx.stop_propagation();
    }
}

/// A single entity is mounted in both windows. A tick invalidates just this
/// view, leaving the focused field, preview frame and navigation alone.
#[derive(Default)]
pub struct Readout {
    image: Option<Arc<RenderImage>>,
    label: String,
    scale: f32,
}

impl Readout {
    pub fn replace(
        &mut self,
        image: Option<Arc<RenderImage>>,
        label: String,
        scale: f32,
        cx: &mut Context<Self>,
    ) {
        if let Some(old) = self.image.take() {
            cx.drop_image(old, None);
        }
        self.image = image;
        self.label = label;
        self.scale = scale;
        cx.notify();
    }
}

impl Render for Readout {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("time")
            .flex_none()
            .role(Role::Label)
            .aria_label(self.label.clone())
            .when_some(self.image.clone(), |view, image| {
                let size = image.size(0);
                view.child(
                    img(image)
                        .w(px(size.width.0 as f32 / self.scale))
                        .h(px(size.height.0 as f32 / self.scale)),
                )
            })
    }
}

pub struct ClockWindow {
    events: Events,
    readout: Entity<Readout>,
    focus: FocusHandle,
}

impl ClockWindow {
    pub fn new(
        events: Events,
        readout: Entity<Readout>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.observe_window_bounds(window, |this, _, _| {
            this.events.send(Event::Moved);
        })
        .detach();
        Self {
            events,
            readout,
            focus,
        }
    }
}

impl Render for ClockWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("clock")
            .track_focus(&self.focus)
            .on_key_down(keyboard)
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(8.))
            .gap(px(8.))
            .font_family(".SystemUIFont")
            .text_color(rgb(FG))
            .child(
                row()
                    .flex_none()
                    .h(px(38.))
                    .w(px(244.))
                    .rounded_full()
                    .bg(rgba(0x101217f5))
                    .border_1()
                    .border_color(rgb(0x343842))
                    .pr(px(4.))
                    .child(
                        row()
                            .h_full()
                            .flex_1()
                            .pl(px(12.))
                            .gap(px(7.))
                            .text_size(px(12.))
                            .window_control_area(WindowControlArea::Drag)
                            .child(icon("clock-3", 15.).text_color(rgb(ACCENT)))
                            .child("Always On Clock"),
                    )
                    .child(
                        button("settings", "Open settings")
                            .tooltip(hint("Settings"))
                            .size(px(28.))
                            .rounded_full()
                            .child(icon("settings", 15.))
                            .on_click(
                                cx.listener(|this, _, _, _| this.events.send(Event::Settings)),
                            ),
                    )
                    .child(
                        button("pin", "Pin above other windows and let clicks pass through")
                            .tooltip(hint(
                                "Keep on top and pass clicks through. Unpin from the tray.",
                            ))
                            .h(px(28.))
                            .px(px(8.))
                            .rounded_full()
                            .bg(rgb(SELECTED))
                            .text_color(rgb(ACCENT))
                            .text_size(px(12.))
                            .gap(px(4.))
                            .child(icon("pin", 13.).text_color(rgb(ACCENT)))
                            .child("Pin")
                            .on_click(cx.listener(|this, _, _, _| this.events.send(Event::Pin))),
                    )
                    .child(
                        button("quit", "Quit Always On Clock")
                            .tooltip(hint("Quit Always On Clock"))
                            .size(px(26.))
                            .rounded_full()
                            .text_color(rgb(MUTED))
                            .child(icon("x", 14.))
                            .on_click(cx.listener(|this, _, _, _| this.events.send(Event::Quit))),
                    ),
            )
            .child(
                div()
                    .window_control_area(WindowControlArea::Drag)
                    .child(self.readout.clone()),
            )
    }
}
