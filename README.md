# msi-monitor-ctrl

This program allows you to switch KVM and input for MSI monitors without Gaming Intelligence.
This is useful for switching to Linux or OSX where Gaming Intelligence is not supported.

## Desktop launcher

On macOS or Linux, build and package the release executable from the repository root.

```sh
cargo build --release --locked
sh scripts/package-desktop.sh target/release/msi-monitor-ctrl
```

- **macOS** creates `target/MSI Monitor Ctrl.app` with the app icon. Put your Lua script at `~/Library/Application Support/msi-monitor-ctrl/config.lua`, then open the bundle in Finder. You can move the bundle to Applications.
- **Linux** installs MSI Monitor Ctrl and its icon in your app menu. Put your Lua script at `${XDG_CONFIG_HOME:-$HOME/.config}/msi-monitor-ctrl/config.lua`, then launch it from the menu. The executable, desktop entry, and icon are installed under `${XDG_DATA_HOME:-$HOME/.local/share}`.

Both launchers use the directory containing `config.lua` as the working directory.

## Mouse bindings

Use `register_mouse_hotkey("ctrl+shift+MouseBack", callback)` in Lua and call
`main_loop()` as you would for a keyboard shortcut. See the [hotkey example](lua_examples/hotkey.lua).
Supported buttons are `MouseLeft`, `MouseMiddle`, `MouseRight`, `MouseBack`, and `MouseForward`.
Optional modifiers are `ctrl`, `shift`, `alt` (`option`), and `super` (`cmd` or `win`).
Bindings match the exact modifiers held at press time, run on release, and pass the click through to
the focused app. The listener starts when you register the first binding.

Mouse bindings support Windows, macOS with Input Monitoring permission, and Linux on X11 with XInput2.

## Why use nusb and rusb?

I attempted to use nusb but it required to install WinUSB on windows which prevents MSI's "Gaming Intelligence" app from working anymore. I only use nusb for USB hotplug and rusb for actually writing to the monitor.

## Linux dependencies

On Linux display-info requires to install `libxcb`、`libxrandr`.
