# msi-monitor-ctrl

This program allows you to switch KVM and input for MSI monitors without Gaming Intelligence.
This is useful for switching to Linux or OSX where Gaming Intelligence is not supported.

![MSI Monitor Ctrl](assets/screenshot.png)

## Desktop launcher

On macOS or Linux, build and package the release executable from the repository root.

```sh
cargo build --release --locked
sh scripts/package-desktop.sh target/release/msi-monitor-ctrl
```

- **macOS** creates `target/MSI Monitor Ctrl.app` with the app icon. Put your Lua script at `~/Library/Application Support/msi-monitor-ctrl/config.lua`, then open the bundle in Finder. You can move the bundle to Applications.
- **Linux** installs MSI Monitor Ctrl and its icon in your app menu. Put your Lua script at `${XDG_CONFIG_HOME:-$HOME/.config}/msi-monitor-ctrl/config.lua`, then launch it from the menu. The executable, desktop entry, and icon are installed under `${XDG_DATA_HOME:-$HOME/.local/share}`.

Both launchers use the directory containing `config.lua` as the working directory.

## JavaScript scripts

Choose a `.js` script or a standalone `.mjs` module in the desktop script picker.
JavaScript runs directly in the app through QuickJS and can call the same monitor
and automation functions as Lua. Use `console.log()` or `print()` for script
output, and `console.error()` for errors. The [JavaScript examples](examples/javascript/)
mirror the [Lua examples](examples/lua/). Check the USB IDs and input/KVM positions
before running the monitor-switching examples.

To try a [logging-only hotkey](examples/javascript/log_hotkey.js) without the GUI,
use `msi-monitor-ctrl --cmd examples/javascript/log_hotkey.js`.
`main_loop()` keeps headless scripts running for callbacks. Press
**Ctrl+Alt+Shift+F11** to log a keypress.

### Running programs and stopping a script

Lua and JavaScript both provide `execute(program, args)` and `exit(code)`.
`execute` waits for the program and returns its numeric exit status, including
nonzero status codes. A launch failure raises an error. Pass arguments in a Lua
table or JavaScript array, or omit them. To use shell syntax, invoke a shell
explicitly. On Unix, termination by a signal returns 128 plus the signal number.

`exit()` defaults to code 0. Call it during startup or from a callback to stop
the script and release its hotkeys and timers. The desktop app stays open and
logs the code. Headless mode returns the code to the caller.

## Mouse bindings

Use `register_mouse_hotkey("ctrl+shift+MouseBack", callback)` in Lua or JavaScript
and call `main_loop()` as you would for a keyboard shortcut. See the
[Lua hotkey example](examples/lua/hotkey.lua) and [JavaScript hotkey example](examples/javascript/hotkey.js).
Supported buttons are `MouseLeft`, `MouseMiddle`, `MouseRight`, `MouseBack`, and `MouseForward`.
Optional modifiers are `ctrl`, `shift`, `alt` (`option`), and `super` (`cmd` or `win`).
Bindings match the exact modifiers held at press time, run on release, and pass the click through to
the focused app. The listener starts when you register the first binding.

Mouse bindings support Windows, macOS with Input Monitoring permission, and Linux on X11 with XInput2.

## Why use nusb and rusb?

I attempted to use nusb but it required to install WinUSB on windows which prevents MSI's "Gaming Intelligence" app from working anymore. I only use nusb for USB hotplug and rusb for actually writing to the monitor.

## Linux dependencies

On Linux display-info requires to install `libxcb`、`libxrandr`.
