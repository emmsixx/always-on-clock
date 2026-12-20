//! Serialise user actions and Win32 messages on GPUI's foreground executor.
//! The channel sleeps between events. The only periodic work is a one-shot
//! timer aimed at the next wall-clock boundary while a readout is visible.
use crate::{
    event::{Event, Events},
    face::Face,
    geometry::{DEFAULT_HEIGHT, DEFAULT_WIDTH, Rect},
    native::{self, Monitor, Shell},
    settings::{Change, Settings, Store},
    ui::{ClockWindow, Icons, Preferences, Readout},
};
use anyhow::{Context as _, Result};
use gpui::{
    AppContext, Application, AsyncApp, Entity, GraphicalEnvironment, Platform, QuitMode,
    TitlebarOptions, WindowBackgroundAppearance, WindowHandle, WindowOptions, WindowingRequest, px,
    size,
};
use std::{path::PathBuf, rc::Rc};

pub fn run() -> Result<()> {
    let (tx, rx) = async_channel::unbounded();
    let events = Events(tx);
    let Some(mut shell) = Shell::create(events.clone())? else {
        return Ok(());
    };
    let path = PathBuf::from(
        std::env::var_os("APPDATA").context("Missing Windows application data directory")?,
    )
    .join("com.emmsixx.always-on-clock")
    .join("settings.json");
    let (store, settings) = match Store::open(path) {
        Ok((store, s)) => (Some(store), s),
        Err(e) => {
            native::alert(&format!(
                "Could not read settings.json. Your file will be left untouched.\n\n{e:#}"
            ));
            (None, Settings::default())
        }
    };
    let mut error = shell
        .shortcut(&settings.global_shortcut)
        .err()
        .map(|e| e.to_string());
    if settings.launch_on_startup && native::set_startup(true).is_err() {
        error = Some("Could not enable startup. Check your Windows sign-in settings.".into());
    }
    let platform = Rc::new(gpui_platform_windows::WindowsPlatform::new(false)?);
    let face = Face::new(platform.text_system())?;
    let monitor = Monitor::for_clock(&settings)?;
    Application::with_platform(platform)
        .with_assets(Icons)
        .with_quit_mode(QuitMode::Explicit)
        .with_windowing(WindowingRequest::Headless)
        .run(move |cx| {
            let readout = cx.new(|_| Readout::default());
            let closed = events.clone();
            cx.on_window_closed(move |_, id| closed.send(Event::Closed(id)))
                .detach();
            let mut runtime = Runtime {
                events,
                shell,
                store,
                settings,
                face,
                monitor,
                readout,
                clock: None,
                preferences: None,
                visible: true,
                dirty: false,
                error,
                custom_colors: [0xffffff; 16],
            };
            cx.spawn(async move |cx| {
                if let Err(err) = runtime.start(cx).await {
                    native::alert(&format!("Could not open the clock.\n\n{err:#}"));
                } else {
                    while let Ok(event) = rx.recv().await {
                        match runtime.handle(event, cx).await {
                            Ok(true) => continue,
                            Ok(false) => break,
                            Err(e) => {
                                // A failed open can leave a graphics session
                                // attached without any window to render.
                                let _ = runtime.release_gpu_if_idle(cx).await;
                                runtime.report(e, cx);
                            }
                        }
                    }
                    if let Err(e) = runtime.flush() {
                        native::alert(&e.to_string());
                    }
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    Ok(())
}

struct Runtime {
    events: Events,
    shell: Shell,
    store: Option<Store>,
    settings: Settings,
    monitor: Monitor,
    face: Face,
    readout: Entity<Readout>,
    clock: Option<WindowHandle<ClockWindow>>,
    preferences: Option<WindowHandle<Preferences>>,
    visible: bool,
    dirty: bool,
    error: Option<String>,
    custom_colors: [u32; 16],
}

impl Runtime {
    async fn start(&mut self, cx: &mut AsyncApp) -> Result<()> {
        if self.settings.pinned {
            match self.display(true, true, cx).await {
                Ok(()) => return Ok(()),
                Err(e) => self.report(e, cx),
            }
        }
        self.display(false, true, cx).await
    }

    async fn handle(&mut self, event: Event, cx: &mut AsyncApp) -> Result<bool> {
        let pinned = self.settings.pinned;
        match event {
            Event::Tick => self.refresh(cx)?,
            Event::Tray => {
                if let Some(event) = self.shell.menu(self.visible, pinned) {
                    self.events.send(event);
                }
            }
            Event::TrayRestart => {
                self.shell.tray_restarted();
                if self.shell.set_tray(pinned || !self.visible).is_err() {
                    self.display(false, true, cx).await?;
                }
            }
            Event::Hotkey | Event::Toggle => {
                if matches!(event, Event::Hotkey)
                    && let Some(prefs) = self.preferences
                    && prefs.update(cx, |view, _, cx| view.finish_recording(cx))?
                {
                    return Ok(true);
                }
                self.display(pinned, !self.visible, cx).await?;
            }
            Event::Pin => self.display(!pinned, true, cx).await?,
            Event::Settings => self.open_preferences(cx).await?,
            Event::Show => {
                if !self.visible {
                    self.display(pinned, true, cx).await?;
                }
                if let Some(clock) = self.clock {
                    clock.update(cx, |_, w, _| w.activate_window())?;
                } else {
                    self.open_preferences(cx).await?;
                }
            }
            Event::Closed(id) => {
                if self.clock.is_some_and(|h| h.window_id() == id) {
                    return Ok(false);
                }
                if self.preferences.is_some_and(|h| h.window_id() == id) {
                    self.preferences = None;
                    self.release_gpu_if_idle(cx).await?;
                    self.flush()?;
                }
            }
            Event::Moved => {
                if let Some(clock) = self.clock
                    && let Ok(Some(rect)) =
                        clock.update(cx, |_, w, _| native::client_bounds(native::hwnd(w)))
                    && (self.settings.window_position != Some(rect.origin)
                        || self.settings.window_size != Some(rect.size))
                {
                    self.settings.window_position = Some(rect.origin);
                    self.settings.window_size = Some(rect.size);
                    self.changed();
                    let monitor = Monitor::for_clock(&self.settings)?;
                    let rescale = monitor.scale != self.monitor.scale;
                    self.monitor = monitor;
                    if rescale {
                        self.refresh(cx)?;
                    } else {
                        self.fit_clock(cx)?;
                    }
                }
            }
            Event::DisplayChanged => {
                self.monitor = Monitor::for_clock(&self.settings)?;
                if let Some(clock) = self.clock {
                    let hwnd = clock.update(cx, |_, w, _| native::hwnd(w))?;
                    native::place_window(hwnd, self.rect())?;
                }
                self.refresh(cx)?;
            }
            Event::Save => {
                self.flush()?;
                self.update_preferences(cx);
            }
            Event::Edit(change) => self.edit(change, cx)?,
            Event::PickColor(text) => {
                if let Some(prefs) = self.preferences {
                    let owner = prefs.update(cx, |_, window, _| native::hwnd(window))?;
                    let old = if text {
                        self.settings.text_color
                    } else {
                        self.settings.background_color
                    };
                    if let Some(color) = native::choose_color(owner, old, &mut self.custom_colors)?
                    {
                        self.edit(
                            if text {
                                Change::TextColor(color)
                            } else {
                                Change::BackgroundColor(color)
                            },
                            cx,
                        )?;
                    }
                }
            }
            Event::Link(url) => native::open_url(url)?,
            Event::Quit => return Ok(false),
        }
        Ok(true)
    }

    fn edit(&mut self, change: Change, cx: &mut AsyncApp) -> Result<()> {
        let shortcut = matches!(change, Change::Shortcut(_) | Change::Reset);
        let redraw = !matches!(change, Change::Shortcut(_) | Change::Startup(_));
        let next = self.settings.changed(change);
        let old = &self.settings;
        if shortcut {
            self.shell.shortcut(&next.global_shortcut)?;
        }
        if next.launch_on_startup != old.launch_on_startup
            && let Err(e) = native::set_startup(next.launch_on_startup)
        {
            if next.global_shortcut != old.global_shortcut {
                self.shell.shortcut(&old.global_shortcut)?;
            }
            return Err(e.context("Could not change startup. Check your Windows sign-in settings."));
        }
        self.error = None;
        if self.settings != next {
            if redraw {
                self.face.settings_changed(&self.settings, &next);
            }
            self.settings = next;
            self.changed();
            if redraw {
                self.refresh(cx)?;
            }
        }
        self.update_preferences(cx);
        Ok(())
    }

    fn changed(&mut self) {
        if self.store.is_some() {
            self.dirty = true;
            self.shell.debounce_save();
        }
    }

    fn flush(&mut self) -> Result<()> {
        if self.dirty
            && let Some(store) = self.store.as_mut()
        {
            store
                .save(&self.settings)
                .context("Could not save settings. Check access to the application data folder.")?;
            self.dirty = false;
        }
        Ok(())
    }

    fn report(&mut self, e: anyhow::Error, cx: &mut AsyncApp) {
        if self.preferences.is_some() {
            self.error = Some(e.to_string());
            self.update_preferences(cx);
        } else {
            native::alert(&format!("{e:#}"));
        }
    }

    fn update_preferences(&self, cx: &mut AsyncApp) {
        if let Some(prefs) = self.preferences {
            let _ = prefs.update(cx, |view, _, cx| {
                view.settings = self.settings.clone();
                view.saving = self.dirty;
                view.error = self.error.clone().or_else(|| {
                    self.store.is_none().then(|| {
                        "Settings are read-only. Repair settings.json and reopen the clock.".into()
                    })
                });
                cx.notify();
            });
        }
    }

    fn rect(&self) -> Rect {
        self.monitor
            .work
            .clock(&self.settings, self.face.size(), self.monitor.scale)
    }

    fn draw(&mut self) -> Result<()> {
        let now = native::now();
        self.shell
            .tick(Some(now.next_tick_ms(self.settings.show_seconds)));
        self.face.draw(now, &self.settings, self.monitor.scale)
    }

    fn present(&mut self) -> Result<()> {
        let pixels = self.face.bitmap();
        let clock = match (self.settings.window_position, self.settings.window_size) {
            (Some(origin), Some(size)) => Rect { origin, size },
            _ => self.rect(),
        };
        let origin = self
            .monitor
            .work
            .pinned_origin(clock, self.face.size(), self.monitor.scale);
        self.shell.show(origin, pixels)
    }

    fn fit_clock(&self, cx: &mut AsyncApp) -> Result<()> {
        if let Some(clock) = self.clock {
            let rect = self.rect();
            if Some(rect.size) != self.settings.window_size {
                let hwnd = clock.update(cx, |_, w, _| native::hwnd(w))?;
                native::place_window(hwnd, rect)?;
            }
        }
        Ok(())
    }

    fn update_image(&self, cx: &mut AsyncApp) {
        let image = self.face.image();
        self.readout.update(cx, |v, cx| {
            v.replace(Some(image), self.face.label.clone(), self.monitor.scale, cx)
        });
    }

    fn refresh(&mut self, cx: &mut AsyncApp) -> Result<()> {
        if !self.visible && self.preferences.is_none() {
            self.shell.tick(None);
            return Ok(());
        }
        self.draw()?;
        if self.settings.pinned && self.visible {
            self.present()?;
        }
        if self.preferences.is_some() || self.clock.is_some() {
            self.update_image(cx);
            self.fit_clock(cx)?;
        }
        Ok(())
    }

    async fn windowed(cx: &mut AsyncApp) -> Result<()> {
        if cx.update(|cx| cx.graphical_environment()).is_none() {
            cx.update(|cx| {
                cx.request_windowing(WindowingRequest::Windowed(GraphicalEnvironment::detect()))
            })
            .await?;
        }
        Ok(())
    }

    async fn release_gpu_if_idle(&self, cx: &mut AsyncApp) -> Result<()> {
        if self.clock.is_none() && self.preferences.is_none() {
            if !self.visible {
                self.shell.tick(None);
            }
            self.readout
                .update(cx, |view, cx| view.replace(None, String::new(), 1., cx));
            if cx.update(|cx| cx.graphical_environment()).is_some() {
                cx.update(|cx| cx.request_windowing(WindowingRequest::Headless))
                    .await?;
            }
        }
        Ok(())
    }

    async fn display(&mut self, pinned: bool, visible: bool, cx: &mut AsyncApp) -> Result<()> {
        // Install a working recovery path and draw the destination before
        // retiring the interactive window. A failed pin leaves controls usable.
        if pinned || !visible {
            self.shell.set_tray(true)?;
        }
        if visible {
            self.draw()?;
        }
        if visible && pinned {
            self.present()?;
        }
        if visible && !pinned {
            if self.clock.is_none() {
                Self::windowed(cx).await?;
                self.update_image(cx);
                let events = self.events.clone();
                let readout = self.readout.clone();
                let rect = self.rect();
                let options = WindowOptions {
                    titlebar: Some(titlebar("Always On Clock")),
                    window_bounds: Some(self.monitor.bounds(rect)),
                    window_min_size: Some(size(px(DEFAULT_WIDTH), px(DEFAULT_HEIGHT))),
                    window_background: WindowBackgroundAppearance::Transparent,
                    display_id: Some(self.monitor.id),
                    is_minimizable: false,
                    ..Default::default()
                };
                let clock = cx
                    .open_window(options, move |w, cx| {
                        cx.new(|cx| ClockWindow::new(events, readout, w, cx))
                    })
                    .await?;
                self.clock = Some(clock);
                let hwnd = clock.update(cx, |_, w, _| {
                    native::hide_clock_border(w);
                    native::hwnd(w)
                })?;
                if let Err(e) = native::place_window(hwnd, rect) {
                    self.report(e, cx);
                }
                self.events.send(Event::Moved);
            }
            self.shell.set_tray(false)?;
        } else if let Some(clock) = self.clock.take() {
            clock.update(cx, |_, w, _| w.remove_window())?;
        }
        if !pinned || !visible {
            self.shell.hide();
        }
        if self.settings.pinned != pinned {
            self.settings.pinned = pinned;
            self.changed();
        }
        self.visible = visible;
        self.release_gpu_if_idle(cx).await
    }

    async fn open_preferences(&mut self, cx: &mut AsyncApp) -> Result<()> {
        if let Some(prefs) = self.preferences {
            prefs.update(cx, |_, w, _| w.activate_window())?;
            return Ok(());
        }
        Self::windowed(cx).await?;
        self.draw()?;
        self.update_image(cx);
        let rect = self.monitor.work.adjacent(self.rect(), self.monitor.scale);
        let events = self.events.clone();
        let readout = self.readout.clone();
        let settings = self.settings.clone();
        let options = WindowOptions {
            titlebar: Some(titlebar("Always On Clock — Settings")),
            window_bounds: Some(self.monitor.bounds(rect)),
            window_min_size: Some(size(px(620.), px(480.))),
            display_id: Some(self.monitor.id),
            ..Default::default()
        };
        let prefs = cx
            .open_window(options, move |w, cx| {
                cx.new(|cx| Preferences::new(settings, events, readout, w, cx))
            })
            .await?;
        self.preferences = Some(prefs);
        native::place_window(prefs.update(cx, |_, w, _| native::hwnd(w))?, rect)?;
        self.update_preferences(cx);
        Ok(())
    }
}

fn titlebar(title: &'static str) -> TitlebarOptions {
    TitlebarOptions {
        title: Some(title.into()),
        appears_transparent: true,
        ..Default::default()
    }
}
