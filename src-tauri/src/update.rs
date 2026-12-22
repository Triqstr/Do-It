// Checking for and installing updates.
//
// Do It is installed from a git checkout by install.sh, which records where
// that checkout is. Checking asks GitHub (through git) what version is
// there now; updating pulls it and runs install.sh again, which builds the
// new version, replaces this one and starts it.

use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const SOURCE_FILE: &str = "source-dir";

#[derive(Serialize, Clone, Debug, Default)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub available: bool,
    /// What changed, newest first (commit titles).
    pub notes: Vec<String>,
}

/// The git checkout install.sh was run from.
pub fn source_dir(data_dir: &Path) -> Result<PathBuf, String> {
    let text = fs::read_to_string(data_dir.join(SOURCE_FILE)).map_err(|_| {
        "Do It doesn't know where its Do-It folder is. Run ./install.sh from that folder once, \
         and updates will work from then on."
            .to_string()
    })?;
    let dir = PathBuf::from(text.trim());
    if !dir.join(".git").exists() || !dir.join("install.sh").exists() {
        return Err(format!(
            "The Do-It folder ({}) is missing or isn't a git copy. Clone it again and run ./install.sh.",
            dir.display()
        ));
    }
    Ok(dir)
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Couldn't run git: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() { "git failed".into() } else { err })
    }
}

fn package_version(cargo_toml: &str) -> Option<String> {
    let mut in_package = false;
    for line in cargo_toml.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package && line.starts_with("version") {
            let v = line.split('=').nth(1)?.trim().trim_matches('"');
            return Some(v.to_string());
        }
    }
    None
}

fn parse(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.trim().parse().unwrap_or(0)).collect()
}

pub fn newer(latest: &str, current: &str) -> bool {
    let (a, b) = (parse(latest), parse(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

const RELEASES_API: &str = "https://api.github.com/repos/Triqstr/Do-It/releases?per_page=30";
const RELEASES_PAGE: &str = "https://github.com/Triqstr/Do-It/releases";
const DESKTOP_TAG: &str = "desktop-v";

/// True when Do It was installed from a downloaded package (.deb or
/// AppImage) rather than built with install.sh from a git copy.
pub fn is_packaged(data_dir: &Path) -> bool {
    source_dir(data_dir).is_err()
}

/// The download page for a desktop version.
pub fn release_page(version: &str) -> String {
    if version.is_empty() {
        RELEASES_PAGE.to_string()
    } else {
        format!("{RELEASES_PAGE}/tag/{DESKTOP_TAG}{version}")
    }
}

/// For downloaded copies: the newest desktop release on GitHub.
fn check_releases() -> Result<UpdateInfo, String> {
    let out = Command::new("curl")
        .args(["-fsSL", "--max-time", "20", "-H", "Accept: application/vnd.github+json", RELEASES_API])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Couldn't check for updates (curl is needed): {e}"))?;
    if !out.status.success() {
        return Err("Couldn't reach GitHub to check. Are you online?".into());
    }
    let list: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|_| "GitHub's answer couldn't be read.".to_string())?;
    let mut best: Option<(String, Vec<String>)> = None;
    for r in list.as_array().into_iter().flatten() {
        if r.get("draft").and_then(|d| d.as_bool()).unwrap_or(false) {
            continue;
        }
        let Some(v) = r.get("tag_name").and_then(|t| t.as_str()).and_then(|t| t.strip_prefix(DESKTOP_TAG)) else {
            continue;
        };
        if best.as_ref().map(|(b, _)| newer(v, b)).unwrap_or(true) {
            let notes = r
                .get("body")
                .and_then(|b| b.as_str())
                .unwrap_or("")
                .lines()
                .map(|l| l.trim().trim_start_matches(['-', '*']).trim().to_string())
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .take(12)
                .collect();
            best = Some((v.to_string(), notes));
        }
    }
    let (latest, notes) = best.ok_or("There's no desktop release on GitHub yet.")?;
    let available = newer(&latest, CURRENT);
    Ok(UpdateInfo {
        current: CURRENT.into(),
        latest,
        available,
        notes: if available { notes } else { Vec::new() },
    })
}

/// Asks GitHub for the newest version. Needs the internet; takes a second or two.
pub fn check(data_dir: &Path) -> Result<UpdateInfo, String> {
    let Ok(dir) = source_dir(data_dir) else {
        return check_releases();
    };
    git(&dir, &["fetch", "--quiet", "origin", "HEAD"])
        .map_err(|e| format!("Couldn't reach GitHub to check: {e}"))?;
    let toml = git(&dir, &["show", "FETCH_HEAD:src-tauri/Cargo.toml"])?;
    let latest = package_version(&toml).ok_or("Couldn't read the version on GitHub.")?;
    let available = newer(&latest, CURRENT);
    let notes = if available {
        git(&dir, &["log", "--format=%s", "-n", "12", "HEAD..FETCH_HEAD"])
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .filter(|l| !l.is_empty())
            .collect()
    } else {
        Vec::new()
    };
    Ok(UpdateInfo { current: CURRENT.into(), latest, available, notes })
}

fn progress(app: &AppHandle, msg: &str) {
    let _ = app.emit("update-progress", msg.to_string());
}

/// Downloads, builds and installs the new version. On success install.sh
/// stops this copy and starts the new one, so this only returns on failure.
pub fn run(app: &AppHandle, data_dir: &Path) -> Result<(), String> {
    let dir = source_dir(data_dir)?;
    progress(app, "Downloading the new version…");
    git(&dir, &["pull", "--ff-only", "--quiet"]).map_err(|e| {
        format!("Couldn't download the update. If you changed files in {}, undo those changes and try again.\n\n{e}", dir.display())
    })?;

    progress(app, "Building the new version. This takes a few minutes. Then your computer asks for your password to install it, and Do It reopens.");
    let log_path = data_dir.join("update.log");
    let log = fs::File::create(&log_path).map_err(|e| e.to_string())?;
    let log2 = log.try_clone().map_err(|e| e.to_string())?;
    let mut child = Command::new("sh");
    // Output goes to a file, not to Do It: install.sh stops this copy of
    // Do It partway through and must not lose its output when it does.
    child
        .arg(dir.join("install.sh"))
        .current_dir(&dir)
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(log2);
    // Its own session, so it carries on after it stops this copy of Do It.
    // SAFETY: setsid is async-signal-safe and only detaches the child.
    unsafe {
        child.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = child.spawn().map_err(|e| format!("Couldn't start install.sh: {e}"))?;
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        return Ok(());
    }
    let tail: Vec<String> = fs::read_to_string(&log_path)
        .unwrap_or_default()
        .lines()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(12)
        .map(str::to_string)
        .collect();
    let tail: Vec<String> = tail.into_iter().rev().collect();
    Err(format!(
        "The new version didn't build, so you're still on {CURRENT}. The details are in {}:\n\n{}",
        log_path.display(),
        tail.join("\n")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare() {
        assert!(newer("1.1.0", "1.0.9"));
        assert!(newer("1.0.10", "1.0.9"));
        assert!(newer("2.0", "1.9.9"));
        assert!(!newer("1.0.1", "1.0.1"));
        assert!(!newer("1.0.0", "1.0.1"));
    }

    #[test]
    fn reads_package_version() {
        let t = "[package]\nname = \"do-it\"\nversion = \"1.2.3\"\n\n[dependencies]\nversion = \"9\"\n";
        assert_eq!(package_version(t).as_deref(), Some("1.2.3"));
    }
}
