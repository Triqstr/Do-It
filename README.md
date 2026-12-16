# Do It

A to-do list for things that need doing but have no date or time. It looks like a journal page, sits in your system tray, and reminds you once a week to check it.

Built in Rust with [Tauri](https://tauri.app), for Linux. Tested on XFCE, and it uses the standard Linux desktop pieces, so it also works on GNOME, KDE, Cinnamon, MATE and others.

![Do It](screenshot.png)

- **To Do and Done pages.** Tick something off and it moves to Done, with an Undo. From Done you can put it back or clear it out.
- **Notes, categories and priority** (High, Normal, Low) on every item. Filter by category, and sort by priority, category, newest, oldest or A to Z.
- **Search** across titles, notes and categories. Press `/` to jump to it, and `Ctrl+N` adds a new item.
- **Weekly reminder**: "Check your Do It list" every Monday at 10 AM. You can change the day and time in Settings. If the computer was off or Do It wasn't running, you get it the next time Do It starts. Click the notification to open your list.
- **Shows what is left.** The top of the tray menu says how many things are still to do.
- **Lives in the tray, lightly.** Closing the window keeps Do It running in the tray at about 40 MB; the window and its web engine are only loaded while it is open. Use the tray menu to open it or quit.
- **Starts when you log in** (you can turn this off in Settings).
- **Updates in one click.** Do It tells you when there's a new version and can update itself.
- **Light and dark mode**, the same paper look as My Calendar.
- Your list is a plain file: `~/.local/share/io.github.triqstr.doit/list.json`, with a backup copy from just before the last change in `list.backup.json`.

## Install

**1. Install the build tools Tauri needs** (one time). On SparkyLinux, Debian, Ubuntu or Mint:

```sh
sudo apt update
sudo apt install build-essential pkg-config libssl-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev
```

On Fedora: `sudo dnf install webkit2gtk4.1-devel libappindicator-gtk3-devel librsvg2-devel libxdo-devel openssl-devel` and the "C Development Tools and Libraries" group.
On Arch: `sudo pacman -S --needed webkit2gtk-4.1 libappindicator-gtk3 librsvg xdotool openssl base-devel`.

You also need Rust. If you don't have it: https://rustup.rs

**2. Get Do It and install it:**

```sh
git clone https://github.com/Triqstr/Do-It.git
cd Do-It
./install.sh
```

The first build takes a few minutes. Then it asks for your password and installs Do It in `/usr/local/bin`, adds it to your applications menu, and starts it.

**To update later:** open Do It, go to *Settings > Updates* (or *Check for updates…* in the tray menu) and click **Update now**. Do It downloads the new version and builds it, then your desktop asks for your password to install it, and Do It restarts. It also looks for a new version once a day and sends you a notification when there is one. You can also update by hand with `cd Do-It && git pull && ./install.sh`. Either way, your list is kept.

Keep the `Do-It` folder you cloned: updates are built from it.

**To remove it:** `./uninstall.sh`. Your list is kept unless you run `./uninstall.sh --delete-list`.

## If something doesn't show up

- **No tray icon on XFCE:** right-click the panel, choose *Panel > Add New Items*, and add **Status Tray Plugin** (older XFCE versions call it **Notification Area**).
- **No tray icon on GNOME:** GNOME hides tray icons by default. Install the *AppIndicator and KStatusNotifierItem Support* extension (on Debian and Ubuntu: `sudo apt install gnome-shell-extension-appindicator`, then log out and back in).
- **No password window when updating:** the password window comes from your desktop's polkit agent, which XFCE, GNOME, KDE, Cinnamon and MATE all normally run. On a minimal setup, install one (for example `sudo apt install mate-polkit` or `lxpolkit`), or update from a terminal with `cd Do-It && git pull && ./install.sh`.
- **No notification:** check that a notification service is running. On XFCE it's `xfce4-notifyd`. In Do It, *Settings > Show it now* sends a test.

## How it's built

- `src-tauri/src/main.rs`: the tray icon, saving the list, settings, the weekly reminder and starting at login.
- `ui/index.html`: the window (the list, the Done page, search and settings).

For quick changes to the window, run `cargo run` in `src-tauri`.
