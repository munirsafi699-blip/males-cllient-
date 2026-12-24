//! Mod-Verwaltung: Modrinth (öffentliche API v2), CurseForge (API-Key nötig), lokale Mods.
//!
//! Netzwerk läuft über den Trait `Http`; der Tauri-Teil liefert die echte Implementierung (reqwest),
//! die Tests liefern eine Attrappe mit nachgebauten Antworten.

use crate::errors::{MalesError, Result};
use crate::fsutil;
use crate::hash::sha1_hex;
use crate::json::{self, Value};
use crate::profile::{Loader, Store};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

pub trait Http {
    fn get(&self, url: &str) -> Result<Vec<u8>>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModEntry {
    pub project_id: String,
    pub version_id: String,
    pub name: String,
    pub version_number: String,
    pub file_name: String,
    pub sha1: String,
    /// modrinth | curseforge | local | males
    pub source: String,
    pub enabled: bool,
    /// true = vom Nutzer gewählt, false = nur als Abhängigkeit installiert
    pub explicit: bool,
    /// Projekt-IDs, die diese Mod zwingend braucht
    pub requires: Vec<String>,
    /// Projekt-IDs, mit denen sie sich nicht verträgt
    pub incompatible: Vec<String>,
}

impl ModEntry {
    pub fn to_json(&self) -> Value {
        let strs = |v: &Vec<String>| Value::Arr(v.iter().map(|s| Value::str(s)).collect());
        Value::obj()
            .with("projectId", Value::str(&self.project_id))
            .with("versionId", Value::str(&self.version_id))
            .with("name", Value::str(&self.name))
            .with("versionNumber", Value::str(&self.version_number))
            .with("fileName", Value::str(&self.file_name))
            .with("sha1", Value::str(&self.sha1))
            .with("source", Value::str(&self.source))
            .with("enabled", Value::Bool(self.enabled))
            .with("explicit", Value::Bool(self.explicit))
            .with("requires", strs(&self.requires))
            .with("incompatible", strs(&self.incompatible))
    }

    pub fn from_json(v: &Value) -> Result<ModEntry> {
        let strs = |k: &str| -> Vec<String> {
            v.get(k)
                .and_then(|a| a.as_array())
                .map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect())
                .unwrap_or_default()
        };
        let file_name = v.str_or("fileName", "");
        if file_name.is_empty() {
            return Err(MalesError::Json("mods.json: Eintrag ohne fileName".into()));
        }
        Ok(ModEntry {
            project_id: v.str_or("projectId", ""),
            version_id: v.str_or("versionId", ""),
            name: v.str_or("name", &file_name),
            version_number: v.str_or("versionNumber", ""),
            file_name,
            sha1: v.str_or("sha1", ""),
            source: v.str_or("source", "local"),
            enabled: v.bool_or("enabled", true),
            explicit: v.bool_or("explicit", true),
            requires: strs("requires"),
            incompatible: strs("incompatible"),
        })
    }
}

#[derive(Debug, Clone)]
pub struct Target {
    pub mc_version: String,
    pub loader: Loader,
}

/// Quilt kann Fabric-Mods laden; alle anderen Loader nur ihre eigenen.
pub fn loaders_accepted(loader: Loader) -> Vec<&'static str> {
    match loader {
        Loader::Vanilla => vec![],
        Loader::Quilt => vec!["quilt", "fabric"],
        other => vec![other.as_str()],
    }
}

// ------------------------------------------------------------------ URL-Bau

pub fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

const MODRINTH: &str = "https://api.modrinth.com/v2";

fn json_str_array(items: &[String]) -> String {
    Value::Arr(items.iter().map(|s| Value::str(s)).collect()).to_string_compact()
}

pub fn modrinth_search_url(query: &str, t: &Target, limit: u32, offset: u32) -> String {
    let mut facets = vec![Value::Arr(vec![Value::str("project_type:mod")])];
    facets.push(Value::Arr(vec![Value::Str(format!("versions:{}", t.mc_version))]));
    let loaders = loaders_accepted(t.loader);
    if !loaders.is_empty() {
        facets.push(Value::Arr(loaders.iter().map(|l| Value::Str(format!("categories:{l}"))).collect()));
    }
    format!(
        "{MODRINTH}/search?query={}&facets={}&limit={limit}&offset={offset}",
        percent_encode(query),
        percent_encode(&Value::Arr(facets).to_string_compact())
    )
}

pub fn modrinth_versions_url(project: &str, t: &Target) -> String {
    let mut url = format!("{MODRINTH}/project/{}/version?game_versions={}", percent_encode(project), percent_encode(&json_str_array(&[t.mc_version.clone()])));
    let loaders: Vec<String> = loaders_accepted(t.loader).iter().map(|s| s.to_string()).collect();
    if !loaders.is_empty() {
        url.push_str(&format!("&loaders={}", percent_encode(&json_str_array(&loaders))));
    }
    url
}

pub fn modrinth_version_url(version_id: &str) -> String {
    format!("{MODRINTH}/version/{}", percent_encode(version_id))
}

// ------------------------------------------------------------------ Modelle + Parser

#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub downloads: i64,
    pub icon_url: String,
}

pub fn parse_modrinth_search(text: &str) -> Result<Vec<SearchHit>> {
    let v = json::parse(text)?;
    let hits = v.get("hits").and_then(|h| h.as_array()).ok_or_else(|| MalesError::Json("Modrinth-Antwort ohne 'hits'".into()))?;
    Ok(hits
        .iter()
        .filter_map(|h| {
            Some(SearchHit {
                project_id: h.get("project_id")?.as_str()?.to_string(),
                slug: h.str_or("slug", ""),
                title: h.str_or("title", ""),
                description: h.str_or("description", ""),
                downloads: h.i64_or("downloads", 0),
                icon_url: h.str_or("icon_url", ""),
            })
        })
        .collect())
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModFile {
    pub url: String,
    pub file_name: String,
    pub sha1: String,
    pub size: u64,
    pub primary: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DepKind {
    Required,
    Optional,
    Incompatible,
    Embedded,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Dep {
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub kind: DepKind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModVersion {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub files: Vec<ModFile>,
    pub deps: Vec<Dep>,
}

impl ModVersion {
    pub fn primary_file(&self) -> Option<&ModFile> {
        self.files.iter().find(|f| f.primary).or_else(|| self.files.first())
    }

    pub fn is_compatible(&self, t: &Target) -> bool {
        let loaders = loaders_accepted(t.loader);
        self.game_versions.iter().any(|g| *g == t.mc_version)
            && (loaders.is_empty() || self.loaders.iter().any(|l| loaders.contains(&l.as_str())))
    }
}

fn parse_version_value(v: &Value) -> Option<ModVersion> {
    let strs = |k: &str| -> Vec<String> {
        v.get(k).and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default()
    };
    let files = v
        .get("files")
        .and_then(|a| a.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|f| {
                    Some(ModFile {
                        url: f.get("url")?.as_str()?.to_string(),
                        file_name: f.get("filename")?.as_str()?.to_string(),
                        sha1: f.get("hashes").map(|h| h.str_or("sha1", "")).unwrap_or_default(),
                        size: f.i64_or("size", 0) as u64,
                        primary: f.bool_or("primary", false),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let deps = v
        .get("dependencies")
        .and_then(|a| a.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|d| {
                    let kind = match d.get("dependency_type")?.as_str()? {
                        "required" => DepKind::Required,
                        "optional" => DepKind::Optional,
                        "incompatible" => DepKind::Incompatible,
                        "embedded" => DepKind::Embedded,
                        _ => return None,
                    };
                    Some(Dep {
                        project_id: d.get("project_id").and_then(|s| s.as_str()).map(String::from),
                        version_id: d.get("version_id").and_then(|s| s.as_str()).map(String::from),
                        kind,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(ModVersion {
        id: v.get("id")?.as_str()?.to_string(),
        project_id: v.get("project_id")?.as_str()?.to_string(),
        name: v.str_or("name", ""),
        version_number: v.str_or("version_number", ""),
        game_versions: strs("game_versions"),
        loaders: strs("loaders"),
        files,
        deps,
    })
}

pub fn parse_modrinth_versions(text: &str) -> Result<Vec<ModVersion>> {
    let v = json::parse(text)?;
    let arr = v.as_array().ok_or_else(|| MalesError::Json("Modrinth-Versionsliste erwartet".into()))?;
    Ok(arr.iter().filter_map(parse_version_value).collect())
}

pub fn parse_modrinth_version(text: &str) -> Result<ModVersion> {
    parse_version_value(&json::parse(text)?).ok_or_else(|| MalesError::Json("Modrinth-Version unlesbar".into()))
}

fn utf8(bytes: Vec<u8>) -> Result<String> {
    String::from_utf8(bytes).map_err(|_| MalesError::Json("Antwort ist kein UTF-8".into()))
}

// ------------------------------------------------------------------ Installationsplan

#[derive(Debug, Clone)]
pub struct PlannedMod {
    pub entry: ModEntry,
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone, Default)]
pub struct InstallPlan {
    pub items: Vec<PlannedMod>,
}

fn entry_from(v: &ModVersion, file: &ModFile, explicit: bool) -> ModEntry {
    ModEntry {
        project_id: v.project_id.clone(),
        version_id: v.id.clone(),
        name: if v.name.is_empty() { file.file_name.clone() } else { v.name.clone() },
        version_number: v.version_number.clone(),
        file_name: file.file_name.clone(),
        sha1: file.sha1.clone(),
        source: "modrinth".into(),
        enabled: true,
        explicit,
        requires: v.deps.iter().filter(|d| d.kind == DepKind::Required).filter_map(|d| d.project_id.clone()).collect(),
        incompatible: v.deps.iter().filter(|d| d.kind == DepKind::Incompatible).filter_map(|d| d.project_id.clone()).collect(),
    }
}

/// Berechnet, was für die Installation von `project` (ID oder Slug) nötig ist, inklusive Pflicht-Abhängigkeiten.
/// Es wird nichts heruntergeladen oder geschrieben.
pub fn plan_install(http: &dyn Http, project: &str, t: &Target, installed: &[ModEntry]) -> Result<InstallPlan> {
    let mut plan = InstallPlan::default();
    let mut seen: HashSet<String> = installed.iter().map(|m| m.project_id.clone()).collect();
    visit(http, project, true, t, installed, &mut plan, &mut seen)?;
    Ok(plan)
}

fn visit(
    http: &dyn Http,
    project: &str,
    explicit: bool,
    t: &Target,
    installed: &[ModEntry],
    plan: &mut InstallPlan,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let versions = parse_modrinth_versions(&utf8(http.get(&modrinth_versions_url(project, t))?)?)?;
    let chosen = versions.into_iter().find(|v| v.is_compatible(t)).ok_or_else(|| MalesError::ModIncompatible {
        name: project.to_string(),
        reason: format!("Es gibt keine Version für Minecraft {} mit {}.", t.mc_version, t.loader.as_str()),
    })?;
    if seen.contains(&chosen.project_id) {
        return Ok(()); // schon installiert oder schon geplant (auch gegen Zyklen)
    }
    let file = chosen.primary_file().ok_or_else(|| MalesError::ModIncompatible { name: project.to_string(), reason: "Die Version enthält keine Datei.".into() })?;
    let entry = entry_from(&chosen, file, explicit);

    // Konflikte gegen Installiertes und bereits Geplantes, in beide Richtungen
    let others = installed.iter().chain(plan.items.iter().map(|p| &p.entry));
    for o in others {
        if entry.incompatible.contains(&o.project_id) || o.incompatible.contains(&entry.project_id) {
            return Err(MalesError::ModConflict { a: entry.name.clone(), b: o.name.clone() });
        }
    }

    seen.insert(chosen.project_id.clone());
    plan.items.push(PlannedMod { entry, url: file.url.clone(), size: file.size });

    for d in chosen.deps.iter().filter(|d| d.kind == DepKind::Required) {
        let dep_project = match (&d.project_id, &d.version_id) {
            (Some(p), _) => p.clone(),
            (None, Some(vid)) => parse_modrinth_version(&utf8(http.get(&modrinth_version_url(vid))?)?)?.project_id,
            (None, None) => continue,
        };
        visit(http, &dep_project, false, t, installed, plan, seen)?;
    }
    Ok(())
}

/// Prüft einen Dateinamen aus fremden Daten: nur `name.jar`, ohne Pfadanteile.
pub fn safe_jar_name(name: &str) -> Result<&str> {
    let ok = name.ends_with(".jar")
        && name.len() > 4
        && !name.contains(['/', '\\', ':', '\0'])
        && !name.contains("..")
        && !name.starts_with('.');
    if ok { Ok(name) } else { Err(MalesError::Io(format!("Unzulässiger Mod-Dateiname: {name:?}"))) }
}

fn mods_dir(store: &Store, id: &str) -> std::path::PathBuf {
    store.instance_dir(id).join("mods")
}

/// Lädt alle Dateien des Plans, prüft die SHA-1-Summe und speichert sofort in mods.json.
/// Bei einem Fehler bleibt nichts Halbfertiges zurück (neu geschriebene Dateien werden entfernt, mods.json unverändert).
pub fn install(store: &Store, id: &str, project: &str, http: &dyn Http) -> Result<Vec<ModEntry>> {
    let profile = store.get(id)?;
    let t = Target { mc_version: profile.mc_version.clone(), loader: profile.loader };
    if profile.loader == Loader::Vanilla {
        return Err(MalesError::ModIncompatible { name: project.to_string(), reason: "Dieses Profil hat keinen Mod-Loader (Vanilla).".into() });
    }
    let installed = store.mods(id)?;
    let plan = plan_install(http, project, &t, &installed)?;
    let dir = mods_dir(store, id);
    fs::create_dir_all(&dir)?;
    let mut written: Vec<std::path::PathBuf> = Vec::new();
    for item in &plan.items {
        let name = safe_jar_name(&item.entry.file_name)?;
        let result = (|| -> Result<()> {
            let bytes = http.get(&item.url).map_err(|e| MalesError::DownloadFailed { url: item.url.clone(), reason: e.to_string() })?;
            if !item.entry.sha1.is_empty() && sha1_hex(&bytes) != item.entry.sha1.to_lowercase() {
                return Err(MalesError::HashMismatch { file: name.to_string() });
            }
            fsutil::atomic_write(&dir.join(name), &bytes)
        })();
        match result {
            Ok(()) => written.push(dir.join(name)),
            Err(e) => {
                for p in written {
                    let _ = fs::remove_file(p);
                }
                return Err(e);
            }
        }
    }
    let mut all = installed;
    all.extend(plan.items.iter().map(|p| p.entry.clone()));
    store.save_mods(id, &all)?;
    Ok(plan.items.into_iter().map(|p| p.entry).collect())
}

/// Importiert eine eigene .jar (z. B. aus mods-dev/) in ein Profil.
pub fn import_local(store: &Store, id: &str, jar: &Path, source: &str) -> Result<ModEntry> {
    store.get(id)?;
    let file_name = jar.file_name().and_then(|n| n.to_str()).ok_or_else(|| MalesError::Io("Ungültiger Dateiname".into()))?;
    safe_jar_name(file_name)?;
    let bytes = fs::read(jar)?;
    if bytes.len() < 4 || &bytes[..2] != b"PK" {
        return Err(MalesError::ModIncompatible { name: file_name.into(), reason: "Die Datei ist keine gültige .jar (ZIP-Archiv).".into() });
    }
    let dir = mods_dir(store, id);
    fsutil::atomic_write(&dir.join(file_name), &bytes)?;
    let mut mods = store.mods(id)?;
    mods.retain(|m| m.file_name != file_name);
    let entry = ModEntry {
        project_id: format!("local:{}", file_name.trim_end_matches(".jar")),
        version_id: String::new(),
        name: file_name.trim_end_matches(".jar").to_string(),
        version_number: String::new(),
        file_name: file_name.to_string(),
        sha1: sha1_hex(&bytes),
        source: source.to_string(),
        enabled: true,
        explicit: true,
        requires: vec![],
        incompatible: vec![],
    };
    mods.push(entry.clone());
    store.save_mods(id, &mods)?;
    Ok(entry)
}

/// Aktiviert/deaktiviert, indem die Datei zwischen `x.jar` und `x.jar.disabled` umbenannt wird
/// (Minecraft-Loader laden nur `.jar`).
pub fn set_enabled(store: &Store, id: &str, project_id: &str, enabled: bool) -> Result<()> {
    let mut mods = store.mods(id)?;
    let dir = mods_dir(store, id);
    let m = mods.iter_mut().find(|m| m.project_id == project_id).ok_or_else(|| MalesError::Io(format!("Mod '{project_id}' ist nicht installiert.")))?;
    let name = safe_jar_name(&m.file_name)?.to_string();
    let on = dir.join(&name);
    let off = dir.join(format!("{name}.disabled"));
    let (from, to) = if enabled { (off, on) } else { (on, off) };
    if from.exists() {
        fs::rename(&from, &to)?;
    } else if !to.exists() {
        return Err(MalesError::Io(format!("Die Datei von '{}' fehlt im Mods-Ordner.", m.name)));
    }
    m.enabled = enabled;
    store.save_mods(id, &mods)
}

/// Entfernt eine Mod (Datei + Eintrag). Gibt Abhängigkeiten zurück, die danach niemand mehr braucht.
pub fn remove(store: &Store, id: &str, project_id: &str) -> Result<Vec<ModEntry>> {
    let mut mods = store.mods(id)?;
    let pos = mods.iter().position(|m| m.project_id == project_id).ok_or_else(|| MalesError::Io(format!("Mod '{project_id}' ist nicht installiert.")))?;
    let removed = mods.remove(pos);
    let dir = mods_dir(store, id);
    let name = safe_jar_name(&removed.file_name)?;
    for p in [dir.join(name), dir.join(format!("{name}.disabled"))] {
        if p.exists() {
            fs::remove_file(p)?;
        }
    }
    store.save_mods(id, &mods)?;
    Ok(orphans(&mods))
}

/// Mods, die nur als Abhängigkeit kamen und die kein verbleibender Eintrag mehr braucht.
pub fn orphans(mods: &[ModEntry]) -> Vec<ModEntry> {
    mods.iter()
        .filter(|m| !m.explicit && !mods.iter().any(|o| o.project_id != m.project_id && o.requires.contains(&m.project_id)))
        .cloned()
        .collect()
}

/// (Mod, fehlende Abhängigkeit) für aktivierte Mods.
pub fn missing_dependencies(mods: &[ModEntry]) -> Vec<(String, String)> {
    let active: HashSet<&str> = mods.iter().filter(|m| m.enabled).map(|m| m.project_id.as_str()).collect();
    let mut out = Vec::new();
    for m in mods.iter().filter(|m| m.enabled) {
        for r in &m.requires {
            if !active.contains(r.as_str()) {
                out.push((m.name.clone(), r.clone()));
            }
        }
    }
    out
}

/// Paare aktivierter Mods, die sich laut Modrinth-Metadaten nicht vertragen.
pub fn find_conflicts(mods: &[ModEntry]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for a in mods.iter().filter(|m| m.enabled) {
        for b in mods.iter().filter(|m| m.enabled && m.project_id != a.project_id) {
            if a.incompatible.contains(&b.project_id) && a.project_id < b.project_id {
                out.push((a.name.clone(), b.name.clone()));
            } else if b.incompatible.contains(&a.project_id) && a.project_id < b.project_id && !a.incompatible.contains(&b.project_id) {
                out.push((a.name.clone(), b.name.clone()));
            }
        }
    }
    out
}

/// Neueste kompatible Version, falls sie sich von der installierten unterscheidet.
pub fn check_update(http: &dyn Http, entry: &ModEntry, t: &Target) -> Result<Option<ModVersion>> {
    if entry.source != "modrinth" {
        return Ok(None);
    }
    let versions = parse_modrinth_versions(&utf8(http.get(&modrinth_versions_url(&entry.project_id, t))?)?)?;
    Ok(versions.into_iter().find(|v| v.is_compatible(t)).filter(|v| v.id != entry.version_id))
}

// ------------------------------------------------------------------ CurseForge (Parser, noch ohne Abhängigkeitsauflösung)

pub const CURSEFORGE_GAME_ID: u32 = 432;
const CURSEFORGE: &str = "https://api.curseforge.com/v1";

/// modLoaderType laut CurseForge-API: 1 Forge, 4 Fabric, 5 Quilt, 6 NeoForge
pub fn curseforge_loader_type(l: Loader) -> Option<u32> {
    match l {
        Loader::Forge => Some(1),
        Loader::Fabric => Some(4),
        Loader::Quilt => Some(5),
        Loader::NeoForge => Some(6),
        Loader::Vanilla => None,
    }
}

/// Anfragen brauchen den Header `x-api-key` (kommt aus den Einstellungen, nie aus dem Quellcode).
pub fn curseforge_search_url(query: &str, t: &Target, page_size: u32, index: u32) -> String {
    let mut u = format!(
        "{CURSEFORGE}/mods/search?gameId={CURSEFORGE_GAME_ID}&classId=6&searchFilter={}&gameVersion={}&pageSize={page_size}&index={index}",
        percent_encode(query),
        percent_encode(&t.mc_version)
    );
    if let Some(l) = curseforge_loader_type(t.loader) {
        u.push_str(&format!("&modLoaderType={l}"));
    }
    u
}

pub fn curseforge_files_url(mod_id: u64, t: &Target) -> String {
    let mut u = format!("{CURSEFORGE}/mods/{mod_id}/files?gameVersion={}", percent_encode(&t.mc_version));
    if let Some(l) = curseforge_loader_type(t.loader) {
        u.push_str(&format!("&modLoaderType={l}"));
    }
    u
}

pub fn parse_curseforge_search(text: &str) -> Result<Vec<SearchHit>> {
    let v = json::parse(text)?;
    let data = v.get("data").and_then(|d| d.as_array()).ok_or_else(|| MalesError::Json("CurseForge-Antwort ohne 'data'".into()))?;
    Ok(data
        .iter()
        .filter_map(|m| {
            Some(SearchHit {
                project_id: format!("{}", m.get("id")?.as_i64()?),
                slug: m.str_or("slug", ""),
                title: m.str_or("name", ""),
                description: m.str_or("summary", ""),
                downloads: m.i64_or("downloadCount", 0),
                icon_url: m.get("logo").map(|l| l.str_or("url", "")).unwrap_or_default(),
            })
        })
        .collect())
}

#[derive(Debug, Clone, PartialEq)]
pub struct CurseFile {
    pub id: i64,
    pub display_name: String,
    pub file_name: String,
    /// `None`, wenn der Autor Downloads außerhalb von CurseForge nicht erlaubt: der Nutzer muss die Datei dort holen.
    pub download_url: Option<String>,
    pub sha1: String,
    pub required_mod_ids: Vec<i64>,
}

pub fn parse_curseforge_files(text: &str) -> Result<Vec<CurseFile>> {
    let v = json::parse(text)?;
    let data = v.get("data").and_then(|d| d.as_array()).ok_or_else(|| MalesError::Json("CurseForge-Antwort ohne 'data'".into()))?;
    Ok(data
        .iter()
        .filter_map(|f| {
            let sha1 = f
                .get("hashes")
                .and_then(|h| h.as_array())
                .and_then(|a| a.iter().find(|h| h.i64_or("algo", 0) == 1))
                .map(|h| h.str_or("value", ""))
                .unwrap_or_default();
            let required = f
                .get("dependencies")
                .and_then(|d| d.as_array())
                .map(|a| a.iter().filter(|d| d.i64_or("relationType", 0) == 3).filter_map(|d| d.get("modId").and_then(|m| m.as_i64())).collect())
                .unwrap_or_default();
            Some(CurseFile {
                id: f.get("id")?.as_i64()?,
                display_name: f.str_or("displayName", ""),
                file_name: f.get("fileName")?.as_str()?.to_string(),
                download_url: f.get("downloadUrl").and_then(|u| u.as_str()).map(String::from),
                sha1,
                required_mod_ids: required,
            })
        })
        .collect())
}

// ------------------------------------------------------------------ Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// Attrappe: URL → Antwort. Die JSON-Fixtures sind nach der dokumentierten Modrinth-Struktur NACHGEBAUT,
    /// keine mitgeschnittenen echten Antworten.
    struct FakeHttp {
        map: HashMap<String, Vec<u8>>,
        calls: RefCell<Vec<String>>,
    }
    impl Http for FakeHttp {
        fn get(&self, url: &str) -> Result<Vec<u8>> {
            self.calls.borrow_mut().push(url.to_string());
            self.map.get(url).cloned().ok_or_else(|| MalesError::DownloadFailed { url: url.into(), reason: "404 (Attrappe)".into() })
        }
    }

    fn target() -> Target {
        Target { mc_version: "1.21.1".into(), loader: Loader::Fabric }
    }

    fn version_json(id: &str, project: &str, file: &str, content: &[u8], deps: &str, game: &str, loader: &str) -> String {
        format!(
            r#"{{"id":"{id}","project_id":"{project}","name":"{project} {id}","version_number":"1.0","game_versions":["{game}"],"loaders":["{loader}"],
            "files":[{{"hashes":{{"sha1":"{}"}},"url":"https://cdn.invalid/{file}","filename":"{file}","primary":true,"size":{}}}],
            "dependencies":[{deps}]}}"#,
            sha1_hex(content),
            content.len()
        )
    }

    fn fake(target: &Target) -> FakeHttp {
        let mut map: HashMap<String, Vec<u8>> = HashMap::new();
        let sodium = b"SODIUM-JAR".to_vec();
        let fabric_api = b"FABRIC-API-JAR".to_vec();
        let other = b"OTHER".to_vec();
        map.insert(
            modrinth_versions_url("sodium", target),
            format!("[{}]", version_json("v1", "AANobbMI", "sodium.jar", &sodium, r#"{"project_id":"P_FAPI","dependency_type":"required"},{"project_id":"P_OPT","dependency_type":"optional"}"#, "1.21.1", "fabric")).into_bytes(),
        );
        map.insert(
            modrinth_versions_url("P_FAPI", target),
            format!("[{}]", version_json("f1", "P_FAPI", "fabric-api.jar", &fabric_api, "", "1.21.1", "fabric")).into_bytes(),
        );
        map.insert(
            modrinth_versions_url("badmod", target),
            format!("[{}]", version_json("b1", "P_BAD", "bad.jar", &other, r#"{"project_id":"AANobbMI","dependency_type":"incompatible"}"#, "1.21.1", "fabric")).into_bytes(),
        );
        map.insert(
            modrinth_versions_url("oldmod", target),
            format!("[{}]", version_json("o1", "P_OLD", "old.jar", &other, "", "1.8.9", "forge")).into_bytes(),
        );
        map.insert("https://cdn.invalid/sodium.jar".into(), sodium);
        map.insert("https://cdn.invalid/fabric-api.jar".into(), fabric_api);
        map.insert("https://cdn.invalid/bad.jar".into(), other);
        FakeHttp { map, calls: RefCell::new(vec![]) }
    }

    fn store_with_profile() -> (Store, String) {
        let s = Store::open(&test_dir("mods")).unwrap();
        let p = s.create("Males Survival", "1.21.1", Loader::Fabric).unwrap();
        (s, p.id)
    }

    #[test]
    fn urls_are_encoded() {
        let t = target();
        let u = modrinth_search_url("sodium & co", &t, 20, 0);
        assert!(u.starts_with("https://api.modrinth.com/v2/search?query=sodium%20%26%20co&facets="));
        assert!(u.contains("%22versions%3A1.21.1%22"));
        assert!(u.contains("categories%3Afabric"));
        let q = modrinth_search_url("x", &Target { mc_version: "1.20.1".into(), loader: Loader::Quilt }, 5, 0);
        assert!(q.contains("categories%3Aquilt") && q.contains("categories%3Afabric"));
        assert!(modrinth_versions_url("sodium", &t).contains("loaders=%5B%22fabric%22%5D"));
    }

    #[test]
    fn parses_search_hits() {
        let text = r#"{"hits":[{"project_id":"AANobbMI","slug":"sodium","title":"Sodium","description":"d","downloads":5,"icon_url":"u"},{"x":1}],"total_hits":2}"#;
        let hits = parse_modrinth_search(text).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].slug, "sodium");
        assert!(parse_modrinth_search("{}").is_err());
    }

    #[test]
    fn plan_includes_required_dependency_only() {
        let t = target();
        let http = fake(&t);
        let plan = plan_install(&http, "sodium", &t, &[]).unwrap();
        let names: Vec<_> = plan.items.iter().map(|p| p.entry.file_name.as_str()).collect();
        assert_eq!(names, ["sodium.jar", "fabric-api.jar"]);
        assert!(plan.items[0].entry.explicit && !plan.items[1].entry.explicit);
    }

    #[test]
    fn plan_skips_already_installed() {
        let t = target();
        let http = fake(&t);
        let first = plan_install(&http, "sodium", &t, &[]).unwrap();
        let installed: Vec<ModEntry> = first.items.iter().map(|p| p.entry.clone()).collect();
        let again = plan_install(&http, "sodium", &t, &installed).unwrap();
        assert!(again.items.is_empty());
    }

    #[test]
    fn incompatible_version_is_rejected_with_clear_error() {
        let t = target();
        let http = fake(&t);
        let e = plan_install(&http, "oldmod", &t, &[]).unwrap_err().to_string();
        assert!(e.contains("keine Version für Minecraft 1.21.1"), "{e}");
    }

    #[test]
    fn conflict_detected_in_both_directions() {
        let t = target();
        let http = fake(&t);
        let sodium = plan_install(&http, "sodium", &t, &[]).unwrap().items[0].entry.clone();
        let e = plan_install(&http, "badmod", &t, &[sodium]).unwrap_err();
        assert!(matches!(e, MalesError::ModConflict { .. }), "{e}");
    }

    #[test]
    fn install_writes_files_and_mods_json_and_survives_restart() {
        let (store, id) = store_with_profile();
        let http = fake(&target());
        let entries = install(&store, &id, "sodium", &http).unwrap();
        assert_eq!(entries.len(), 2);
        let dir = store.instance_dir(&id).join("mods");
        assert_eq!(fs::read(dir.join("sodium.jar")).unwrap(), b"SODIUM-JAR");
        // "Neustart": frischer Store auf demselben Ordner
        let reopened = Store::open(store.root()).unwrap();
        let mods = reopened.mods(&id).unwrap();
        assert_eq!(mods.len(), 2);
        assert_eq!(mods[0].sha1, sha1_hex(b"SODIUM-JAR"));
    }

    #[test]
    fn hash_mismatch_aborts_and_cleans_up() {
        let (store, id) = store_with_profile();
        let mut http = fake(&target());
        http.map.insert("https://cdn.invalid/fabric-api.jar".into(), b"MANIPULIERT".to_vec());
        let err = install(&store, &id, "sodium", &http).unwrap_err();
        assert!(matches!(err, MalesError::HashMismatch { .. }), "{err}");
        let dir = store.instance_dir(&id).join("mods");
        assert!(!dir.join("sodium.jar").exists(), "bereits geschriebene Datei muss zurückgerollt werden");
        assert!(store.mods(&id).unwrap().is_empty());
    }

    #[test]
    fn vanilla_profile_rejects_mods() {
        let s = Store::open(&test_dir("vanilla")).unwrap();
        let p = s.create("Plain", "1.21.1", Loader::Vanilla).unwrap();
        let http = fake(&target());
        assert!(matches!(install(&s, &p.id, "sodium", &http), Err(MalesError::ModIncompatible { .. })));
    }

    #[test]
    fn disable_enable_remove_roundtrip() {
        let (store, id) = store_with_profile();
        let http = fake(&target());
        install(&store, &id, "sodium", &http).unwrap();
        let dir = store.instance_dir(&id).join("mods");
        set_enabled(&store, &id, "AANobbMI", false).unwrap();
        assert!(!dir.join("sodium.jar").exists() && dir.join("sodium.jar.disabled").exists());
        assert!(!store.mods(&id).unwrap()[0].enabled);
        // fehlende Abhängigkeit wird erkannt, wenn die Basis-Mod aktiv bleibt und die Dep deaktiviert wird
        set_enabled(&store, &id, "AANobbMI", true).unwrap();
        set_enabled(&store, &id, "P_FAPI", false).unwrap();
        assert_eq!(missing_dependencies(&store.mods(&id).unwrap()), vec![("sodium 1.0".to_string().replace("sodium 1.0", "AANobbMI v1"), "P_FAPI".to_string())]);
        set_enabled(&store, &id, "P_FAPI", true).unwrap();
        let orphans_after = remove(&store, &id, "AANobbMI").unwrap();
        assert_eq!(orphans_after.len(), 1, "Fabric API bleibt als verwaiste Abhängigkeit übrig");
        assert!(!dir.join("sodium.jar").exists());
        assert_eq!(store.mods(&id).unwrap().len(), 1);
    }

    #[test]
    fn filename_traversal_is_blocked() {
        for bad in ["../evil.jar", "a/b.jar", "x.txt", ".jar", "C:evil.jar", "a\\b.jar", ".hidden.jar"] {
            assert!(safe_jar_name(bad).is_err(), "{bad}");
        }
        assert!(safe_jar_name("sodium-fabric-0.5.jar").is_ok());
    }

    #[test]
    fn import_local_mod_checks_zip_header() {
        let (store, id) = store_with_profile();
        let d = test_dir("localjar");
        fs::write(d.join("males-hud.jar"), b"PK\x03\x04 rest").unwrap();
        fs::write(d.join("fake.jar"), b"kein zip").unwrap();
        let e = import_local(&store, &id, &d.join("males-hud.jar"), "males").unwrap();
        assert_eq!(e.source, "males");
        assert!(import_local(&store, &id, &d.join("fake.jar"), "local").is_err());
        assert_eq!(store.mods(&id).unwrap().len(), 1);
    }

    #[test]
    fn update_check_uses_newer_version() {
        let t = target();
        let mut http = fake(&t);
        let new_jar = b"SODIUM-NEW";
        http.map.insert(
            modrinth_versions_url("AANobbMI", &t),
            format!("[{},{}]", version_json("v2", "AANobbMI", "sodium2.jar", new_jar, "", "1.21.1", "fabric"), version_json("v1", "AANobbMI", "sodium.jar", b"SODIUM-JAR", "", "1.21.1", "fabric")).into_bytes(),
        );
        let entry = plan_install(&fake(&t), "sodium", &t, &[]).unwrap().items[0].entry.clone();
        let up = check_update(&http, &entry, &t).unwrap().unwrap();
        assert_eq!(up.id, "v2");
        let mut current = entry.clone();
        current.version_id = "v2".into();
        assert!(check_update(&http, &current, &t).unwrap().is_none());
    }

    #[test]
    fn curseforge_parsing_fixture() {
        // NACHGEBAUT nach der dokumentierten Struktur; gegen die echte API ungetestet.
        let search = r#"{"data":[{"id":306612,"slug":"fabric-api","name":"Fabric API","summary":"s","downloadCount":9,"logo":{"url":"u"}}]}"#;
        let hits = parse_curseforge_search(search).unwrap();
        assert_eq!(hits[0].project_id, "306612");
        let files = r#"{"data":[{"id":1,"displayName":"d","fileName":"a.jar","downloadUrl":null,"hashes":[{"value":"md5x","algo":2},{"value":"sha1x","algo":1}],"dependencies":[{"modId":5,"relationType":3},{"modId":6,"relationType":2}]}]}"#;
        let f = parse_curseforge_files(files).unwrap();
        assert_eq!(f[0].download_url, None);
        assert_eq!(f[0].sha1, "sha1x");
        assert_eq!(f[0].required_mod_ids, vec![5]);
        let u = curseforge_search_url("fabric api", &target(), 20, 0);
        assert!(u.contains("gameId=432") && u.contains("modLoaderType=4") && u.contains("searchFilter=fabric%20api"));
    }
}
