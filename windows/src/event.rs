use crate::settings::Change;
use async_channel::Sender;

#[derive(Clone, Debug)]
pub enum Event {
    Tick,
    Save,
    Tray,
    TrayRestart,
    Hotkey,
    Toggle,
    Pin,
    Settings,
    Show,
    Quit,
    Moved,
    DisplayChanged,
    Closed(gpui::WindowId),
    Edit(Change),
    PickColor(bool),
    Link(&'static str),
}

#[derive(Clone)]
pub struct Events(pub Sender<Event>);
impl Events {
    pub fn send(&self, event: Event) {
        // Unbounded, local channel. A closed receiver means the app is exiting.
        let _ = self.0.try_send(event);
    }
}
