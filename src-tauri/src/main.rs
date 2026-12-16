// Do It: a journal-style to-do list that lives in the system tray.
//
// The window (ui/index.html) owns the list itself and saves it here as JSON.
// This side owns the tray icon, the settings, the weekly reminder and
// starting at login.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::Duration as StdDuration;

use chrono::{DateTime, Datelike, Duration, Local, LocalResult, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, State, WindowEvent};

const LIST_FILE: &str = "list.json";
const SETTINGS_FILE: &str = "settings.json";
const AUTOSTART_FILE: &str = "do-it.desktop";

// ---------- settings ----------

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
struct Settings {
    /// Weekly reminder on or off.
    reminder_on: bool,
    /// Day of the weekly reminder, 0 = Monday ... 6 = Sunday.
    reminder_day: u32,
    /// Time of the weekly reminder, 24-hour clock.
    reminder_hour: u32,
    reminder_minute: u32,
    /// Start Do It (hidden, in the tray) when you log in.
    autostart: bool,
    /// Unix time of the last reminder shown. Used to catch up after the PC was off.
    last_reminded: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            reminder_on: true,
            reminder_day: 0,
            reminder_hour: 10,
            reminder_minute: 0,
            autostart: true,
            last_reminded: 0,
        }
    }
}

struct AppState {
    dir: PathBuf,
    settings: Mutex<Settings>,
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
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

/// The most recent reminder time at or before `now`.
fn last_due(now: DateTime<Local>, day: u32, hour: u32, minute: u32) -> Option<DateTime<Local>> {
    let back = (now.weekday().num_days_from_monday() + 7 - day % 7) % 7;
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
        at(date - Duration::days(7))
    }
}

fn open_count(dir: &Path) -> Option<usize> {
    let text = fs::read_to_string(dir.join(LIST_FILE)).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let items = v.get("items")?.as_array()?;
    Some(items.iter().filter(|i| !i.get("done").and_then(|d| d.as_bool()).unwrap_or(false)).count())
}

fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn notify(app: &AppHandle, dir: &Path) {
    let body = match open_count(dir) {
        Some(0) => "Your list is empty. Anything to add?".to_string(),
        Some(1) => "You have 1 thing on your list.".to_string(),
        Some(n) => format!("You have {n} things on your list."),
        None => "Time to look over what needs doing.".to_string(),
    };
    let app = app.clone();
    // Waiting for a click blocks, so it gets its own thread.
    thread::spawn(move || {
        let shown = notify_rust::Notification::new()
            .appname("Do It")
            .summary("Check your Do It list")
            .body(&body)
            .icon("do-it")
            // "default" is a click on the notification itself.
            .action("default", "Open Do It")
            .timeout(notify_rust::Timeout::Never)
            .show();
        match shown {
            Ok(handle) => handle.wait_for_action(|action| {
                if action == "default" || action == "open" {
                    show_window(&app);
                }
            }),
            Err(e) => eprintln!("Do It: could not show the notification: {e}"),
        }
    });
}

fn reminder_loop(app: AppHandle) {
    loop {
        let state = app.state::<AppState>();
        let fire = {
            let mut s = state.settings.lock().unwrap();
            let now = Local::now();
            let due = last_due(now, s.reminder_day, s.reminder_hour, s.reminder_minute);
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
            notify(&app, &state.dir);
        }
        thread::sleep(StdDuration::from_secs(30));
    }
}

// ---------- commands the window calls ----------

#[tauri::command]
fn load_list(state: State<AppState>) -> String {
    fs::read_to_string(state.dir.join(LIST_FILE)).unwrap_or_default()
}

#[tauri::command]
fn save_list(state: State<AppState>, json: String) -> Result<(), String> {
    // Refuse anything that isn't a list, so a bug can never blank the file.
    let v: serde_json::Value = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    if !v.get("items").map(|i| i.is_array()).unwrap_or(false) {
        return Err("not a Do It list".into());
    }
    let path = state.dir.join(LIST_FILE);
    if path.exists() {
        let _ = fs::copy(&path, state.dir.join("list.backup.json"));
    }
    write_atomic(&path, &json)
}

#[derive(Serialize)]
struct SettingsView {
    #[serde(flatten)]
    settings: Settings,
    data_folder: String,
    next_reminder: String,
}

fn view(state: &AppState, s: &Settings) -> SettingsView {
    let next = last_due(Local::now(), s.reminder_day, s.reminder_hour, s.reminder_minute)
        .map(|d| (d + Duration::days(7)).format("%A %-d %B at %-I:%M %p").to_string())
        .unwrap_or_default();
    SettingsView {
        settings: s.clone(),
        data_folder: state.dir.to_string_lossy().into_owned(),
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
    reminder_day: u32,
    reminder_hour: u32,
    reminder_minute: u32,
    autostart: bool,
}

#[tauri::command]
fn set_settings(state: State<AppState>, change: SettingsChange) -> SettingsView {
    let mut s = state.settings.lock().unwrap();
    let schedule_changed = s.reminder_day != change.reminder_day
        || s.reminder_hour != change.reminder_hour
        || s.reminder_minute != change.reminder_minute
        || (!s.reminder_on && change.reminder_on);
    s.reminder_on = change.reminder_on;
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

#[tauri::command]
fn test_reminder(app: AppHandle, state: State<AppState>) {
    notify(&app, &state.dir);
}

// ---------- start-up ----------

fn main() {
    let start_hidden = std::env::args().any(|a| a == "--hidden");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // Started again while already running: just show the window.
            show_window(app);
        }))
        .invoke_handler(tauri::generate_handler![
            load_list,
            save_list,
            get_settings,
            set_settings,
            test_reminder
        ])
        .setup(move |app| {
            let dir = app.path().app_data_dir()?;
            fs::create_dir_all(&dir)?;
            let settings = load_settings(&dir);
            // Keep the login entry pointing at this copy of the program.
            apply_autostart(settings.autostart);
            app.manage(AppState { dir, settings: Mutex::new(settings) });

            let open = MenuItem::with_id(app, "open", "Open Do It", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&open, &sep, &quit])?;
            let mut tray = TrayIconBuilder::with_id("do-it")
                .tooltip("Do It")
                .menu(&menu)
                .show_menu_on_left_click(true)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => show_window(app),
                    "quit" => app.exit(0),
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            if !start_hidden {
                show_window(app.handle());
            }

            let handle = app.handle().clone();
            thread::spawn(move || reminder_loop(handle));
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window just tucks Do It back into the tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("Do It could not start");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_due_is_past_and_within_a_week() {
        let now = Local::now();
        for day in 0..7 {
            let due = last_due(now, day, 10, 0).unwrap();
            assert!(due <= now);
            assert!(now - due < Duration::days(7));
            assert_eq!(due.weekday().num_days_from_monday(), day);
        }
    }

    #[test]
    fn monday_ten_am() {
        // Wednesday 16 Dec 2026, 9 PM: last due is Monday 14 Dec, 10 AM.
        let now = Local.with_ymd_and_hms(2026, 12, 16, 21, 0, 0).unwrap();
        let due = last_due(now, 0, 10, 0).unwrap();
        assert_eq!(due, Local.with_ymd_and_hms(2026, 12, 14, 10, 0, 0).unwrap());
        // Monday 9:59 AM: still last week's.
        let now = Local.with_ymd_and_hms(2026, 12, 14, 9, 59, 0).unwrap();
        let due = last_due(now, 0, 10, 0).unwrap();
        assert_eq!(due, Local.with_ymd_and_hms(2026, 12, 7, 10, 0, 0).unwrap());
    }
}
