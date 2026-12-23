# Do It

A to-do list for things that need doing but have no date or time. It looks like a journal page, sits in your system tray, and reminds you once a week to check it.

Built in Rust with [Tauri](https://tauri.app), for Linux. Tested on XFCE, and it uses the standard Linux desktop pieces, so it also works on GNOME, KDE, Cinnamon, MATE and others.

![Do It](screenshot.png)

- **To Do and Done pages.** Tick something off and it moves to Done, with an Undo. From Done you can put it back or clear it out.
- **Notes, categories and priority** (High, Normal, Low) on every item. Filter by category, and sort by priority, category, newest, oldest or A to Z.
- **Search** across titles, notes and categories. Press `/` to jump to it, and `Ctrl+N` adds a new item.
- **Reminder**: "Check your Do It list" every Monday at 10 AM. In Settings you can make it every day instead, and change the day and time. If the computer was off or Do It wasn't running, you get it the next time Do It starts. Click the notification to open your list.
- **Shows what is left.** The top of the tray menu says how many things are still to do.
- **Lives in the tray, lightly.** Closing the window keeps Do It running in the tray at about 40 MB; the window and its web engine are only loaded while it is open. Use the tray menu to open it or quit.
- **Starts when you log in** (you can turn this off in Settings).
- **Updates in one click.** Do It tells you when there's a new version and can update itself.
- **Your own text colors** for menus and buttons, and for what you type, with a color picker (Settings > Look).
- **Matches your desktop theme**, using its own colors, or pick Do It's light or dark paper look (Settings > Look).
- **On your Android phone too.** The Do It phone app keeps the same list, shared with your PC by [Syncthing](https://syncthing.net). See below.
- **Choose where your list lives** in Settings > Share with your phone (type the folder or use **Browse…**). If that folder is moved, Do It says so instead of starting an empty list.
- Your list is a plain file: `~/.local/share/io.github.triqstr.doit/list.json` (or in your Syncthing folder once you share it), with a backup copy from just before the last change in `list.backup.json`.

## Download

The easiest way: get the newest **Do It for Linux** from the [Releases page](https://github.com/Triqstr/Do-It/releases).

- **Debian, Ubuntu, Mint, SparkyLinux:** download the `.deb` and open it to install, or run `sudo apt install ./Do-It-*.deb`.
- **Any other Linux:** download the `.AppImage`, make it executable (`chmod +x Do-It-*.AppImage`) and run it.

Do It tells you when there's a new version. Click **Update now** and it opens the download page for it.

## Build and install it yourself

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

## Do It on your Android phone

The phone app shows the same list as the PC. The two don't talk to each other directly: Syncthing keeps one file, `list.json`, the same on both. Change the list on either and the other shows it within a few seconds of Syncthing syncing. If you change it on both while they can't reach each other, Do It puts both sets of changes together the next time they sync, so nothing is lost.

**1. Install Syncthing** on the PC (`sudo apt install syncthing`, then start it from your applications menu) and on the phone (*Syncthing-Fork* from F-Droid or Google Play). Connect the two by adding each as a device in the other, as Syncthing's own guide explains.

**2. Install Do It on the phone.** On the phone, open the [Releases page](../../releases), tap the newest *Do It for Android*, and tap the `Do-It-….apk` file to download it. Open it, and allow your browser to install apps if Android asks. (Android may warn that the app is from an unknown developer: it's this one.)

**3. Open Do It on the phone** and let it manage files when it asks. It keeps your list in a folder called **Do It** on the phone's storage.

**4. Share that folder.** In Syncthing on the phone, add a folder: pick the **Do It** folder on the phone's storage, and tick your PC under *Sharing*. On the PC, accept the folder when Syncthing offers it and save it as, for example, `~/Sync/Do It`.

**5. Point Do It on the PC at it.** Open Do It on the PC, go to *Settings > Share with your phone*, type the same folder (`~/Sync/Do It`) and click **Use this folder**. Your PC list moves into that folder and is combined with anything you already added on the phone.

To stop sharing, click **Stop sharing** in the same place: the list moves back to Do It's own folder on the PC.

The weekly reminder stays on the PC. The phone app is built on GitHub from the `mobile` folder each time it changes (see `.github/workflows/android.yml`); it is signed with a private key kept in GitHub's encrypted secrets, so a newer version installs over the old one and keeps your list.

**If you installed version 1.3.0:** its signing key was public, so it has been replaced. Android won't install newer versions over 1.3.0. Make sure your list has synced to your PC, uninstall Do It from the phone, then install the newest version. You only need to do this once.

## If something doesn't show up

- **No tray icon on XFCE:** right-click the panel, choose *Panel > Add New Items*, and add **Status Tray Plugin** (older XFCE versions call it **Notification Area**).
- **No tray icon on GNOME:** GNOME hides tray icons by default. Install the *AppIndicator and KStatusNotifierItem Support* extension (on Debian and Ubuntu: `sudo apt install gnome-shell-extension-appindicator`, then log out and back in).
- **No password window when updating:** the password window comes from your desktop's polkit agent, which XFCE, GNOME, KDE, Cinnamon and MATE all normally run. On a minimal setup, install one (for example `sudo apt install mate-polkit` or `lxpolkit`), or update from a terminal with `cd Do-It && git pull && ./install.sh`.
- **No notification:** check that a notification service is running. On XFCE it's `xfce4-notifyd`. In Do It, *Settings > Show it now* sends a test.

## Project status

Do It is **alpha**. I use it every day, but nobody else has tried it yet. The version number is already above 1.0, but that does not mean the app is stable.

Goals before calling it stable:

- Other people have used it on their own computers and phones without serious problems.
- The automated tests run before every release.
- Sharing the list between PC and phone has been used for a long time without losing anything.

**Back up your list:** Do It keeps only one backup, from just before the last change. Now and then, copy `list.json` to another disk. It is in `~/.local/share/io.github.triqstr.doit/`, or in your Syncthing folder if you share the list with your phone.

**Report bugs:** open an issue at https://github.com/Triqstr/Do-It/issues. Say which version you have, what you did and what happened. Issues are public, so leave out anything private from your list.

## Support Do It

Do It is free. If it is useful to you, you can support it on [Ko-fi](https://ko-fi.com/futureflow). There is also a **♥ Donate** button at the top of the app, on the PC and on Android.

## How this was made

I am not a programmer by background. The code was written with the help of an AI assistant (Claude, by Anthropic). I direct the design and test the app. Bug reports and code reviews are welcome.

## How it's built

- `src-tauri/src/main.rs`: the tray icon, saving the list, settings, the weekly reminder and starting at login.
- `ui/index.html`: the window (the list, the Done page, search and settings).
- `src-tauri/src/listfile.rs`: reading and saving the list, and putting the phone's and the PC's changes together. The phone app uses it too.
- `mobile/`: the Android app. It uses the same `ui/index.html`.

For quick changes to the window, run `cargo run` in `src-tauri`.
