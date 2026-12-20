//! Windows integration lives on GPUI's UI thread. The layered window doubles
//! as a message sink even when hidden. Never borrow GPUI in a window procedure:
//! Win32 may re-enter it while GPUI is updating an entity.
mod bitmap;
#[cfg(test)]
mod tests;
use crate::{
    clock::LocalTime,
    event::{Event, Events},
    geometry::Rect,
    settings::{Color, Position, Settings, Size},
    shortcut::Shortcut,
};
use anyhow::{Context, Result, bail, ensure};
use bitmap::Bitmap;
use gpui::{Bounds, DisplayId, Window, WindowBounds, point, px, size};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::OnceCell,
    io,
    os::windows::{
        ffi::OsStrExt,
        io::{FromRawHandle, OwnedHandle},
    },
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{
            LibraryLoader::GetModuleHandleW, Registry::*, SystemInformation::GetLocalTime,
            Threading::CreateMutexW,
        },
        UI::{
            Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

#[cfg(not(test))]
const CLASS: *const u16 = w!("com.emmsixx.always-on-clock.overlay");
#[cfg(test)]
const CLASS: *const u16 = w!("com.emmsixx.always-on-clock.overlay.test");
const TITLE: *const u16 = w!("Always On Clock");
const TRAY: u32 = WM_APP + 1;
const SHOW: u32 = WM_APP + 2;
const TICK: usize = 1;
const SAVE: usize = 2;

thread_local! {
    static EVENTS: OnceCell<Events> = const {OnceCell::new()};
    static TASKBAR_CREATED: u32 = unsafe {RegisterWindowMessageW(w!("TaskbarCreated"))};
}

fn check(ok: i32) -> Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error().into())
    } else {
        Ok(())
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn alert(text: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            TITLE,
            MB_OK | MB_ICONWARNING,
        );
    }
}

pub fn now() -> LocalTime {
    let mut s = SYSTEMTIME::default();
    unsafe {
        GetLocalTime(&mut s);
    }
    LocalTime {
        year: s.wYear,
        month: s.wMonth,
        day: s.wDay,
        weekday: s.wDayOfWeek,
        hour: s.wHour,
        minute: s.wMinute,
        second: s.wSecond,
        millis: s.wMilliseconds,
    }
}

pub fn hwnd(window: &Window) -> HWND {
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get() as HWND,
        _ => null_mut(),
    }
}

pub fn client_bounds(h: HWND) -> Option<Rect> {
    let mut r = RECT::default();
    let mut p = POINT::default();
    unsafe {
        if IsIconic(h) != 0
            || IsZoomed(h) != 0
            || GetClientRect(h, &mut r) == 0
            || ClientToScreen(h, &mut p) == 0
        {
            return None;
        }
    }
    (r.right > 0 && r.bottom > 0).then_some(Rect {
        origin: Position { x: p.x, y: p.y },
        size: Size {
            width: r.right,
            height: r.bottom,
        },
    })
}

pub fn hide_clock_border(window: &Window) {
    // Windows 11 draws a rectangular frame around transparent resizable
    // windows. Older builds ignore this attribute.
    unsafe {
        DwmSetWindowAttribute(
            hwnd(window),
            DWMWA_BORDER_COLOR as u32,
            std::ptr::from_ref(&DWMWA_COLOR_NONE).cast(),
            size_of::<u32>() as u32,
        );
    }
}

/// Window placement includes a non-client frame, even with a transparent title
/// bar. Correct the measured difference to avoid drift on each pin/unpin.
pub fn place_window(h: HWND, needed: Rect) -> Result<()> {
    let Some(client) = client_bounds(h) else {
        return Ok(());
    };
    if client == needed {
        return Ok(());
    }
    let mut outer = RECT::default();
    unsafe {
        check(GetWindowRect(h, &mut outer))?;
        check(SetWindowPos(
            h,
            null_mut(),
            outer.left + needed.origin.x - client.origin.x,
            outer.top + needed.origin.y - client.origin.y,
            outer.right - outer.left + needed.size.width - client.size.width,
            outer.bottom - outer.top + needed.size.height - client.size.height,
            SWP_NOACTIVATE | SWP_NOZORDER,
        ))
    }
}

pub struct Monitor {
    pub work: Rect,
    pub scale: f32,
    pub id: DisplayId,
}
impl Monitor {
    pub fn for_clock(settings: &Settings) -> Result<Self> {
        let pos = settings.window_position.unwrap_or(Position { x: 0, y: 0 });
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (mut x, mut y) = (96, 96);
        unsafe {
            // Match Windows' choice of DPI for a window spanning two displays.
            let monitor = match (settings.window_position, settings.window_size) {
                (Some(p), Some(size)) => MonitorFromRect(
                    &RECT {
                        left: p.x,
                        top: p.y,
                        right: p.x.saturating_add(size.width),
                        bottom: p.y.saturating_add(size.height),
                    },
                    MONITOR_DEFAULTTONEAREST,
                ),
                _ => MonitorFromPoint(POINT { x: pos.x, y: pos.y }, MONITOR_DEFAULTTONEAREST),
            };
            check(GetMonitorInfoW(monitor, &mut info))?;
            let area = info.rcWork;
            ensure!(
                area.right > area.left && area.bottom > area.top,
                "The monitor has no usable work area."
            );
            let work = Rect {
                origin: Position {
                    x: area.left,
                    y: area.top,
                },
                size: Size {
                    width: area.right - area.left,
                    height: area.bottom - area.top,
                },
            };
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            Ok(Self {
                work,
                scale: (x as f32 / 96.).clamp(0.5, 8.),
                id: DisplayId::new(monitor as u64),
            })
        }
    }

    pub fn bounds(&self, rect: Rect) -> WindowBounds {
        let logical = |n: i32| px(n as f32 / self.scale);
        WindowBounds::Windowed(Bounds::new(
            point(logical(rect.origin.x), logical(rect.origin.y)),
            size(logical(rect.size.width), logical(rect.size.height)),
        ))
    }
}

pub fn set_startup(enabled: bool) -> Result<()> {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let result = if enabled {
        let path = std::env::current_exe()?;
        let value: Vec<_> = std::iter::once(34u16)
            .chain(path.as_os_str().encode_wide())
            .chain([34, 0])
            .collect();
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key,
                TITLE,
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        }
    } else {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, TITLE) }
    };
    if result == ERROR_SUCCESS || (!enabled && result == ERROR_FILE_NOT_FOUND) {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(result as i32).into())
    }
}

pub fn choose_color(owner: HWND, color: Color, custom: &mut [u32; 16]) -> Result<Option<Color>> {
    // COLORREF is 0x00bbggrr.
    let swap = |rgb: u32| rgb.swap_bytes() >> 8;
    let mut dialog = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner,
        rgbResult: swap(color.0),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    if unsafe { ChooseColorW(&mut dialog) } != 0 {
        Ok(Some(Color(swap(dialog.rgbResult))))
    } else {
        ensure!(
            unsafe { CommDlgExtendedError() } == 0,
            "Could not open the Windows color picker."
        );
        Ok(None)
    }
}

pub fn open_url(url: &'static str) -> Result<()> {
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            wide(url).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    ensure!(result as isize > 32, "Could not open {url}");
    Ok(())
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let event = match msg {
        WM_NCHITTEST => return HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_HOTKEY => Event::Hotkey,
        WM_TIMER if w == TICK || w == SAVE => {
            unsafe {
                KillTimer(hwnd, w);
            }
            if w == TICK { Event::Tick } else { Event::Save }
        }
        WM_TIMECHANGE => Event::Tick,
        WM_POWERBROADCAST if w == PBT_APMRESUMEAUTOMATIC as usize => Event::Tick,
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED => Event::DisplayChanged,
        TRAY if matches!(l as u32, WM_LBUTTONUP | WM_RBUTTONUP | WM_CONTEXTMENU) => Event::Tray,
        SHOW => Event::Show,
        WM_CLOSE => Event::Quit,
        _ if msg != 0 && TASKBAR_CREATED.with(|id| msg == *id) => Event::TrayRestart,
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    EVENTS.with(|slot| {
        if let Some(tx) = slot.get() {
            tx.send(event)
        }
    });
    0
}

pub struct Shell {
    _instance: OwnedHandle,
    handle: HWND,
    tray: NOTIFYICONDATAW,
    tray_visible: bool,
    hotkey: Option<(i32, Shortcut)>,
    bitmap: Option<Bitmap>,
}

impl Shell {
    pub fn create(events: Events) -> Result<Option<Self>> {
        unsafe {
            // A session-local mutex closes the double-launch race before GPUI starts.
            let mutex = CreateMutexW(null(), 0, CLASS);
            ensure!(!mutex.is_null(), "Could not initialize Always On Clock");
            let existing = GetLastError() == ERROR_ALREADY_EXISTS;
            let mutex = OwnedHandle::from_raw_handle(mutex);
            if existing {
                let previous = FindWindowW(CLASS, null());
                if !previous.is_null() {
                    PostMessageW(previous, SHOW, 0, 0);
                }
                return Ok(None);
            }
            let instance = GetModuleHandleW(null());
            let icon = LoadIconW(instance, std::ptr::without_provenance(1));
            let wc = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: CLASS,
                hIcon: icon,
                ..Default::default()
            };
            check(RegisterClassW(&wc).into())?;
            let handle = CreateWindowExW(
                WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE,
                CLASS,
                TITLE,
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if handle.is_null() {
                return Err(io::Error::last_os_error().into());
            }
            EVENTS.with(|slot| {
                let _ = slot.set(events);
            });
            let mut tray = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: handle,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: TRAY,
                hIcon: icon,
                ..Default::default()
            };
            let tip = wide("Always On Clock");
            tray.szTip[..tip.len()].copy_from_slice(&tip);
            Ok(Some(Self {
                _instance: mutex,
                handle,
                tray,
                tray_visible: false,
                hotkey: None,
                bitmap: None,
            }))
        }
    }

    pub fn shortcut(&mut self, value: &str) -> Result<()> {
        let shortcut = Shortcut::parse(value)?;
        if self.hotkey.is_some_and(|(_, old)| old == shortcut) {
            return Ok(());
        }
        // Acquire the replacement first. A conflict keeps the old shortcut alive.
        let id = if matches!(self.hotkey, Some((1, _))) {
            2
        } else {
            1
        };
        unsafe {
            check(RegisterHotKey(
                self.handle,
                id,
                shortcut.modifiers | MOD_NOREPEAT,
                shortcut.key,
            ))
            .context("Shortcut unavailable. Try another combination.")?;
            if let Some((old, _)) = self.hotkey.replace((id, shortcut)) {
                UnregisterHotKey(self.handle, old);
            }
        }
        Ok(())
    }

    pub fn tick(&self, delay: Option<u32>) {
        unsafe {
            if let Some(ms) = delay {
                SetTimer(self.handle, TICK, ms, None);
            } else {
                KillTimer(self.handle, TICK);
            }
        }
    }

    pub fn debounce_save(&self) {
        unsafe {
            SetTimer(self.handle, SAVE, 250, None);
        }
    }

    pub fn set_tray(&mut self, visible: bool) -> Result<()> {
        if self.tray_visible != visible {
            if visible {
                ensure!(
                    unsafe { Shell_NotifyIconW(NIM_ADD, &self.tray) } != 0,
                    "Windows couldn't show the tray icon. The clock will stay interactive."
                );
            } else {
                unsafe {
                    Shell_NotifyIconW(NIM_DELETE, &self.tray);
                }
            }
            self.tray_visible = visible;
        }
        Ok(())
    }

    pub fn tray_restarted(&mut self) {
        self.tray_visible = false;
    }

    pub fn menu(&self, visible: bool, pinned: bool) -> Option<Event> {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return None;
            }
            AppendMenuW(
                menu,
                MF_STRING,
                1,
                if visible {
                    w!("&Hide clock")
                } else {
                    w!("&Show clock")
                },
            );
            AppendMenuW(menu, MF_STRING, 2, w!("&Settings…"));
            AppendMenuW(
                menu,
                MF_STRING,
                3,
                if pinned {
                    w!("&Unpin clock")
                } else {
                    w!("&Pin clock")
                },
            );
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, 4, w!("&Quit Always On Clock"));
            let mut point = POINT::default();
            GetCursorPos(&mut point);
            SetForegroundWindow(self.handle);
            let id = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
                point.x,
                point.y,
                0,
                self.handle,
                null(),
            );
            PostMessageW(self.handle, WM_NULL, 0, 0);
            DestroyMenu(menu);
            match id {
                1 => Some(Event::Toggle),
                2 => Some(Event::Settings),
                3 => Some(Event::Pin),
                4 => Some(Event::Quit),
                _ => None,
            }
        }
    }

    pub fn show(&mut self, origin: Position, pixels: &tiny_skia::Pixmap) -> Result<()> {
        let width = pixels.width() as i32;
        let height = pixels.height() as i32;
        if self
            .bitmap
            .as_ref()
            .is_none_or(|b| b.size.cx != width || b.size.cy != height)
        {
            self.bitmap = Some(Bitmap::new(width, height)?);
        }
        self.bitmap
            .as_mut()
            .unwrap()
            .present(self.handle, origin, pixels)?;
        unsafe {
            if IsWindowVisible(self.handle) == 0 {
                check(SetWindowPos(
                    self.handle,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                ))?;
            }
        }
        Ok(())
    }

    pub fn hide(&mut self) {
        if self.bitmap.take().is_some() {
            unsafe {
                ShowWindow(self.handle, SW_HIDE);
            }
        }
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        let _ = self.set_tray(false);
        unsafe {
            if let Some((id, _)) = self.hotkey {
                UnregisterHotKey(self.handle, id);
            }
            DestroyWindow(self.handle);
        }
    }
}
