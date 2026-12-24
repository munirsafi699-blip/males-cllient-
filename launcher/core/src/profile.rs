//! Profilsystem: jedes Profil lebt in einem eigenen Ordner, jede Änderung wird sofort atomar gespeichert.
//!
//! <root>/profiles/<id>/{profile.json, settings.json, mods.json, texturepacks.json, hud.json, instance/}
//! <root>/backups/<id>/<stamp>/...   (Snapshots der Konfigurationsdateien)

use crate::errors::{MalesError, Result};
use crate::fsutil;
use crate::json::{self, Value};
use crate::mods::ModEntry;
use crate::versions::McVersion;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loader {
    Vanilla,
    Fabric,
    Forge,
    NeoForge,
    Quilt,
}

impl Loader {
    pub fn as_str(&self) -> &'static str {
        match self {
            Loader::Vanilla => "vanilla",
            Loader::Fabric => "fabric",
            Loader::Forge => "forge",
            Loader::NeoForge => "neoforge",
            Loader::Quilt => "quilt",
        }
    }
    pub fn parse(s: &str) -> Result<Loader> {
        Ok(match s {
            "vanilla" => Loader::Vanilla,
            "fabric" => Loader::Fabric,
            "forge" => Loader::Forge,
            "neoforge" => Loader::NeoForge,
            "quilt" => Loader::Quilt,
            other => return Err(MalesError::Json(format!("unbekannter Mod-Loader '{other}'"))),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub java_path: Option<String>,
    pub ram_min_mb: u32,
    pub ram_max_mb: u32,
    pub jvm_args: Vec<String>,
    pub game_args: Vec<String>,
    pub preset: String, // low_end | balanced | high | custom
}

impl Default for Settings {
    fn default() -> Self {
        Settings { java_path: None, ram_min_mb: 512, ram_max_mb: 2048, jvm_args: vec![], game_args: vec![], preset: "balanced".into() }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<()> {
        if self.ram_min_mb < 256 || self.ram_max_mb < self.ram_min_mb || self.ram_max_mb > 65536 {
            return Err(MalesError::Json(format!(
                "ungültige RAM-Einstellung (min {} MB, max {} MB)",
                self.ram_min_mb, self.ram_max_mb
            )));
        }
        Ok(())
    }

    fn to_json(&self) -> Value {
        let strs = |v: &Vec<String>| Value::Arr(v.iter().map(|s| Value::str(s)).collect());
        Value::obj()
            .with("javaPath", self.java_path.as_deref().map_or(Value::Null, Value::str))
            .with("ramMinMb", Value::num(self.ram_min_mb))
            .with("ramMaxMb", Value::num(self.ram_max_mb))
            .with("jvmArgs", strs(&self.jvm_args))
            .with("gameArgs", strs(&self.game_args))
            .with("preset", Value::str(&self.preset))
    }

    fn from_json(v: &Value) -> Settings {
        let d = Settings::default();
        let strs = |k: &str| -> Vec<String> {
            v.get(k)
                .and_then(|a| a.as_array())
                .map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect())
                .unwrap_or_default()
        };
        Settings {
            java_path: v.get("javaPath").and_then(|s| s.as_str()).map(String::from),
            ram_min_mb: v.i64_or("ramMinMb", d.ram_min_mb as i64) as u32,
            ram_max_mb: v.i64_or("ramMaxMb", d.ram_max_mb as i64) as u32,
            jvm_args: strs("jvmArgs"),
            game_args: strs("gameArgs"),
            preset: v.str_or("preset", &d.preset),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Profilbild: relativer Dateiname im Profilordner (z. B. "icon.png") oder leer
    pub icon: String,
    pub mc_version: String,
    pub loader: Loader,
    pub loader_version: Option<String>,
    pub created_at: String,
}

impl Profile {
    fn to_json(&self) -> Value {
        Value::obj()
            .with("schema", Value::num(1))
            .with("id", Value::str(&self.id))
            .with("name", Value::str(&self.name))
            .with("icon", Value::str(&self.icon))
            .with("mcVersion", Value::str(&self.mc_version))
            .with("loader", Value::str(self.loader.as_str()))
            .with("loaderVersion", self.loader_version.as_deref().map_or(Value::Null, Value::str))
            .with("createdAt", Value::str(&self.created_at))
    }

    fn from_json(v: &Value) -> Result<Profile> {
        let need = |k: &str| -> Result<String> {
            v.get(k).and_then(|x| x.as_str()).map(String::from).ok_or_else(|| MalesError::Json(format!("profile.json ohne '{k}'")))
        };
        Ok(Profile {
            id: need("id")?,
            name: need("name")?,
            icon: v.str_or("icon", ""),
            mc_version: need("mcVersion")?,
            loader: Loader::parse(&need("loader")?)?,
            loader_version: v.get("loaderVersion").and_then(|s| s.as_str()).map(String::from),
            created_at: v.str_or("createdAt", ""),
        })
    }
}

pub struct Store {
    root: PathBuf,
}

/// Beim Backup/Duplizieren ausgelassen: riesig oder nutzlos
const HEAVY: [&str; 4] = ["instance/saves", "instance/logs", "instance/crash-reports", "instance/screenshots"];

impl Store {
    pub fn open(root: &Path) -> Result<Store> {
        for d in ["profiles", "backups", "resourcepacks", "logs", "config", "database", "cosmetics", "shaders"] {
            fs::create_dir_all(root.join(d))?;
        }
        Ok(Store { root: root.to_path_buf() })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
    fn profiles_dir(&self) -> PathBuf {
        self.root.join("profiles")
    }
    pub fn profile_dir(&self, id: &str) -> PathBuf {
        self.profiles_dir().join(id)
    }
    pub fn instance_dir(&self, id: &str) -> PathBuf {
        self.profile_dir(id).join("instance")
    }
    pub fn backups_dir(&self) -> PathBuf {
        self.root.join("backups")
    }
    pub fn resourcepacks_dir(&self) -> PathBuf {
        self.root.join("resourcepacks")
    }

    fn check_id(&self, id: &str) -> Result<()> {
        // IDs sind Ordnernamen, die wir selbst vergeben haben; alles andere ist ein Angriff oder ein Bug.
        if id.is_empty() || id != fsutil::slugify(id) {
            return Err(MalesError::ProfileNotFound(id.to_string()));
        }
        Ok(())
    }

    fn write_json(&self, id: &str, file: &str, v: &Value) -> Result<()> {
        fsutil::atomic_write(&self.profile_dir(id).join(file), v.to_string_pretty().as_bytes())
    }

    fn read_json(&self, id: &str, file: &str) -> Result<Value> {
        let p = self.profile_dir(id).join(file);
        let text = fs::read_to_string(&p).map_err(|e| MalesError::Io(format!("{}: {e}", p.display())))?;
        json::parse(&text).map_err(|e| MalesError::Json(format!("{file}: {e}")))
    }

    // -------------------------------------------------------------- CRUD

    pub fn list(&self) -> Result<Vec<Profile>> {
        let mut out = Vec::new();
        for entry in fs::read_dir(self.profiles_dir())? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                let id = entry.file_name().to_string_lossy().into_owned();
                // Ein kaputtes Profil darf die Liste nicht sprengen; es taucht dann einfach nicht auf
                // (Wiederherstellung über backup/restore).
                if let Ok(p) = self.get(&id) {
                    out.push(p);
                }
            }
        }
        out.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.name.cmp(&b.name)));
        Ok(out)
    }

    pub fn get(&self, id: &str) -> Result<Profile> {
        self.check_id(id)?;
        if !self.profile_dir(id).join("profile.json").exists() {
            return Err(MalesError::ProfileNotFound(id.to_string()));
        }
        Profile::from_json(&self.read_json(id, "profile.json")?)
    }

    pub fn create(&self, name: &str, mc_version: &str, loader: Loader) -> Result<Profile> {
        let name = fsutil::validate_display_name(name)?;
        McVersion::parse(mc_version)?;
        if self.list()?.iter().any(|p| p.name.to_lowercase() == name.to_lowercase()) {
            return Err(MalesError::ProfileExists(name));
        }
        let id = fsutil::unique_dir_name(&self.profiles_dir(), &fsutil::slugify(&name));
        let p = Profile {
            id: id.clone(),
            name,
            icon: String::new(),
            mc_version: mc_version.to_string(),
            loader,
            loader_version: None,
            created_at: fsutil::now_stamp(),
        };
        let dir = self.profile_dir(&id);
        for sub in ["mods", "resourcepacks", "shaderpacks", "config", "saves"] {
            fs::create_dir_all(dir.join("instance").join(sub))?;
        }
        self.write_json(&id, "profile.json", &p.to_json())?;
        self.write_json(&id, "settings.json", &Settings::default().to_json())?;
        self.write_json(&id, "mods.json", &Value::obj().with("schema", Value::num(1)).with("mods", Value::Arr(vec![])))?;
        self.write_json(&id, "texturepacks.json", &Value::obj().with("schema", Value::num(1)).with("packs", Value::Arr(vec![])))?;
        self.write_json(&id, "hud.json", &Value::obj().with("schema", Value::num(1)).with("elements", Value::Arr(vec![])))?;
        Ok(p)
    }

    /// Ändert ein Profil und speichert sofort. Id und Erstellungszeit bleiben unverändert.
    pub fn update(&self, id: &str, f: impl FnOnce(&mut Profile)) -> Result<Profile> {
        let mut p = self.get(id)?;
        let (keep_id, keep_created) = (p.id.clone(), p.created_at.clone());
        f(&mut p);
        p.id = keep_id;
        p.created_at = keep_created;
        p.name = fsutil::validate_display_name(&p.name)?;
        McVersion::parse(&p.mc_version)?;
        if self.list()?.iter().any(|o| o.id != p.id && o.name.to_lowercase() == p.name.to_lowercase()) {
            return Err(MalesError::ProfileExists(p.name));
        }
        self.write_json(id, "profile.json", &p.to_json())?;
        Ok(p)
    }

    pub fn rename(&self, id: &str, new_name: &str) -> Result<Profile> {
        let n = new_name.to_string();
        self.update(id, |p| p.name = n)
    }

    pub fn duplicate(&self, id: &str, new_name: &str) -> Result<Profile> {
        let src = self.get(id)?;
        let name = fsutil::validate_display_name(new_name)?;
        if self.list()?.iter().any(|p| p.name.to_lowercase() == name.to_lowercase()) {
            return Err(MalesError::ProfileExists(name));
        }
        let new_id = fsutil::unique_dir_name(&self.profiles_dir(), &fsutil::slugify(&name));
        fsutil::copy_dir(&self.profile_dir(id), &self.profile_dir(&new_id), &HEAVY)?;
        let _ = fs::create_dir_all(self.instance_dir(&new_id).join("saves"));
        let copy = Profile { id: new_id.clone(), name, created_at: fsutil::now_stamp(), ..src };
        self.write_json(&new_id, "profile.json", &copy.to_json())?;
        Ok(copy)
    }

    /// Löscht ein Profil. Vorher wird ein Snapshot der Konfiguration angelegt (Rückgängig über `restore`).
    pub fn delete(&self, id: &str) -> Result<()> {
        self.get(id)?;
        self.backup(id)?;
        fs::remove_dir_all(self.profile_dir(id))?;
        Ok(())
    }

    // -------------------------------------------------------------- Einstellungen, Mods, Packs

    pub fn settings(&self, id: &str) -> Result<Settings> {
        self.get(id)?;
        Ok(Settings::from_json(&self.read_json(id, "settings.json")?))
    }

    pub fn save_settings(&self, id: &str, s: &Settings) -> Result<()> {
        self.get(id)?;
        s.validate()?;
        self.write_json(id, "settings.json", &s.to_json())
    }

    pub fn mods(&self, id: &str) -> Result<Vec<ModEntry>> {
        self.get(id)?;
        let v = self.read_json(id, "mods.json")?;
        let arr = v.get("mods").and_then(|a| a.as_array()).ok_or_else(|| MalesError::Json("mods.json ohne 'mods'".into()))?;
        arr.iter().map(ModEntry::from_json).collect()
    }

    pub fn save_mods(&self, id: &str, mods: &[ModEntry]) -> Result<()> {
        self.get(id)?;
        let v = Value::obj()
            .with("schema", Value::num(1))
            .with("mods", Value::Arr(mods.iter().map(|m| m.to_json()).collect()));
        self.write_json(id, "mods.json", &v)
    }

    /// Reihenfolge = Priorität (erstes Pack liegt oben).
    pub fn texturepacks(&self, id: &str) -> Result<Vec<String>> {
        self.get(id)?;
        let v = self.read_json(id, "texturepacks.json")?;
        Ok(v.get("packs")
            .and_then(|a| a.as_array())
            .map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect())
            .unwrap_or_default())
    }

    pub fn save_texturepacks(&self, id: &str, packs: &[String]) -> Result<()> {
        self.get(id)?;
        let v = Value::obj()
            .with("schema", Value::num(1))
            .with("packs", Value::Arr(packs.iter().map(|s| Value::str(s)).collect()));
        self.write_json(id, "texturepacks.json", &v)
    }

    /// Kopiert die zugewiesenen Packs aus der globalen Bibliothek in `instance/resourcepacks/`
    /// und entfernt dort Packs, die nicht mehr zugewiesen sind (nur von Males verwaltete, erkennbar am Präfix "males-").
    pub fn sync_texturepacks(&self, id: &str) -> Result<Vec<String>> {
        let assigned = self.texturepacks(id)?;
        let dest_root = self.instance_dir(id).join("resourcepacks");
        fs::create_dir_all(&dest_root)?;
        let mut folder_names = Vec::new();
        for pack in &assigned {
            fsutil::safe_relative(pack)?;
            let src = self.resourcepacks_dir().join(pack);
            if !src.join("pack.mcmeta").exists() {
                return Err(MalesError::PackError(format!("Das Texturepack '{pack}' fehlt oder hat keine pack.mcmeta.")));
            }
            let folder = format!("males-{pack}");
            let dst = dest_root.join(&folder);
            if dst.exists() {
                fs::remove_dir_all(&dst)?;
            }
            fsutil::copy_dir(&src, &dst, &[])?;
            folder_names.push(folder);
        }
        for entry in fs::read_dir(&dest_root)? {
            let entry = entry?;
            let n = entry.file_name().to_string_lossy().into_owned();
            if n.starts_with("males-") && entry.file_type()?.is_dir() && !folder_names.contains(&n) {
                fs::remove_dir_all(entry.path())?;
            }
        }
        Ok(folder_names)
    }

    // -------------------------------------------------------------- Backups

    pub fn backup(&self, id: &str) -> Result<PathBuf> {
        self.check_id(id)?;
        let dir = self.profile_dir(id);
        if !dir.exists() {
            return Err(MalesError::ProfileNotFound(id.to_string()));
        }
        // Gesichert werden die Konfigurationsdateien und instance/config + instance/mods (keine Welten).
        fsutil::snapshot(&dir, &self.backups_dir(), id, &HEAVY)
    }

    pub fn list_backups(&self, id: &str) -> Result<Vec<PathBuf>> {
        self.check_id(id)?;
        fsutil::list_snapshots(&self.backups_dir(), id)
    }

    /// Stellt einen Snapshot wieder her (legt das Profil neu an, falls es gelöscht wurde).
    pub fn restore(&self, id: &str, snapshot: &Path) -> Result<Profile> {
        self.check_id(id)?;
        if !snapshot.starts_with(self.backups_dir()) || !snapshot.join("profile.json").exists() {
            return Err(MalesError::Io("Das ist kein gültiger Males-Snapshot.".into()));
        }
        fsutil::restore_snapshot(snapshot, &self.profile_dir(id), &[])?;
        self.get(id)
    }
}
