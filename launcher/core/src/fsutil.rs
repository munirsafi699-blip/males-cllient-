//! Dateisystem-Helfer: atomares Schreiben, sichere Namen, Kopieren, Snapshots.

use crate::errors::{MalesError, Result};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_suffix() -> String {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    format!("{}-{}", std::process::id(), n)
}

/// Schreibt erst in eine temporäre Datei im selben Ordner, synchronisiert und benennt dann um.
/// Ein Absturz mitten im Schreiben lässt so nie eine halbe Datei zurück.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .ok_or_else(|| MalesError::Io(format!("ungültiger Pfad: {}", path.display())))?
        .to_string_lossy()
        .into_owned();
    let tmp = path.with_file_name(format!(".{file_name}.tmp-{}", unique_suffix()));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

const WINDOWS_RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1",
    "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Prüft einen Anzeigenamen (Profilname, Packname). Erlaubt Leerzeichen und Umlaute, aber keine Pfadtricks.
pub fn validate_display_name(name: &str) -> Result<String> {
    let n = name.trim();
    let bad = n.is_empty()
        || n.chars().count() > 48
        || n.chars().any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
        || n == "."
        || n == ".."
        || n.ends_with('.')
        || WINDOWS_RESERVED.contains(&n.to_lowercase().as_str());
    if bad {
        Err(MalesError::InvalidName(name.to_string()))
    } else {
        Ok(n.to_string())
    }
}

/// Macht aus einem Anzeigenamen einen Ordnernamen (a-z, 0-9, '-').
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for c in name.chars().flat_map(|c| c.to_lowercase()) {
        let c = match c {
            'ä' => { out.push_str("ae"); last_dash = false; continue; }
            'ö' => { out.push_str("oe"); last_dash = false; continue; }
            'ü' => { out.push_str("ue"); last_dash = false; continue; }
            'ß' => { out.push_str("ss"); last_dash = false; continue; }
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            out.push(c);
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let t = out.trim_matches('-').to_string();
    if t.is_empty() { "unnamed".to_string() } else { t }
}

/// Gibt einen Ordnernamen zurück, der in `dir` noch nicht existiert (`name`, `name-2`, `name-3` …).
pub fn unique_dir_name(dir: &Path, base: &str) -> String {
    let mut candidate = base.to_string();
    let mut n = 2;
    while dir.join(&candidate).exists() {
        candidate = format!("{base}-{n}");
        n += 1;
    }
    candidate
}

/// Stellt sicher, dass `rel` ein einfacher relativer Pfad ohne `..`, absolute Anteile oder Laufwerke ist.
pub fn safe_relative(rel: &str) -> Result<PathBuf> {
    let p = Path::new(rel);
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            std::path::Component::Normal(c) => out.push(c),
            _ => return Err(MalesError::Io(format!("unsicherer Pfad: {rel}"))),
        }
    }
    if out.as_os_str().is_empty() || rel.contains('\\') || rel.contains(':') {
        return Err(MalesError::Io(format!("unsicherer Pfad: {rel}")));
    }
    Ok(out)
}

/// Kopiert einen Ordner rekursiv. `skip` sind relative Pfade (mit `/`), die ausgelassen werden,
/// z. B. `["instance/saves"]`.
pub fn copy_dir(src: &Path, dst: &Path, skip: &[&str]) -> Result<()> {
    fn inner(src: &Path, dst: &Path, skip: &[&str], rel: &str) -> Result<()> {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let child_rel = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if skip.iter().any(|s| *s == child_rel) {
                continue;
            }
            let ty = entry.file_type()?;
            let target = dst.join(&name);
            if ty.is_dir() {
                inner(&entry.path(), &target, skip, &child_rel)?;
            } else if ty.is_file() {
                fs::copy(entry.path(), &target)?;
            } // Symlinks werden bewusst nicht verfolgt
        }
        Ok(())
    }
    inner(src, dst, skip, "")
}

pub fn now_stamp() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    format!("{secs:010}-{}", COUNTER.fetch_add(1, Ordering::SeqCst))
}

/// Legt eine Kopie von `src` unter `backups_root/<label>/<stamp>` ab und gibt den Zielpfad zurück.
pub fn snapshot(src: &Path, backups_root: &Path, label: &str, skip_top: &[&str]) -> Result<PathBuf> {
    let dst = backups_root.join(slugify(label)).join(now_stamp());
    copy_dir(src, &dst, skip_top)?;
    Ok(dst)
}

/// Listet vorhandene Snapshots eines Labels, älteste zuerst.
pub fn list_snapshots(backups_root: &Path, label: &str) -> Result<Vec<PathBuf>> {
    let dir = backups_root.join(slugify(label));
    if !dir.exists() {
        return Ok(vec![]);
    }
    let mut v: Vec<PathBuf> = fs::read_dir(dir)?.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect();
    v.sort();
    Ok(v)
}

/// Ersetzt den Inhalt von `target` durch den Snapshot (ohne `skip_top`, damit z. B. Welten unberührt bleiben).
pub fn restore_snapshot(snapshot: &Path, target: &Path, skip_top: &[&str]) -> Result<()> {
    fs::create_dir_all(target)?;
    copy_dir(snapshot, target, skip_top)
}

#[cfg(test)]
pub fn test_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("males-test-{tag}-{}", unique_suffix()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_and_leaves_no_temp() {
        let d = test_dir("atomic");
        let f = d.join("sub/x.json");
        atomic_write(&f, b"one").unwrap();
        atomic_write(&f, b"two").unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"two");
        let leftovers: Vec<_> = fs::read_dir(d.join("sub")).unwrap().filter_map(|e| e.ok()).collect();
        assert_eq!(leftovers.len(), 1);
    }

    #[test]
    fn name_validation() {
        assert_eq!(validate_display_name("  Males PvP ").unwrap(), "Males PvP");
        for bad in ["", "   ", "a/b", "..", "con", "x:y", "name.", "a\u{0}b", &"x".repeat(49)] {
            assert!(validate_display_name(bad).is_err(), "{bad:?} sollte abgelehnt werden");
        }
    }

    #[test]
    fn slug_and_unique() {
        assert_eq!(slugify("Males PvP 1.8.9!"), "males-pvp-1-8-9");
        assert_eq!(slugify("Größe"), "groesse");
        assert_eq!(slugify("???"), "unnamed");
        let d = test_dir("uniq");
        fs::create_dir_all(d.join("a")).unwrap();
        assert_eq!(unique_dir_name(&d, "a"), "a-2");
        assert_eq!(unique_dir_name(&d, "b"), "b");
    }

    #[test]
    fn safe_relative_blocks_traversal() {
        assert!(safe_relative("assets/minecraft/x.png").is_ok());
        for bad in ["../x", "/etc/passwd", "a/../../b", "a\\b", "C:/x", ""] {
            assert!(safe_relative(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn snapshot_and_restore_skip_saves() {
        let d = test_dir("snap");
        let src = d.join("profile");
        fs::create_dir_all(src.join("saves")).unwrap();
        fs::write(src.join("profile.json"), "v1").unwrap();
        fs::write(src.join("saves/world.dat"), "huge").unwrap();
        let snap = snapshot(&src, &d.join("backups"), "Males PvP", &["saves"]).unwrap();
        assert!(snap.join("profile.json").exists());
        assert!(!snap.join("saves").exists());
        fs::write(src.join("profile.json"), "v2").unwrap();
        restore_snapshot(&snap, &src, &[]).unwrap();
        assert_eq!(fs::read_to_string(src.join("profile.json")).unwrap(), "v1");
        assert!(src.join("saves/world.dat").exists());
        assert_eq!(list_snapshots(&d.join("backups"), "Males PvP").unwrap().len(), 1);
    }
}
