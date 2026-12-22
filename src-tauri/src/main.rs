// Do It: a journal-style to-do list that lives in the system tray.
//
// The window (ui/index.html) owns the list itself and saves it here as JSON.
// This side owns the tray icon, the settings, the weekly reminder and
// starting at login.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod listfile;
mod update;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::Duration as StdDuration;

use chrono::{DateTime, Datelike, Duration, Local, LocalResult, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};

const SETTINGS_FILE: &str = "settings.json";
const AUTOSTART_FILE: &str = "do-it.desktop";

// ---------- settings ----------

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
struct Settings {
    /// Weekly reminder on or off.
    reminder_on: bool,
    /// Remind every day instead of once a week.
    reminder_daily: bool,
    /// Day of the weekly reminder, 0 = Monday ... 6 = Sunday.
    reminder_day: u32,
    /// Time of the weekly reminder, 24-hour clock.
    reminder_hour: u32,
    reminder_minute: u32,
    /// Start Do It (hidden, in the tray) when you log in.
    autostart: bool,
    /// Unix time of the last reminder shown. Used to catch up after the PC was off.
    last_reminded: i64,
    /// Look for a new version of Do It once a day.
    update_check_on: bool,
    last_update_check: i64,
    /// Newest version seen on GitHub, and the one we last sent a notification about.
    latest_known: String,
    notified_version: String,
    /// The version that ran last time, to say "Updated" after an update.
    last_version: String,
    /// The folder the list is kept in, if not Do It's own data folder.
    /// Set to a Syncthing folder to share the list with the phone.
    list_folder: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            reminder_on: true,
            reminder_daily: false,
            reminder_day: 0,
            reminder_hour: 10,
            reminder_minute: 0,
            autostart: true,
            last_reminded: 0,
            update_check_on: true,
            last_update_check: 0,
            latest_known: String::new(),
            notified_version: String::new(),
            last_version: String::new(),
            list_folder: String::new(),
        }
    }
}

struct AppState {
    dir: PathBuf,
    settings: Mutex<Settings>,
    /// Set while an update is downloading and building.
    updating: Mutex<bool>,
    /// The version we just updated to, shown once in the window.
    just_updated: Mutex<Option<String>>,
}

use listfile::write_atomic;

impl AppState {
    /// Where list.json is: the shared folder if one is set, otherwise the data folder.
    fn list_dir(&self) -> PathBuf {
        list_dir_of(&self.dir, &self.settings.lock().unwrap())
    }
}

fn list_dir_of(dir: &Path, s: &Settings) -> PathBuf {
    if s.list_folder.is_empty() {
        dir.to_path_buf()
    } else {
        PathBuf::from(&s.list_folder)
    }
}

/// Turns what was typed into a folder path, allowing ~ for the home folder.
fn folder_from(typed: &str) -> Result<PathBuf, String> {
    let typed = typed.trim();
    let path = if typed == "~" || typed.starts_with("~/") {
        let home = std::env::var_os("HOME").ok_or("Couldn't find your home folder.")?;
        PathBuf::from(home).join(typed.trim_start_matches('~').trim_start_matches('/'))
    } else {
        PathBuf::from(typed)
    };
    if !path.is_absolute() {
        return Err("Type the whole folder path, for example ~/Sync/Do It".into());
    }
    Ok(path)
}

fn save_settings(dir: &Path, s: &Settings) {
    if let Ok(text) = serde_json::to_string_pretty(s) {
        if let Err(e) = write_atomic(&dir.join(SETTINGS_FILE), &text) {
            eprintln!("Do It: could not save settings: {e}");
        }
    }
}

fn load_settings(dir: &Path) -> Settings {
    match fs::read_to_string(dir.join(SETTINGS_FILE)) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => {
            // First run: don't fire a reminder for a Monday that passed before Do It was installed.
            let s = Settings {
                last_reminded: Local::now().timestamp(),
                ..Settings::default()
            };
            save_settings(dir, &s);
            s
        }
    }
}

// ---------- starting at login (XDG autostart, works on XFCE, GNOME, KDE, Cinnamon, MATE...) ----------

fn autostart_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("autostart").join(AUTOSTART_FILE))
}

fn program_path() -> Option<PathBuf> {
    // An AppImage runs from a temporary folder; $APPIMAGE is the real file.
    if let Some(p) = std::env::var_os("APPIMAGE") {
        return Some(PathBuf::from(p));
    }
    std::env::current_exe().ok()
}

fn apply_autostart(on: bool) {
    let Some(path) = autostart_path() else { return };
    if on {
        let Some(exe) = program_path() else { return };
        let exe = exe.to_string_lossy().replace('"', "\\\"");
        let text = format!(
            "[Desktop Entry]\nType=Application\nName=Do It\nComment=Your Do It list, in the tray\n\
             Exec=\"{exe}\" --hidden\nIcon=do-it\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
        );
        if let Err(e) = write_atomic(&path, &text) {
            eprintln!("Do It: could not turn on start at login: {e}");
        }
    } else if path.exists() {
        let _ = fs::remove_file(path);
    }
}

// ---------- the weekly reminder ----------

impl Settings {
    /// None for every day, or the weekday of the weekly reminder.
    fn reminder_weekday(&self) -> Option<u32> {
        (!self.reminder_daily).then_some(self.reminder_day)
    }
    fn reminder_due(&self, now: DateTime<Local>) -> Option<DateTime<Local>> {
        last_due(now, self.reminder_weekday(), self.reminder_hour, self.reminder_minute)
    }
    fn next_reminder(&self, now: DateTime<Local>) -> Option<DateTime<Local>> {
        let step = if self.reminder_daily { 1 } else { 7 };
        self.reminder_due(now).map(|d| d + Duration::days(step))
    }
}

/// The most recent reminder time at or before `now`, on `day` of the week
/// (0 = Monday), or on any day when `day` is None.
fn last_due(now: DateTime<Local>, day: Option<u32>, hour: u32, minute: u32) -> Option<DateTime<Local>> {
    let (back, step) = match day {
        Some(day) => ((now.weekday().num_days_from_monday() + 7 - day % 7) % 7, 7),
        None => (0, 1),
    };
    let at = |date: NaiveDate| -> Option<DateTime<Local>> {
        let naive = date.and_hms_opt(hour.min(23), minute.min(59), 0)?;
        match Local.from_local_datetime(&naive) {
            LocalResult::Single(t) => Some(t),
            LocalResult::Ambiguous(t, _) => Some(t),
            // Clocks jumped forward over this time: use an hour later.
            LocalResult::None => Local.from_local_datetime(&(naive + Duration::hours(1))).earliest(),
        }
    };
    let date = now.date_naive() - Duration::days(back as i64);
    let due = at(date)?;
    if due <= now {
        Some(due)
    } else {
        at(date - Duration::days(step))
    }
}

fn open_count(dir: &Path) -> Option<usize> {
    listfile::open_count(dir)
}

/// Opens the window, building it if needed. The window is thrown away when
/// it is closed, so that Do It sitting in the tray doesn't keep the web
/// engine (and its memory) loaded.
fn show_window(app: &AppHandle) {
    show_page(app, "");
}

/// Opens the window on a page ("" for the list, "updates" for Settings > Updates).
fn show_page(app: &AppHandle, page: &str) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        if !page.is_empty() {
            let _ = w.emit("goto", page.to_string());
        }
        return;
    }
    let url = if page.is_empty() { "index.html".to_string() } else { format!("index.html#{page}") };
    let built = WebviewWindowBuilder::new(app, "main", WebviewUrl::App(url.into()))
        .title("Do It")
        .inner_size(820.0, 680.0)
        .min_inner_size(420.0, 400.0)
        .center()
        .focused(true)
        .build();
    if let Err(e) = built {
        eprintln!("Do It: could not open the window: {e}");
    }
}

fn notify(app: &AppHandle, dir: &Path) {
    let body = match open_count(dir) {
        Some(0) => "Your list is empty. Anything to add?".to_string(),
        Some(1) => "You have 1 thing on your list.".to_string(),
        Some(n) => format!("You have {n} things on your list."),
        None => "Time to look over what needs doing.".to_string(),
    };
    send_notification(app, "Check your Do It list", body, "");
}

fn send_notification(app: &AppHandle, summary: &str, body: String, page: &'static str) {
    let app = app.clone();
    let summary = summary.to_string();
    // Waiting for a click blocks, so it gets its own thread.
    thread::spawn(move || {
        let shown = notify_rust::Notification::new()
            .appname("Do It")
            .summary(&summary)
            .body(&body)
            .icon("do-it")
            // "default" is a click on the notification itself.
            .action("default", "Open Do It")
            .timeout(notify_rust::Timeout::Never)
            .show();
        match shown {
            Ok(handle) => handle.wait_for_action(|action| {
                if action == "default" {
                    show_page(&app, page);
                }
            }),
            Err(e) => eprintln!("Do It: could not show the notification: {e}"),
        }
    });
}

/// Clears away helper processes left over from the window before a restart.
fn reap_children() {
    loop {
        let mut status = 0;
        // SAFETY: waitpid with WNOHANG only collects children that have already exited.
        let pid = unsafe { libc::waitpid(-1, &mut status, libc::WNOHANG) };
        if pid <= 0 {
            break;
        }
    }
}

/// Once a day, quietly look for a new version and say so once per version.
fn daily_update_check(app: &AppHandle) {
    let state = app.state::<AppState>();
    let now = Local::now().timestamp();
    {
        let mut s = state.settings.lock().unwrap();
        if !s.update_check_on || now - s.last_update_check < 24 * 3600 {
            return;
        }
        s.last_update_check = now;
        save_settings(&state.dir, &s);
    }
    let Ok(info) = update::check(&state.dir) else { return };
    let tell = {
        let mut s = state.settings.lock().unwrap();
        s.latest_known = info.latest.clone();
        let tell = info.available && s.notified_version != info.latest;
        if tell {
            s.notified_version = info.latest.clone();
        }
        save_settings(&state.dir, &s);
        tell
    };
    if tell {
        let _ = app.emit("update-found", info.clone());
        send_notification(
            app,
            &format!("Do It {} is ready", info.latest),
            "Click to see what's new and update.".into(),
            "updates",
        );
    }
}

fn reminder_loop(app: AppHandle) {
    // Give the desktop a minute to settle after login before going online.
    let started = Local::now().timestamp();
    loop {
        reap_children();
        if Local::now().timestamp() - started > 60 {
            daily_update_check(&app);
        }
        let state = app.state::<AppState>();
        let fire = {
            let mut s = state.settings.lock().unwrap();
            let now = Local::now();
            let due = s.reminder_due(now);
            match due {
                Some(due) if s.reminder_on && s.last_reminded < due.timestamp() => {
                    s.last_reminded = now.timestamp();
                    save_settings(&state.dir, &s);
                    true
                }
                _ => false,
            }
        };
        if fire {
            notify(&app, &state.list_dir());
        }
        // Keep the tray count right when Syncthing brings in changes from the
        // phone, and tidy away any conflict copies it left.
        let list_dir = state.list_dir();
        if listfile::has_conflicts(&list_dir) {
            let _ = listfile::read(&list_dir, &state.dir);
        }
        show_count(&app, open_count(&list_dir));
        thread::sleep(StdDuration::from_secs(30));
    }
}

// ---------- commands the window calls ----------

/// The list's folder, refusing one that has gone (moved or renamed): writing
/// there would quietly start a second, empty list in the old place.
fn checked_list_dir(state: &AppState) -> Result<PathBuf, String> {
    let dir = state.list_dir();
    if dir != state.dir && !dir.is_dir() {
        return Err(format!(
            "Your list folder {} isn't there any more. If you moved it, go to Settings > Share with your phone and use Browse… to choose where it is now.",
            dir.display()
        ));
    }
    Ok(dir)
}

#[tauri::command]
fn load_list(state: State<AppState>) -> Result<String, String> {
    listfile::read(&checked_list_dir(&state)?, &state.dir)
}

#[tauri::command]
fn save_list(app: AppHandle, state: State<AppState>, json: String) -> Result<listfile::Saved, String> {
    let dir = checked_list_dir(&state)?;
    let saved = listfile::write(&dir, &state.dir, &json)?;
    show_count(&app, open_count(&dir));
    Ok(saved)
}

/// Moves the list to another folder (a Syncthing folder, to share it with
/// the phone), or back to the data folder when `folder` is empty.
#[tauri::command]
fn set_list_folder(app: AppHandle, state: State<AppState>, folder: String) -> Result<SettingsView, String> {
    let to = if folder.trim().is_empty() { state.dir.clone() } else { folder_from(&folder)? };
    let from = state.list_dir();
    listfile::move_to(&from, &to, &state.dir)?;
    let mut s = state.settings.lock().unwrap();
    s.list_folder = if to == state.dir { String::new() } else { to.to_string_lossy().into_owned() };
    save_settings(&state.dir, &s);
    let v = view(&state, &s);
    drop(s);
    show_count(&app, open_count(&to));
    Ok(v)
}

/// The top line of the tray menu, kept up to date with how much is left to do.
struct CountItem(MenuItem<tauri::Wry>);

fn count_text(n: Option<usize>) -> String {
    match n {
        Some(0) | None => "Nothing to do".into(),
        Some(1) => "1 thing to do".into(),
        Some(n) => format!("{n} things to do"),
    }
}

/// Shows the count in the tray menu, and in the icon's tooltip on desktops
/// that have tooltips for tray icons.
fn show_count(app: &AppHandle, n: Option<usize>) {
    let text = count_text(n);
    if let Some(item) = app.try_state::<CountItem>() {
        let _ = item.0.set_text(&text);
    }
    if let Some(tray) = app.tray_by_id("do-it") {
        let _ = tray.set_tooltip(Some(format!("Do It: {}", text.to_lowercase())));
    }
}

#[derive(Serialize)]
struct SettingsView {
    #[serde(flatten)]
    settings: Settings,
    data_folder: String,
    /// Where list.json is now.
    list_dir: String,
    next_reminder: String,
}

fn view(state: &AppState, s: &Settings) -> SettingsView {
    let next = s
        .next_reminder(Local::now())
        .map(|d| d.format("%A %-d %B at %-I:%M %p").to_string())
        .unwrap_or_default();
    SettingsView {
        settings: s.clone(),
        data_folder: state.dir.to_string_lossy().into_owned(),
        list_dir: list_dir_of(&state.dir, s).to_string_lossy().into_owned(),
        next_reminder: if s.reminder_on { next } else { String::new() },
    }
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> SettingsView {
    let s = state.settings.lock().unwrap().clone();
    view(&state, &s)
}

#[derive(Deserialize)]
struct SettingsChange {
    reminder_on: bool,
    #[serde(default)]
    reminder_daily: bool,
    reminder_day: u32,
    reminder_hour: u32,
    reminder_minute: u32,
    autostart: bool,
}

#[tauri::command]
fn set_settings(state: State<AppState>, change: SettingsChange) -> SettingsView {
    let mut s = state.settings.lock().unwrap();
    let schedule_changed = s.reminder_day != change.reminder_day
        || s.reminder_daily != change.reminder_daily
        || s.reminder_hour != change.reminder_hour
        || s.reminder_minute != change.reminder_minute
        || (!s.reminder_on && change.reminder_on);
    s.reminder_on = change.reminder_on;
    s.reminder_daily = change.reminder_daily;
    s.reminder_day = change.reminder_day % 7;
    s.reminder_hour = change.reminder_hour.min(23);
    s.reminder_minute = change.reminder_minute.min(59);
    if schedule_changed {
        // A new time counts from now, so changing it never fires a reminder straight away.
        s.last_reminded = Local::now().timestamp();
    }
    if s.autostart != change.autostart {
        s.autostart = change.autostart;
        apply_autostart(s.autostart);
    }
    save_settings(&state.dir, &s);
    view(&state, &s)
}

#[derive(Serialize)]
struct UpdateStatus {
    current: String,
    latest_known: String,
    available: bool,
    just_updated: Option<String>,
    updating: bool,
    check_on: bool,
}

#[tauri::command]
fn get_update_status(state: State<AppState>) -> UpdateStatus {
    let s = state.settings.lock().unwrap();
    UpdateStatus {
        current: update::CURRENT.into(),
        latest_known: s.latest_known.clone(),
        available: update::newer(&s.latest_known, update::CURRENT),
        just_updated: state.just_updated.lock().unwrap().take(),
        updating: *state.updating.lock().unwrap(),
        check_on: s.update_check_on,
    }
}

#[tauri::command]
async fn check_for_update(app: AppHandle) -> Result<update::UpdateInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let info = update::check(&state.dir)?;
        let mut s = state.settings.lock().unwrap();
        s.latest_known = info.latest.clone();
        s.last_update_check = Local::now().timestamp();
        save_settings(&state.dir, &s);
        Ok(info)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn start_update(app: AppHandle, state: State<AppState>) -> Result<String, String> {
    if update::is_packaged(&state.dir) {
        // Installed from a download: open the download page for the new version.
        let latest = state.settings.lock().unwrap().latest_known.clone();
        let page = update::release_page(&latest);
        std::process::Command::new("xdg-open")
            .arg(&page)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("Couldn't open your web browser: {e}. The download page is {page}"))?;
        return Ok("browser".into());
    }
    {
        let mut busy = state.updating.lock().unwrap();
        if *busy {
            return Err("An update is already running.".into());
        }
        *busy = true;
    }
    thread::spawn(move || {
        let state = app.state::<AppState>();
        if let Err(e) = update::run(&app, &state.dir) {
            *state.updating.lock().unwrap() = false;
            let _ = app.emit("update-failed", e);
        }
    });
    Ok("building".into())
}

#[tauri::command]
fn set_update_check(state: State<AppState>, on: bool) {
    let mut s = state.settings.lock().unwrap();
    s.update_check_on = on;
    save_settings(&state.dir, &s);
}

/// The desktop theme's colors, for "Match my desktop theme", as #rrggbb.
/// GTK themes (XFCE, GNOME, MATE, Cinnamon...) name their colors the same way.
#[tauri::command]
fn system_colors(window: tauri::WebviewWindow) -> std::collections::HashMap<String, String> {
    use gtk::prelude::*;
    let mut out = std::collections::HashMap::new();
    let Ok(gtk_window) = window.gtk_window() else { return out };
    let ctx = gtk_window.style_context();
    for name in [
        "theme_bg_color",
        "theme_fg_color",
        "theme_base_color",
        "theme_text_color",
        "theme_selected_bg_color",
        "theme_selected_fg_color",
        "borders",
    ] {
        if let Some(c) = ctx.lookup_color(name) {
            let ch = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            out.insert(name.to_string(), format!("#{:02x}{:02x}{:02x}", ch(c.red()), ch(c.green()), ch(c.blue())));
        }
    }
    if let Some(settings) = gtk::Settings::default() {
        if settings.is_gtk_application_prefer_dark_theme() {
            out.insert("prefer_dark".into(), "1".into());
        }
    }
    out
}

const DONATE_URL: &str = "https://ko-fi.com/futureflow";

/// Opens the donation page in the default web browser.
#[tauri::command]
fn open_donate() -> Result<(), String> {
    std::process::Command::new("xdg-open")
        .arg(DONATE_URL)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Couldn't open your web browser: {e}. The page is {DONATE_URL}"))
}

#[tauri::command]
fn test_reminder(app: AppHandle, state: State<AppState>) {
    notify(&app, &state.list_dir());
}

/// Once the window is closed, start Do It over, hidden in the tray. The web
/// engine never gives all its memory back after the window is gone, so a
/// fresh start brings Do It back down to its small tray-only size.
fn restart_small(app: AppHandle) {
    use std::os::unix::process::CommandExt;
    // Give any last save from the window a moment to finish.
    thread::sleep(StdDuration::from_millis(600));
    if let Some(state) = app.try_state::<AppState>() {
        if *state.updating.lock().unwrap() {
            return; // the update restarts Do It itself
        }
    }
    let Some(exe) = program_path() else { return };
    if !exe.exists() {
        return; // replaced by an update while running; just stay as we are
    }
    let err = std::process::Command::new(&exe).arg("--hidden").exec();
    eprintln!("Do It: could not restart small, staying as is: {err}");
}

// ---------- start-up ----------

fn main() {
    let start_hidden = std::env::args().any(|a| a == "--hidden");

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // Started again while already running: just show the window.
            show_window(app);
        }))
        .invoke_handler(tauri::generate_handler![
            load_list,
            save_list,
            set_list_folder,
            get_settings,
            set_settings,
            test_reminder,
            open_donate,
            system_colors,
            get_update_status,
            check_for_update,
            start_update,
            set_update_check
        ])
        .setup(move |app| {
            let dir = app.path().app_data_dir()?;
            fs::create_dir_all(&dir)?;
            let mut settings = load_settings(&dir);
            let just_updated = (!settings.last_version.is_empty() && settings.last_version != update::CURRENT)
                .then(|| update::CURRENT.to_string());
            if settings.last_version != update::CURRENT {
                settings.last_version = update::CURRENT.into();
                save_settings(&dir, &settings);
            }
            // Keep the login entry pointing at this copy of the program.
            apply_autostart(settings.autostart);
            app.manage(AppState {
                dir,
                settings: Mutex::new(settings),
                updating: Mutex::new(false),
                just_updated: Mutex::new(just_updated),
            });

            let count = MenuItem::with_id(app, "count", "", true, None::<&str>)?;
            let sep0 = PredefinedMenuItem::separator(app)?;
            let open = MenuItem::with_id(app, "open", "Open Do It", true, None::<&str>)?;
            let upd = MenuItem::with_id(app, "updates", "Check for updates…", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&count, &sep0, &open, &upd, &sep, &quit])?;
            app.manage(CountItem(count));
            let mut tray = TrayIconBuilder::with_id("do-it")
                .tooltip("Do It")
                .menu(&menu)
                .show_menu_on_left_click(true)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" | "count" => show_window(app),
                    "updates" => show_page(app, "updates"),
                    "quit" => app.exit(0),
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            let n = open_count(&app.state::<AppState>().list_dir());
            show_count(app.handle(), n);

            if !start_hidden {
                show_window(app.handle());
            }

            let handle = app.handle().clone();
            thread::spawn(move || reminder_loop(handle));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Do It could not start")
        .run(|_app, event| {
            // Closing the window closes it for real, but Do It keeps running
            // in the tray. Only Quit in the tray menu, which asks to exit
            // with a code, really stops it.
            if let RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                    let app = _app.clone();
                    thread::spawn(move || restart_small(app));
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_due_is_past_and_within_a_week() {
        let now = Local::now();
        for day in 0..7 {
            let due = last_due(now, Some(day), 10, 0).unwrap();
            assert!(due <= now);
            assert!(now - due < Duration::days(7));
            assert_eq!(due.weekday().num_days_from_monday(), day);
        }
    }

    #[test]
    fn daily_ten_am() {
        let now = Local.with_ymd_and_hms(2026, 12, 18, 11, 0, 0).unwrap();
        assert_eq!(last_due(now, None, 10, 0).unwrap(), Local.with_ymd_and_hms(2026, 12, 18, 10, 0, 0).unwrap());
        let now = Local.with_ymd_and_hms(2026, 12, 18, 9, 0, 0).unwrap();
        assert_eq!(last_due(now, None, 10, 0).unwrap(), Local.with_ymd_and_hms(2026, 12, 17, 10, 0, 0).unwrap());
    }

    #[test]
    fn monday_ten_am() {
        // Wednesday 16 Dec 2026, 9 PM: last due is Monday 14 Dec, 10 AM.
        let now = Local.with_ymd_and_hms(2026, 12, 16, 21, 0, 0).unwrap();
        let due = last_due(now, Some(0), 10, 0).unwrap();
        assert_eq!(due, Local.with_ymd_and_hms(2026, 12, 14, 10, 0, 0).unwrap());
        // Monday 9:59 AM: still last week's.
        let now = Local.with_ymd_and_hms(2026, 12, 14, 9, 59, 0).unwrap();
        let due = last_due(now, Some(0), 10, 0).unwrap();
        assert_eq!(due, Local.with_ymd_and_hms(2026, 12, 7, 10, 0, 0).unwrap());
    }
}
