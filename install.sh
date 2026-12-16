#!/bin/sh
# Build Do It and install it for your user (no sudo needed for this part).
set -e
cd "$(dirname "$0")"
# Rust's usual home, in case this runs from Do It's own updater rather than a terminal.
PATH="$HOME/.cargo/bin:$PATH"

echo "Building Do It (the first build takes a few minutes)..."
(cd src-tauri && cargo build --release)

BIN="$HOME/.local/bin"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}/io.github.triqstr.doit"
APPS="$HOME/.local/share/applications"
ICONS="$HOME/.local/share/icons/hicolor"
mkdir -p "$BIN" "$APPS" "$ICONS/32x32/apps" "$ICONS/128x128/apps" "$ICONS/512x512/apps"

# Remember this folder, so Do It can update itself from it.
mkdir -p "$DATA"
pwd > "$DATA/source-dir"

# Stop a running copy so the new one can replace it.
pkill -x do-it 2>/dev/null || true
sleep 1

cp src-tauri/target/release/do-it "$BIN/do-it"
cp src-tauri/icons/32x32.png   "$ICONS/32x32/apps/do-it.png"
cp src-tauri/icons/128x128.png "$ICONS/128x128/apps/do-it.png"
cp src-tauri/icons/icon.png    "$ICONS/512x512/apps/do-it.png"
gtk-update-icon-cache -q "$ICONS" 2>/dev/null || true

cat > "$APPS/do-it.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Do It
Comment=A journal-style to-do list that lives in your tray
Exec="$BIN/do-it"
Icon=do-it
Terminal=false
Categories=Utility;
DESKTOP
update-desktop-database -q "$APPS" 2>/dev/null || true

echo "Installed. Starting Do It..."
nohup "$BIN/do-it" >/dev/null 2>&1 &
echo "Done. Do It is in your tray and in your applications menu under Accessories/Utility."
