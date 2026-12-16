#!/bin/sh
# Build Do It and install it. Building is done as you; copying it into the
# system folders asks for your password, like any other Linux app.
set -e
cd "$(dirname "$0")"
HERE="$(pwd)"
# Rust's usual home, in case this runs from Do It's own updater rather than a terminal.
PATH="$HOME/.cargo/bin:$PATH"

echo "Building Do It (the first build takes a few minutes)..."
(cd src-tauri && cargo build --release)

# Remember this folder, so Do It can update itself from it.
DATA="${XDG_DATA_HOME:-$HOME/.local/share}/io.github.triqstr.doit"
mkdir -p "$DATA"
echo "$HERE" > "$DATA/source-dir"

echo "Asking for your password to install Do It..."
if [ "$(id -u)" = 0 ]; then
  sh "$HERE/install-files.sh" "$HERE"
elif [ -t 0 ] && command -v sudo >/dev/null; then
  # Run from a terminal: ask there.
  sudo sh "$HERE/install-files.sh" "$HERE"
elif command -v pkexec >/dev/null; then
  # Run from Do It's updater: the desktop's password window.
  if ! pkexec /bin/sh "$HERE/install-files.sh" "$HERE"; then
    echo "Not installed: the password was cancelled or not accepted." >&2
    exit 1
  fi
else
  echo "Couldn't ask for your password: neither pkexec nor sudo is available." >&2
  exit 1
fi

# Tidy away a per-user copy from older versions of install.sh.
rm -f "$HOME/.local/bin/do-it" "$HOME/.local/share/applications/do-it.desktop" \
      "$HOME/.local/share/icons/hicolor/32x32/apps/do-it.png" \
      "$HOME/.local/share/icons/hicolor/128x128/apps/do-it.png" \
      "$HOME/.local/share/icons/hicolor/512x512/apps/do-it.png"

# Swap the running copy for the new one.
pkill -x do-it 2>/dev/null || true
sleep 1
echo "Installed. Starting Do It..."
nohup /usr/local/bin/do-it >/dev/null 2>&1 &
echo "Done. Do It is in your tray and in your applications menu under Accessories/Utility."
