#!/bin/sh
# Copies a built Do It into the system folders. install.sh runs this with
# the password prompt (pkexec), or with sudo in a terminal.
set -e
SRC="$1"
[ -x "$SRC/src-tauri/target/release/do-it" ] || { echo "No built Do It in $SRC" >&2; exit 1; }
PREFIX=/usr/local

install -Dm755 "$SRC/src-tauri/target/release/do-it" "$PREFIX/bin/do-it"
install -Dm644 "$SRC/src-tauri/icons/32x32.png"   "$PREFIX/share/icons/hicolor/32x32/apps/do-it.png"
install -Dm644 "$SRC/src-tauri/icons/128x128.png" "$PREFIX/share/icons/hicolor/128x128/apps/do-it.png"
install -Dm644 "$SRC/src-tauri/icons/icon.png"    "$PREFIX/share/icons/hicolor/512x512/apps/do-it.png"
mkdir -p "$PREFIX/share/applications"
cat > "$PREFIX/share/applications/do-it.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Do It
Comment=A journal-style to-do list that lives in your tray
Exec=$PREFIX/bin/do-it
Icon=do-it
Terminal=false
Categories=Utility;
DESKTOP
gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" 2>/dev/null || true
update-desktop-database -q "$PREFIX/share/applications" 2>/dev/null || true
