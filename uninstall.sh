#!/bin/sh
# Remove Do It. Your list is kept unless you add --delete-list.
pkill -x do-it 2>/dev/null || true
echo "Asking for your password to remove Do It..."
sudo rm -f /usr/local/bin/do-it /usr/local/share/applications/do-it.desktop \
  /usr/local/share/icons/hicolor/32x32/apps/do-it.png \
  /usr/local/share/icons/hicolor/128x128/apps/do-it.png \
  /usr/local/share/icons/hicolor/512x512/apps/do-it.png
rm -f "$HOME/.local/bin/do-it" \
      "$HOME/.local/share/applications/do-it.desktop" \
      "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/do-it.desktop" \
      "$HOME/.local/share/icons/hicolor/32x32/apps/do-it.png" \
      "$HOME/.local/share/icons/hicolor/128x128/apps/do-it.png" \
      "$HOME/.local/share/icons/hicolor/512x512/apps/do-it.png"
if [ "$1" = "--delete-list" ]; then
  rm -rf "${XDG_DATA_HOME:-$HOME/.local/share}/io.github.triqstr.doit"
  echo "Do It and your list are removed."
else
  echo "Do It is removed. Your list is still in ~/.local/share/io.github.triqstr.doit"
fi
