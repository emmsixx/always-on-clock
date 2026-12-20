use super::*;

#[test]
fn layered_clock_is_topmost_click_through_and_nonactivating() -> Result<()> {
    let (tx, rx) = async_channel::unbounded();
    let mut shell = Shell::create(Events(tx.clone()))?.context("Unexpected second instance")?;
    assert!(Shell::create(Events(tx))?.is_none());
    let mut pixels = tiny_skia::Pixmap::new(64, 32).unwrap();
    pixels.fill(tiny_skia::Color::from_rgba8(20, 30, 40, 128));
    let pos = Position { x: 20, y: 30 };
    shell.show(pos, &pixels)?;
    let first_dc = shell.bitmap.as_ref().unwrap().dc;
    shell.show(pos, &pixels)?;
    assert_eq!(shell.bitmap.as_ref().unwrap().dc, first_dc);
    let window = shell.handle;
    // Test the real HWND, including the result of UpdateLayeredWindow.
    unsafe {
        let styles = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        let expected =
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        assert_eq!(styles & expected, expected);
        assert_ne!(IsWindowVisible(window), 0);
        assert_ne!(GetActiveWindow(), window);
        let mut r = RECT::default();
        check(GetWindowRect(window, &mut r))?;
        assert_eq!((r.left, r.top, r.right, r.bottom), (20, 30, 84, 62));
        assert_eq!(
            SendMessageW(window, WM_NCHITTEST, 0, 0),
            HTTRANSPARENT as LRESULT
        );
        assert_eq!(
            SendMessageW(window, WM_MOUSEACTIVATE, 0, 0),
            MA_NOACTIVATE as LRESULT
        );
        SendMessageW(window, WM_TIMECHANGE, 0, 0);
    }
    assert!(std::iter::from_fn(|| rx.try_recv().ok()).any(|event| matches!(event, Event::Tick)));
    shell.hide();
    assert_eq!(unsafe { IsWindowVisible(window) }, 0);
    assert!(shell.bitmap.is_none());

    // Simulate a second app owning the requested combination. Failure must
    // not strand the user with a hidden clock and a broken original shortcut.
    shell.shortcut("Ctrl+Alt+Shift+F23")?;
    let original = shell.hotkey;
    let reserved = Shortcut::parse("Ctrl+Alt+Shift+F24")?;
    unsafe {
        check(RegisterHotKey(
            null_mut(),
            99,
            reserved.modifiers,
            reserved.key,
        ))?;
        let conflict = shell.shortcut("Ctrl+Alt+Shift+F24");
        UnregisterHotKey(null_mut(), 99);
        assert!(conflict.is_err());
    }
    assert_eq!(shell.hotkey, original);
    shell.shortcut("Ctrl+Alt+Shift+F24")?;
    assert_eq!(shell.hotkey.unwrap().1, reserved);
    Ok(())
}
