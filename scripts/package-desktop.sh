#!/bin/sh
set -eu

if [ "$#" -ne 1 ] || [ ! -f "$1" ] || [ ! -x "$1" ]; then
  printf 'Usage: sh %s <built msi-monitor-ctrl executable>\n' "$0" >&2
  exit 1
fi

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)

desktop_arg() {
  # Escape both the desktop value and the quoted Exec argument.
  printf '"%s"' "$(printf '%s' "$1" | sed 's/\\/\\\\\\\\/g; s/["$`]/\\\\&/g; s/%/%%/g')"
}

case "$(uname -s)" in
  Darwin)
    app="$root/target/MSI Monitor Ctrl.app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    install -m 755 "$1" "$app/Contents/MacOS/msi-monitor-ctrl"
    install -m 644 "$root/assets/msi-monitor-ctrl.icns" "$app/Contents/Resources/msi-monitor-ctrl.icns"
    cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>com.kdar.msi-monitor-ctrl</string>
  <key>CFBundleName</key><string>MSI Monitor Ctrl</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleExecutable</key><string>msi-monitor-ctrl</string>
  <key>CFBundleIconFile</key><string>msi-monitor-ctrl.icns</string>
</dict>
</plist>
PLIST
    printf 'Created %s\n' "$app"
    ;;
  Linux)
    data_dir=${XDG_DATA_HOME:-"$HOME/.local/share"}
    config_dir=${XDG_CONFIG_HOME:-"$HOME/.config"}/msi-monitor-ctrl
    binary="$data_dir/msi-monitor-ctrl/msi-monitor-ctrl"
    icons="$data_dir/icons/hicolor/256x256/apps"
    entry="$data_dir/applications/msi-monitor-ctrl.desktop"
    mkdir -p "$(dirname "$binary")" "$icons" "$(dirname "$entry")"
    install -m 755 "$1" "$binary"
    install -m 644 "$root/assets/msi-monitor-ctrl.png" "$icons/msi-monitor-ctrl.png"
    cat > "$entry" <<DESKTOP
[Desktop Entry]
Type=Application
Name=MSI Monitor Ctrl
Comment=Switch inputs and KVM on MSI monitors
Exec=$(desktop_arg "$binary") --cwd $(desktop_arg "$config_dir") --cmd config.lua
Icon=msi-monitor-ctrl
Terminal=false
Categories=Utility;
DESKTOP
    printf 'Installed %s\n' "$entry"
    ;;
  *)
    printf 'Desktop packaging is available on macOS and Linux.\n' >&2
    exit 1
    ;;
esac
