// The list file, and keeping it whole when Syncthing shares it between the
// PC and the phone.
//
// Both apps keep the list in one file, list.json, in a folder that Syncthing
// keeps the same on both. To make two copies safe to combine, every item
// carries the time it last changed ("updated"), and a deleted item leaves a
// note of when it was deleted ("deleted": {id: time}). Combining two copies
// then keeps the newest version of every item, and drops what was deleted
// after its last change.
//
// Every save combines what the window has with what is on disk, so a change
// that Syncthing brought in a moment ago is never written over. If both
// devices changed the list while apart, Syncthing keeps the other copy as
// list.sync-conflict-....json; those are combined in and removed.
//
// This file is shared by the PC app (src-tauri) and the phone app (mobile).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{Map, Value};

pub const LIST_FILE: &str = "list.json";
pub const BACKUP_FILE: &str = "list.backup.json";

/// How long a deleted item is remembered, so a device that was away for a
/// while doesn't bring it back.
const KEEP_DELETED_MS: i64 = 180 * 24 * 3600 * 1000;

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Writes through a temporary file, so the file is never half-written.
/// The temporary name is one Syncthing always ignores, so it never syncs.
pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!(".syncthing.{name}.tmp"));
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn num(v: Option<&Value>) -> i64 {
    v.and_then(|x| x.as_f64()).map(|f| f as i64).unwrap_or(0)
}

/// When an item last changed. Lists from before syncing have no "updated",
/// so the time it was added or ticked off stands in.
fn stamp(item: &Value) -> i64 {
    num(item.get("updated")).max(num(item.get("created"))).max(num(item.get("doneAt")))
}

fn id_of(item: &Value) -> Option<&str> {
    item.get("id").and_then(|i| i.as_str()).filter(|s| !s.is_empty())
}

/// A list, if the text is one.
pub fn parse(text: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(text).ok()?;
    v.get("items")?.as_array()?;
    v.is_object().then_some(v)
}

fn empty_list() -> Value {
    serde_json::json!({"version": 1, "items": []})
}

/// Combines two copies of the list. Items keep the order they have in `a`;
/// items only in `b` go after them.
pub fn merge(a: &Value, b: &Value) -> Value {
    merge_at(a, b, now_ms())
}

fn merge_at(a: &Value, b: &Value, now: i64) -> Value {
    // When each item was deleted, newest note wins.
    let mut deleted: HashMap<String, i64> = HashMap::new();
    for list in [a, b] {
        if let Some(d) = list.get("deleted").and_then(|d| d.as_object()) {
            for (id, t) in d {
                let t = num(Some(t));
                let e = deleted.entry(id.clone()).or_insert(t);
                *e = (*e).max(t);
            }
        }
    }

    // The newest version of every item.
    let mut order: Vec<String> = Vec::new();
    let mut best: HashMap<String, Value> = HashMap::new();
    for list in [a, b] {
        for item in list.get("items").and_then(|i| i.as_array()).into_iter().flatten() {
            let Some(id) = id_of(item) else { continue };
            match best.get(id) {
                Some(have) if stamp(have) >= stamp(item) => {}
                Some(_) => {
                    best.insert(id.to_string(), item.clone());
                }
                None => {
                    order.push(id.to_string());
                    best.insert(id.to_string(), item.clone());
                }
            }
        }
    }

    let mut items = Vec::new();
    let mut kept: HashSet<String> = HashSet::new();
    for id in order {
        let item = best.remove(&id).unwrap();
        match deleted.get(&id) {
            // Deleted after its last change: stays deleted.
            Some(&t) if t >= stamp(&item) => {}
            _ => {
                kept.insert(id);
                items.push(item);
            }
        }
    }
    // Forget deletions that are very old, or that a later change undid.
    deleted.retain(|id, t| !kept.contains(id) && now - *t < KEEP_DELETED_MS);

    let mut out: Map<String, Value> = a.as_object().cloned().unwrap_or_default();
    if !out.contains_key("version") {
        out.insert("version".into(), 1.into());
    }
    out.insert("items".into(), Value::Array(items));
    let mut d: Vec<(String, i64)> = deleted.into_iter().collect();
    d.sort();
    out.insert("deleted".into(), Value::Object(d.into_iter().map(|(k, v)| (k, v.into())).collect()));
    Value::Object(out)
}

/// The copies Syncthing kept when both devices changed the list while apart.
fn conflict_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            n.starts_with("list.sync-conflict-") && n.ends_with(".json")
        })
        .collect();
    out.sort();
    out
}

pub fn has_conflicts(dir: &Path) -> bool {
    !conflict_files(dir).is_empty()
}

fn to_text(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

/// Writes the list, after saving the copy on disk to `backup_dir`.
fn store(dir: &Path, backup_dir: &Path, v: &Value) -> Result<String, String> {
    let path = dir.join(LIST_FILE);
    if path.exists() {
        let _ = fs::create_dir_all(backup_dir);
        let _ = fs::copy(&path, backup_dir.join(BACKUP_FILE));
    }
    let text = to_text(v);
    write_atomic(&path, &text)?;
    Ok(text)
}

/// Combines in any conflict copies. Returns the list on disk, and whether it changed.
fn current(dir: &Path, backup_dir: &Path) -> Result<(Option<Value>, String), String> {
    let path = dir.join(LIST_FILE);
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("Couldn't read {}: {e}", path.display())),
    };
    let mut list = parse(&text);
    let conflicts = conflict_files(dir);
    if conflicts.is_empty() {
        return Ok((list, text));
    }
    if list.is_none() && !text.trim().is_empty() {
        // The main file is damaged: leave everything as it is for a person to look at.
        return Ok((None, text));
    }
    let mut merged = list.take().unwrap_or_else(empty_list);
    let mut used = Vec::new();
    for c in conflicts {
        if let Some(other) = fs::read_to_string(&c).ok().as_deref().and_then(parse) {
            merged = merge(&merged, &other);
            used.push(c);
        }
    }
    let text = store(dir, backup_dir, &merged)?;
    for c in used {
        let _ = fs::remove_file(c);
    }
    Ok((Some(merged), text))
}

/// The list as it is on disk now, with any conflict copies combined in.
/// An empty string means there is no list yet.
pub fn read(dir: &Path, backup_dir: &Path) -> Result<String, String> {
    current(dir, backup_dir).map(|(_, text)| text)
}

#[derive(Serialize)]
pub struct Saved {
    /// The list as saved.
    pub json: String,
    /// True if it holds changes from the other device that the window didn't have.
    pub changed: bool,
}

/// Saves the window's list, combined with whatever is on disk now.
pub fn write(dir: &Path, backup_dir: &Path, json: &str) -> Result<Saved, String> {
    // Refuse anything that isn't a list, so a bug can never blank the file.
    let incoming = parse(json).ok_or("not a Do It list")?;
    let (on_disk, disk_text) = current(dir, backup_dir)?;
    if on_disk.is_none() && !disk_text.trim().is_empty() {
        // Don't write over a file we can't read; keep it next to the new one.
        let _ = fs::copy(dir.join(LIST_FILE), dir.join("list.unreadable.json"));
    }
    let merged = match &on_disk {
        Some(d) => merge(&incoming, d),
        None => merge(&incoming, &empty_list()),
    };
    let changed = merged.get("items") != incoming.get("items");
    if on_disk.as_ref() == Some(&merged) {
        // Nothing new: don't touch the file, so Syncthing has nothing to send.
        return Ok(Saved { json: disk_text, changed });
    }
    let json = store(dir, backup_dir, &merged)?;
    Ok(Saved { json, changed })
}

/// Moves the list to another folder, combining it with any list already there.
pub fn move_to(from: &Path, to: &Path, backup_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("Couldn't use {}: {e}", to.display()))?;
    if from == to {
        return Ok(());
    }
    let (old, _) = current(from, backup_dir)?;
    if let Some(old) = old {
        write(to, backup_dir, &to_text(&old))?;
    } else {
        current(to, backup_dir)?;
    }
    Ok(())
}

/// How many things are still to do.
pub fn open_count(dir: &Path) -> Option<usize> {
    let text = fs::read_to_string(dir.join(LIST_FILE)).ok()?;
    let v = parse(&text)?;
    let items = v.get("items")?.as_array()?;
    Some(items.iter().filter(|i| !i.get("done").and_then(|d| d.as_bool()).unwrap_or(false)).count())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ids(v: &Value) -> Vec<String> {
        v["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn keeps_newest_version_and_new_items_from_both() {
        let pc = json!({"version":1,"items":[
            {"id":"a","title":"Paint shed","created":100,"updated":500},
            {"id":"b","title":"Fix gate","created":200}]});
        let phone = json!({"version":1,"items":[
            {"id":"a","title":"Paint the shed","created":100,"updated":600},
            {"id":"c","title":"Call plumber","created":300}]});
        let m = merge_at(&pc, &phone, 1000);
        assert_eq!(ids(&m), ["a", "b", "c"]);
        assert_eq!(m["items"][0]["title"], "Paint the shed");
    }

    #[test]
    fn deleted_stays_deleted_unless_changed_later() {
        let pc = json!({"items":[{"id":"a","created":100},{"id":"b","created":100}],"deleted":{"c":900}});
        let phone = json!({"items":[{"id":"c","created":100,"updated":800},{"id":"b","created":100,"updated":950}],
                           "deleted":{"a":700,"b":900}});
        let m = merge_at(&pc, &phone, 1000);
        // a deleted on phone, c deleted on PC; b was changed after its deletion (an undo).
        assert_eq!(ids(&m), ["b"]);
        assert_eq!(m["deleted"], json!({"a":700,"c":900}));
    }

    #[test]
    fn old_deletions_are_forgotten() {
        let a = json!({"items":[],"deleted":{"x":1}});
        let m = merge_at(&a, &a, KEEP_DELETED_MS + 10);
        assert_eq!(m["deleted"], json!({}));
    }

    #[test]
    fn save_combines_with_disk_and_conflicts() {
        let dir = std::env::temp_dir().join(format!("doit-test-{}", now_ms()));
        let backup = dir.join("local");
        fs::create_dir_all(&dir).unwrap();
        // The phone's version, already synced in.
        fs::write(dir.join(LIST_FILE), r#"{"version":1,"items":[{"id":"p","title":"From phone","created":5}]}"#).unwrap();
        // A conflict copy Syncthing kept.
        fs::write(dir.join("list.sync-conflict-20261217-101010-ABCDEFG.json"),
                  r#"{"version":1,"items":[{"id":"q","title":"Other","created":6}]}"#).unwrap();
        let saved = write(&dir, &backup, r#"{"version":1,"items":[{"id":"w","title":"From PC","created":7}]}"#).unwrap();
        assert!(saved.changed);
        let v = parse(&saved.json).unwrap();
        assert_eq!(ids(&v), ["w", "p", "q"]);
        assert!(!has_conflicts(&dir));
        assert!(backup.join(BACKUP_FILE).exists());
        assert_eq!(open_count(&dir), Some(3));
        // Saving the same again changes nothing.
        let again = write(&dir, &backup, &saved.json).unwrap();
        assert!(!again.changed);
        // Garbage is refused.
        assert!(write(&dir, &backup, "{}").is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
