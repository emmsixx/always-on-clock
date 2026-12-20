# Always On Clock

Pin a customizable clock above your work. Clicks pass through the pinned clock to the window underneath. Windows uses Rust, GPUI and Win32. The macOS and Linux apps use Tauri and React.

> This started as a quick prototype I made a while back. Finally got around to finishing it up and adding all the features I originally wanted. It's not perfect, but figured I'd open source it in case anyone else finds it useful.

## Features

- **Always-on-Top Mode** - Pin the clock to stay above other windows
- **Low-power Windows overlay** - Updates at the next minute or second and stops the clock timer when both the clock and its preview are hidden
- **Transparent Overlay** - Click-through when pinned, allowing interaction with windows behind
- **Time Format Options** - Switch between 12-hour and 24-hour formats
- **Seconds Display** - Toggle seconds visibility
- **Date Display** - Optional date with multiple format options
- **Customizable Appearance**
  - Multiple theme presets (Dark, Light, Neon, Minimal)
  - Custom text and background colors
  - Adjustable font size
  - Opacity controls for text and background
- **Window Position Memory** - Remembers position and size between sessions
- **System Tray Integration** - Access controls from the system tray when pinned
- **Global Keyboard Shortcut** - Toggle visibility with a hotkey (default: `Ctrl+Shift+C`)
- **Launch on Startup** - Option to start automatically with your system

## Installation

Download the Windows x64 setup executable or MSI installer from [Releases](https://github.com/emmsixx/always-on-clock/releases).

Automated builds and releases for macOS and Linux are paused. You can still [build from source](#macos-and-linux-development).

### Windows development

For the x64 Windows 10/11 app, install [Rust stable](https://rustup.rs/) with the MSVC toolchain and the Visual Studio **Desktop development with C++** workload, including a Windows SDK with `fxc.exe`. GPUI uses Direct3D 11 for the interactive windows.

From the repository root in PowerShell, run

```powershell
cd windows
cargo run --locked --release
```

The standalone executable is `windows\target\release\always-on-clock.exe`. Run `cargo test --locked` from `windows` to check time formatting, saved settings, placement, DirectWrite rendering and the native overlay. If GPUI cannot find the shader compiler, set `GPUI_FXC_PATH` to the full path of the SDK's x64 `fxc.exe`.

Windows builds and runs without Node.js, pnpm or WebView2. The native Tauri CLI only packages the compiled GPUI executable. To create MSI and NSIS installers, run these commands from `windows` in PowerShell.

```powershell
cargo install tauri-cli --version 2.9.6 --locked  # One-time setup
cargo build --release --locked
cargo tauri bundle --ci
```

Find both installers in `windows\target\release\bundle`. The executable and installers share the version in `windows/Cargo.toml`. For tagged releases, the [Windows workflow](.github/workflows/windows.yml) sets this version from the tag.

### macOS and Linux development

- [Node.js](https://nodejs.org/) (v18 or later)
- [pnpm](https://pnpm.io/) package manager
- [Rust](https://rustup.rs/) (latest stable)

1. Clone the repository:
   ```bash
   git clone https://github.com/emmsixx/always-on-clock.git
   cd always-on-clock
   ```

2. Install dependencies:
   ```bash
   pnpm install
   ```

3. Run in development mode:
   ```bash
   pnpm tauri dev
   ```

4. Build for production:
   ```bash
   pnpm tauri build
   ```

## Usage

- Drag the clock or its title bar to move it. Drag the edges to resize it.
- Open the gear for a live preview of formatting, colors, opacity and size.
- Choose **Pin** to hide the controls and let clicks pass through. Use the tray icon to open Settings, unpin or quit.
- Press `Ctrl+Shift+C` to show or hide the clock. Change the shortcut in **Behavior**.

On Windows, the pinned state and position survive a restart. The app reads existing preferences from `%APPDATA%\com.emmsixx.always-on-clock\settings.json`. Changes appear immediately and are saved after a short pause. The tray icon remains available when the clock is hidden.

The Windows overlay uses a topmost layered window. With the settings window closed, pinning releases GPUI's graphics session and redraws the clock from cached text and background pixels. Like other desktop windows, the overlay may be covered by exclusive fullscreen games or another topmost window.

## License

This project is licensed under the GPL-3.0 License - see the [LICENSE](LICENSE) file for details.
