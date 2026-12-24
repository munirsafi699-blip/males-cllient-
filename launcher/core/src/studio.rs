//! Males Texture Studio, Launcher-Seite: Katalog, Pack-Bibliothek, Texturen importieren, Export, Fremd-Pack-Import.
//!
//! Ein Pack ist immer ein ganz normaler, entpackter Resource-Pack-Ordner (pack.mcmeta + assets/...),
//! den Minecraft direkt lesen kann. Zusätzlich liegt `males-studio.json` darin (Metadaten, wird beim Export weggelassen).
//! Das Ingame-Studio (Java, Taste K) arbeitet auf demselben Ordner und nutzt dieselben Dateien aus `shared/`.

use crate::errors::{MalesError, Result};
use crate::fsutil;
use crate::hash::crc32;
use crate::json::{self, Value};
use crate::versions::{pack_format_for, pack_mcmeta, McVersion};
use crate::zip;
use std::fs;
use std::path::{Path, PathBuf};

pub const CATALOG_TSV: &str = include_str!("../../../shared/catalog.tsv");
pub const PACK_FORMATS_TSV: &str = include_str!("../../../shared/pack_formats.tsv");
pub const META_FILE: &str = "males-studio.json";

pub const CATEGORIES: [(&str, &str); 7] = [
    ("swords", "Schwerter"),
    ("weapons", "Waffen"),
    ("shields", "Schilde"),
    ("armor", "Rüstung"),
    ("pvp_items", "Weitere PvP-Items"),
    ("effects", "Effekte & Partikel"),
    ("gui", "GUI & HUD"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct CatalogEntry {
    pub id: String,
    pub category: String,
    pub label: String,
    pub since: McVersion,
    pub until: Option<McVersion>,
    pub verified: bool,
    pub template: String,
}

impl CatalogEntry {
    pub fn applies_to(&self, v: &McVersion) -> bool {
        *v >= self.since && self.until.as_ref().map_or(true, |u| v < u)
    }

    /// Vollständiger Pfad im Pack für diese Minecraft-Version.
    pub fn path_for(&self, v: &McVersion) -> String {
        let flattened = *v >= McVersion::parse("1.13").unwrap();
        let (item, block) = if flattened { ("item", "block") } else { ("items", "blocks") };
        format!("assets/minecraft/textures/{}", self.template.replace("{item}", item).replace("{block}", block))
    }
}

pub fn parse_catalog(tsv: &str) -> Result<Vec<CatalogEntry>> {
    let mut out = Vec::new();
    for (n, line) in tsv.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let c: Vec<&str> = line.split('\t').collect();
        if c.len() != 7 {
            return Err(MalesError::PackError(format!("catalog.tsv Zeile {}: erwartet 7 Spalten, gefunden {}", n + 1, c.len())));
        }
        out.push(CatalogEntry {
            id: c[0].to_string(),
            category: c[1].to_string(),
            label: c[2].to_string(),
            since: McVersion::parse(c[3])?,
            until: if c[4].is_empty() { None } else { Some(McVersion::parse(c[4])?) },
            verified: c[5] == "ok",
            template: c[6].to_string(),
        });
    }
    Ok(out)
}

pub fn catalog_for(tsv: &str, v: &McVersion) -> Result<Vec<CatalogEntry>> {
    Ok(parse_catalog(tsv)?.into_iter().filter(|e| e.applies_to(v)).collect())
}

// ------------------------------------------------------------------ PNG-Prüfung

#[derive(Debug, PartialEq)]
pub struct PngInfo {
    pub width: u32,
    pub height: u32,
}

/// Prüft Signatur, Chunk-Struktur und CRCs (IHDR zuerst, IEND zuletzt). Es wird nichts dekodiert.
pub fn check_png(b: &[u8]) -> Result<PngInfo> {
    let bad = |m: &str| MalesError::PackError(format!("Keine gültige PNG-Datei: {m}"));
    if b.len() < 45 || b[..8] != [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        return Err(bad("Signatur fehlt"));
    }
    let mut p = 8;
    let (mut w, mut h) = (0u32, 0u32);
    let mut first = true;
    loop {
        let len = u32::from_be_bytes(b.get(p..p + 4).ok_or_else(|| bad("abgeschnitten"))?.try_into().unwrap()) as usize;
        let typ = b.get(p + 4..p + 8).ok_or_else(|| bad("abgeschnitten"))?;
        let data = b.get(p + 8..p + 8 + len).ok_or_else(|| bad("abgeschnitten"))?;
        let crc = u32::from_be_bytes(b.get(p + 8 + len..p + 12 + len).ok_or_else(|| bad("abgeschnitten"))?.try_into().unwrap());
        let mut tc = typ.to_vec();
        tc.extend_from_slice(data);
        if crc32(&tc) != crc {
            return Err(bad("Prüfsumme eines Blocks stimmt nicht"));
        }
        if first {
            if typ != b"IHDR" || len != 13 {
                return Err(bad("IHDR fehlt"));
            }
            w = u32::from_be_bytes(data[0..4].try_into().unwrap());
            h = u32::from_be_bytes(data[4..8].try_into().unwrap());
            first = false;
        }
        p += 12 + len;
        if typ == b"IEND" {
            break;
        }
    }
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return Err(bad(&format!("unzulässige Größe {w}×{h} (erlaubt: 1 bis 8192)")));
    }
    Ok(PngInfo { width: w, height: h })
}

// ------------------------------------------------------------------ Pack-Bibliothek

#[derive(Debug, Clone, PartialEq)]
pub struct PackInfo {
    pub slug: String,
    pub name: String,
    pub mc_version: String,
    pub pack_format: u32,
    pub format_verified: bool,
    /// Herkunft bei importierten Packs (URL/Autor) und Lizenzhinweis, leer bei eigenen Packs
    pub source: String,
    pub license: String,
}

impl PackInfo {
    fn to_json(&self) -> Value {
        Value::obj()
            .with("schema", Value::num(1))
            .with("name", Value::str(&self.name))
            .with("mcVersion", Value::str(&self.mc_version))
            .with("packFormat", Value::num(self.pack_format))
            .with("formatVerified", Value::Bool(self.format_verified))
            .with("source", Value::str(&self.source))
            .with("license", Value::str(&self.license))
    }
}

fn read_info(root: &Path, slug: &str) -> Result<PackInfo> {
    fsutil::safe_relative(slug)?;
    let p = root.join(slug).join(META_FILE);
    let v = json::parse(&fs::read_to_string(&p).map_err(|_| MalesError::PackError(format!("Pack '{slug}' nicht gefunden.")))?)?;
    Ok(PackInfo {
        slug: slug.to_string(),
        name: v.str_or("name", slug),
        mc_version: v.str_or("mcVersion", ""),
        pack_format: v.i64_or("packFormat", 0) as u32,
        format_verified: v.bool_or("formatVerified", false),
        source: v.str_or("source", ""),
        license: v.str_or("license", ""),
    })
}

fn write_info(root: &Path, info: &PackInfo) -> Result<()> {
    fsutil::atomic_write(&root.join(&info.slug).join(META_FILE), info.to_json().to_string_pretty().as_bytes())
}

pub fn list_packs(root: &Path) -> Result<Vec<PackInfo>> {
    let mut out = Vec::new();
    if !root.exists() {
        return Ok(out);
    }
    for e in fs::read_dir(root)? {
        let e = e?;
        if e.file_type()?.is_dir() {
            if let Ok(i) = read_info(root, &e.file_name().to_string_lossy()) {
                out.push(i);
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

pub fn get_pack(root: &Path, slug: &str) -> Result<PackInfo> {
    read_info(root, slug)
}

fn name_taken(root: &Path, name: &str) -> bool {
    list_packs(root).map(|l| l.iter().any(|p| p.name.to_lowercase() == name.to_lowercase())).unwrap_or(false)
}

pub fn create_pack(root: &Path, name: &str, mc_version: &str) -> Result<PackInfo> {
    let name = fsutil::validate_display_name(name)?;
    if name_taken(root, &name) {
        return Err(MalesError::PackError(format!("Ein Pack namens '{name}' gibt es schon.")));
    }
    let v = McVersion::parse(mc_version)?;
    let pf = pack_format_for(&v, PACK_FORMATS_TSV)?;
    let slug = fsutil::unique_dir_name(root, &fsutil::slugify(&name));
    let dir = root.join(&slug);
    fs::create_dir_all(dir.join("assets/minecraft/textures"))?;
    fsutil::atomic_write(&dir.join("pack.mcmeta"), pack_mcmeta(pf.format, &format!("{name} · Males Texture Studio")).as_bytes())?;
    let info = PackInfo { slug, name, mc_version: mc_version.to_string(), pack_format: pf.format, format_verified: pf.verified, source: String::new(), license: String::new() };
    write_info(root, &info)?;
    Ok(info)
}

pub fn rename_pack(root: &Path, slug: &str, new_name: &str) -> Result<PackInfo> {
    let mut info = read_info(root, slug)?;
    let name = fsutil::validate_display_name(new_name)?;
    if info.name.to_lowercase() != name.to_lowercase() && name_taken(root, &name) {
        return Err(MalesError::PackError(format!("Ein Pack namens '{name}' gibt es schon.")));
    }
    info.name = name;
    // Der Ordnername (slug) bleibt stabil, damit Profile, die das Pack nutzen, nicht kaputtgehen.
    fsutil::atomic_write(&root.join(slug).join("pack.mcmeta"), pack_mcmeta(info.pack_format, &format!("{} · Males Texture Studio", info.name)).as_bytes())?;
    write_info(root, &info)?;
    Ok(info)
}

pub fn duplicate_pack(root: &Path, slug: &str, new_name: &str) -> Result<PackInfo> {
    let src = read_info(root, slug)?;
    let name = fsutil::validate_display_name(new_name)?;
    if name_taken(root, &name) {
        return Err(MalesError::PackError(format!("Ein Pack namens '{name}' gibt es schon.")));
    }
    let new_slug = fsutil::unique_dir_name(root, &fsutil::slugify(&name));
    fsutil::copy_dir(&root.join(slug), &root.join(&new_slug), &[])?;
    let info = PackInfo { slug: new_slug, name: name.clone(), ..src };
    fsutil::atomic_write(&root.join(&info.slug).join("pack.mcmeta"), pack_mcmeta(info.pack_format, &format!("{name} · Males Texture Studio")).as_bytes())?;
    write_info(root, &info)?;
    Ok(info)
}

/// Löscht ein Pack, legt vorher aber eine Kopie in `backups_root` ab.
pub fn delete_pack(root: &Path, slug: &str, backups_root: &Path) -> Result<()> {
    read_info(root, slug)?;
    fsutil::snapshot(&root.join(slug), backups_root, &format!("pack-{slug}"), &[])?;
    fs::remove_dir_all(root.join(slug))?;
    Ok(())
}

// ------------------------------------------------------------------ Texturen

#[derive(Debug, PartialEq)]
pub struct ImportResult {
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub warnings: Vec<String>,
}

fn find_entry(info: &PackInfo, item_id: &str) -> Result<(CatalogEntry, McVersion)> {
    let v = McVersion::parse(&info.mc_version)?;
    let entry = catalog_for(CATALOG_TSV, &v)?
        .into_iter()
        .find(|e| e.id == item_id)
        .ok_or_else(|| MalesError::PackError(format!("'{item_id}' gibt es in Minecraft {} nicht.", info.mc_version)))?;
    Ok((entry, v))
}

pub fn import_texture(root: &Path, slug: &str, item_id: &str, png: &[u8]) -> Result<ImportResult> {
    let info = read_info(root, slug)?;
    let (entry, v) = find_entry(&info, item_id)?;
    let png_info = check_png(png)?;
    let mut warnings = Vec::new();
    if matches!(entry.category.as_str(), "swords" | "weapons" | "armor" | "pvp_items") && entry.template.starts_with("{item}") {
        if png_info.width != png_info.height {
            warnings.push(format!("Die Textur ist nicht quadratisch ({}×{}); Minecraft kann sie sonst verzerrt oder als Animation darstellen.", png_info.width, png_info.height));
        } else if !png_info.width.is_power_of_two() {
            warnings.push(format!("{0}×{0} ist keine Zweierpotenz (16, 32, 64 …); manche Grafikkarten oder Mods zeigen sie fehlerhaft.", png_info.width));
        }
    }
    if !entry.verified {
        warnings.push("Dieser Pfad ist noch nicht gegen das Spiel geprüft. Sieh ingame nach, ob die Textur wirkt (Katalog-Prüfer: tools/verify_catalog.py).".into());
    }
    let path = entry.path_for(&v);
    fsutil::atomic_write(&root.join(slug).join(fsutil::safe_relative(&path)?), png)?;
    Ok(ImportResult { path, width: png_info.width, height: png_info.height, warnings })
}

pub fn remove_texture(root: &Path, slug: &str, item_id: &str) -> Result<bool> {
    let info = read_info(root, slug)?;
    let (entry, v) = find_entry(&info, item_id)?;
    let p = root.join(slug).join(fsutil::safe_relative(&entry.path_for(&v))?);
    if p.exists() {
        fs::remove_file(p)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

pub fn read_texture(root: &Path, slug: &str, item_id: &str) -> Result<Option<Vec<u8>>> {
    let info = read_info(root, slug)?;
    let (entry, v) = find_entry(&info, item_id)?;
    let p = root.join(slug).join(fsutil::safe_relative(&entry.path_for(&v))?);
    Ok(if p.exists() { Some(fs::read(p)?) } else { None })
}

#[derive(Debug, Clone, PartialEq)]
pub struct SlotStatus {
    pub entry: CatalogEntry,
    pub path: String,
    pub present: bool,
}

/// Alle Slots der Pack-Version mit Angabe, ob schon eine Textur vorhanden ist.
pub fn slots(root: &Path, slug: &str) -> Result<Vec<SlotStatus>> {
    let info = read_info(root, slug)?;
    let v = McVersion::parse(&info.mc_version)?;
    Ok(catalog_for(CATALOG_TSV, &v)?
        .into_iter()
        .map(|e| {
            let path = e.path_for(&v);
            let present = root.join(slug).join(&path).exists();
            SlotStatus { entry: e, path, present }
        })
        .collect())
}

// ------------------------------------------------------------------ Export / Import

/// Erzeugt eine echte Resource-Pack-ZIP (pack.mcmeta im Wurzelverzeichnis).
pub fn export_zip(root: &Path, slug: &str, dest: &Path) -> Result<PathBuf> {
    let info = read_info(root, slug)?;
    if !root.join(slug).join("pack.mcmeta").exists() {
        return Err(MalesError::PackError("pack.mcmeta fehlt, das Pack ist beschädigt.".into()));
    }
    let file = if dest.is_dir() { dest.join(format!("{}.zip", fsutil::slugify(&info.name))) } else { dest.to_path_buf() };
    zip::zip_dir_skipping(&root.join(slug), &file, &[META_FILE])?;
    Ok(file)
}

/// Importiert ein fertiges Pack (ZIP). Der Nutzer gibt Herkunft und Lizenz an, damit nachvollziehbar bleibt,
/// woher ein Fremd-Pack stammt. Es werden keine Packs mitgeliefert oder automatisch geladen.
pub fn import_pack_zip(root: &Path, bytes: &[u8], name: &str, mc_version: &str, source: &str, license: &str) -> Result<PackInfo> {
    let name = fsutil::validate_display_name(name)?;
    if name_taken(root, &name) {
        return Err(MalesError::PackError(format!("Ein Pack namens '{name}' gibt es schon.")));
    }
    let v = McVersion::parse(mc_version)?;
    let entries = zip::read_all(bytes)?;
    // pack.mcmeta im Wurzelverzeichnis oder genau eine Ebene tiefer (häufig bei heruntergeladenen Packs)
    let prefix = if entries.iter().any(|e| e.name == "pack.mcmeta") {
        String::new()
    } else {
        let hit = entries.iter().find(|e| e.name.ends_with("/pack.mcmeta") && e.name.matches('/').count() == 1);
        match hit {
            Some(e) => e.name.trim_end_matches("pack.mcmeta").to_string(),
            None => return Err(MalesError::PackError("In der ZIP wurde keine pack.mcmeta gefunden. Das ist kein Resource Pack.".into())),
        }
    };
    let slug = fsutil::unique_dir_name(root, &fsutil::slugify(&name));
    let dir = root.join(&slug);
    let result = (|| -> Result<()> {
        for e in &entries {
            if let Some(rel) = e.name.strip_prefix(&prefix) {
                if rel.is_empty() || rel == META_FILE {
                    continue;
                }
                fsutil::atomic_write(&dir.join(fsutil::safe_relative(rel).map_err(|_| MalesError::PackError(format!("Unsicherer Pfad im Archiv: {}", e.name)))?), &e.data)?;
            }
        }
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&dir);
        return Err(e);
    }
    let mcmeta = json::parse(&fs::read_to_string(dir.join("pack.mcmeta")).unwrap_or_default());
    let declared = mcmeta.ok().and_then(|m| m.get("pack").and_then(|p| p.get("pack_format")).and_then(|f| f.as_i64())).unwrap_or(0) as u32;
    let expected = pack_format_for(&v, PACK_FORMATS_TSV)?;
    let info = PackInfo { slug, name, mc_version: mc_version.to_string(), pack_format: if declared > 0 { declared } else { expected.format }, format_verified: declared == expected.format && expected.verified, source: source.to_string(), license: license.to_string() };
    write_info(root, &info)?;
    Ok(info)
}

/// Legt aus einer Vorlage (Ordner mit `template.json` + `<catalog-id>.png`) ein neues Pack für `mc_version` an.
/// Texturen, die es in dieser Version nicht gibt (z. B. Netherite in 1.8.9), werden übersprungen und gemeldet.
pub fn create_from_template(root: &Path, template_dir: &Path, name: &str, mc_version: &str) -> Result<(PackInfo, Vec<String>)> {
    let meta = json::parse(&fs::read_to_string(template_dir.join("template.json")).map_err(|_| MalesError::PackError("Vorlage ohne template.json".into()))?)?;
    let ids: Vec<String> = meta.get("textures").and_then(|t| t.as_array()).map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default();
    let info = create_pack(root, name, mc_version)?;
    let mut skipped = Vec::new();
    for id in ids {
        fsutil::safe_relative(&id)?;
        let bytes = fs::read(template_dir.join(format!("{id}.png"))).map_err(|_| MalesError::PackError(format!("Vorlage: {id}.png fehlt")))?;
        if import_texture(root, &info.slug, &id, &bytes).is_err() {
            skipped.push(id);
        }
    }
    Ok((info, skipped))
}

// ------------------------------------------------------------------ Tests

#[cfg(test)]
pub fn test_png(w: u32, h: u32) -> Vec<u8> {
    fn chunk(typ: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut c = (data.len() as u32).to_be_bytes().to_vec();
        let mut td = typ.to_vec();
        td.extend_from_slice(data);
        c.extend_from_slice(&td);
        c.extend_from_slice(&crc32(&td).to_be_bytes());
        c
    }
    let mut raw = Vec::new();
    for _ in 0..h {
        raw.push(0);
        raw.extend(std::iter::repeat(200u8).take(w as usize * 4));
    }
    // zlib mit gespeicherten Blöcken
    let mut z = vec![0x78, 0x01];
    let mut chunks = raw.chunks(65535).peekable();
    while let Some(c) = chunks.next() {
        z.push(if chunks.peek().is_none() { 1 } else { 0 });
        z.extend_from_slice(&(c.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(c.len() as u16)).to_le_bytes());
        z.extend_from_slice(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for x in &raw {
        a = (a + *x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    png.extend(chunk(b"IHDR", &ihdr));
    png.extend(chunk(b"IDAT", &z));
    png.extend(chunk(b"IEND", &[]));
    png
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    fn v(s: &str) -> McVersion {
        McVersion::parse(s).unwrap()
    }

    #[test]
    fn catalog_parses_and_has_all_seven_categories() {
        let all = parse_catalog(CATALOG_TSV).unwrap();
        assert!(all.len() > 100);
        for (cat, _) in CATEGORIES {
            assert!(all.iter().any(|e| e.category == cat), "Kategorie {cat} ohne Einträge");
        }
    }

    #[test]
    fn no_duplicate_paths_or_overlapping_ranges_per_id() {
        let all = parse_catalog(CATALOG_TSV).unwrap();
        for a in &all {
            for b in &all {
                if std::ptr::eq(a, b) || a.id != b.id {
                    continue;
                }
                // Bereiche gleicher ID dürfen sich nicht überlappen, sonst wäre der Pfad mehrdeutig
                let a_end = a.until.clone().unwrap_or(McVersion(vec![9999]));
                let b_end = b.until.clone().unwrap_or(McVersion(vec![9999]));
                let overlap = a.since < b_end && b.since < a_end;
                assert!(!overlap, "Überlappung bei {}: {:?} / {:?}", a.id, a.since, b.since);
            }
        }
    }

    #[test]
    fn version_dependent_paths() {
        let get = |id: &str, ver: &str| {
            let vv = v(ver);
            catalog_for(CATALOG_TSV, &vv).unwrap().into_iter().find(|e| e.id == id).map(|e| e.path_for(&vv))
        };
        assert_eq!(get("diamond_sword", "1.8.9").unwrap(), "assets/minecraft/textures/items/diamond_sword.png");
        assert_eq!(get("diamond_sword", "1.21.4").unwrap(), "assets/minecraft/textures/item/diamond_sword.png");
        assert_eq!(get("gold_sword", "1.8.9").unwrap(), "assets/minecraft/textures/items/gold_sword.png");
        assert_eq!(get("gold_sword", "1.20.1").unwrap(), "assets/minecraft/textures/item/golden_sword.png");
        assert_eq!(get("diamond_worn_1", "1.21.1").unwrap(), "assets/minecraft/textures/models/armor/diamond_layer_1.png");
        assert_eq!(get("diamond_worn_1", "1.21.4").unwrap(), "assets/minecraft/textures/entity/equipment/humanoid/diamond.png");
        assert_eq!(get("diamond_worn_2", "1.21.4").unwrap(), "assets/minecraft/textures/entity/equipment/humanoid_leggings/diamond.png");
    }

    #[test]
    fn items_that_do_not_exist_yet_are_hidden() {
        let ids = |ver: &str| -> Vec<String> { catalog_for(CATALOG_TSV, &v(ver)).unwrap().into_iter().map(|e| e.id).collect() };
        let old = ids("1.8.9");
        for missing in ["mace", "trident", "crossbow", "totem", "netherite_sword", "shield_base", "enchanted_golden_apple"] {
            assert!(!old.contains(&missing.to_string()), "{missing} darf in 1.8.9 nicht angeboten werden");
        }
        let new = ids("1.21.1");
        for present in ["mace", "trident", "crossbow", "totem", "netherite_sword", "shield_base", "enchanted_golden_apple"] {
            assert!(new.contains(&present.to_string()), "{present} fehlt in 1.21.1");
        }
        assert!(!ids("1.20.1").contains(&"mace".to_string()), "Mace gibt es erst ab 1.21");
    }

    #[test]
    fn png_check_accepts_valid_rejects_broken() {
        let png = test_png(16, 16);
        assert_eq!(check_png(&png).unwrap(), PngInfo { width: 16, height: 16 });
        assert!(check_png(b"GIF89a....").is_err());
        let mut broken = png.clone();
        broken[40] ^= 0x55;
        assert!(check_png(&broken).is_err(), "CRC-Fehler muss auffallen");
        assert!(check_png(&png[..png.len() - 5]).is_err());
        assert!(check_png(&test_png(9000, 1)).is_err());
    }

    #[test]
    fn create_import_status_export_flow() {
        let d = test_dir("studio");
        let root = d.join("resourcepacks");
        let info = create_pack(&root, "Males 16x PvP", "1.8.9").unwrap();
        assert_eq!(info.pack_format, 1);
        assert!(info.format_verified);
        assert!(create_pack(&root, "males 16x pvp", "1.8.9").is_err(), "Namen sind nicht groß/klein-sensitiv eindeutig");

        let r = import_texture(&root, &info.slug, "diamond_sword", &test_png(16, 16)).unwrap();
        assert_eq!(r.path, "assets/minecraft/textures/items/diamond_sword.png");
        assert!(r.warnings.is_empty());
        let w = import_texture(&root, &info.slug, "iron_sword", &test_png(16, 12)).unwrap();
        assert!(w.warnings[0].contains("nicht quadratisch"));
        assert!(import_texture(&root, &info.slug, "mace", &test_png(16, 16)).is_err(), "Mace gibt es in 1.8.9 nicht");
        assert!(import_texture(&root, &info.slug, "diamond_sword", b"kein png").is_err());

        let st = slots(&root, &info.slug).unwrap();
        assert!(st.iter().find(|s| s.entry.id == "diamond_sword").unwrap().present);
        assert!(!st.iter().find(|s| s.entry.id == "stone_sword").unwrap().present);

        let out = export_zip(&root, &info.slug, &d.join("out.zip")).unwrap();
        let entries = zip::read_all(&fs::read(&out).unwrap()).unwrap();
        assert_eq!(entries[0].name, "pack.mcmeta");
        assert!(entries.iter().any(|e| e.name == "assets/minecraft/textures/items/diamond_sword.png"));
        assert!(!entries.iter().any(|e| e.name == META_FILE), "interne Metadaten gehören nicht ins Export-Pack");
        let mcmeta = json::parse(std::str::from_utf8(&entries[0].data).unwrap()).unwrap();
        assert_eq!(mcmeta.get("pack").unwrap().get("pack_format").unwrap().as_i64(), Some(1));
    }

    #[test]
    fn rename_keeps_slug_and_updates_mcmeta() {
        let root = test_dir("rename").join("rp");
        let a = create_pack(&root, "Males Red PvP", "1.21.1").unwrap();
        let b = create_pack(&root, "Males Blue PvP", "1.21.1").unwrap();
        let r = rename_pack(&root, &a.slug, "Males Crimson").unwrap();
        assert_eq!(r.slug, a.slug);
        assert!(fs::read_to_string(root.join(&a.slug).join("pack.mcmeta")).unwrap().contains("Males Crimson"));
        assert!(rename_pack(&root, &a.slug, &b.name).is_err());
        assert_eq!(list_packs(&root).unwrap().len(), 2);
    }

    #[test]
    fn duplicate_is_independent() {
        let root = test_dir("dup").join("rp");
        let a = create_pack(&root, "Base", "1.21.1").unwrap();
        import_texture(&root, &a.slug, "diamond_sword", &test_png(16, 16)).unwrap();
        let b = duplicate_pack(&root, &a.slug, "Base Copy").unwrap();
        assert!(read_texture(&root, &b.slug, "diamond_sword").unwrap().is_some());
        remove_texture(&root, &b.slug, "diamond_sword").unwrap();
        assert!(read_texture(&root, &a.slug, "diamond_sword").unwrap().is_some(), "Original darf unberührt bleiben");
    }

    #[test]
    fn delete_keeps_backup() {
        let d = test_dir("del");
        let root = d.join("rp");
        let a = create_pack(&root, "Weg damit", "1.8.9").unwrap();
        delete_pack(&root, &a.slug, &d.join("backups")).unwrap();
        assert!(!root.join(&a.slug).exists());
        assert_eq!(fsutil::list_snapshots(&d.join("backups"), &format!("pack-{}", a.slug)).unwrap().len(), 1);
    }

    #[test]
    fn import_foreign_zip_with_nested_folder_and_provenance() {
        let root = test_dir("imp").join("rp");
        let bytes = include_bytes!("../tests/fixtures/deflate.zip");
        let info = import_pack_zip(&root, bytes, "Fremdes Pack", "1.8.9", "https://example.invalid/pack", "CC-BY 4.0 (Beispiel)").unwrap();
        assert_eq!(info.pack_format, 1);
        assert_eq!(get_pack(&root, &info.slug).unwrap().license, "CC-BY 4.0 (Beispiel)");
        assert!(root.join(&info.slug).join("pack.mcmeta").exists());
        // ZIP ohne pack.mcmeta
        let mut w = zip::ZipWriter::new();
        w.add("readme.txt", b"x").unwrap();
        assert!(import_pack_zip(&root, &w.finish(), "Kein Pack", "1.8.9", "", "").is_err());
        assert!(!root.join("kein-pack").exists());
        // Zip-Slip
        assert!(import_pack_zip(&root, include_bytes!("../tests/fixtures/zipslip.zip"), "Boese", "1.8.9", "", "").is_err());
        assert!(!root.join("boese").exists(), "fehlgeschlagener Import hinterlässt keinen Rest");
    }

    #[test]
    fn template_creates_working_packs_for_old_and_new_versions() {
        let tpl = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/males-red-pvp");
        let d = test_dir("tpl");
        let (old, skipped_old) = create_from_template(&d.join("rp"), &tpl, "Males Red PvP", "1.8.9").unwrap();
        assert_eq!(skipped_old, vec!["netherite_sword".to_string()], "Netherite gibt es in 1.8.9 nicht");
        assert!(d.join("rp").join(&old.slug).join("assets/minecraft/textures/items/diamond_sword.png").exists());
        let (new, skipped_new) = create_from_template(&d.join("rp"), &tpl, "Males Red PvP neu", "1.21.4").unwrap();
        assert!(skipped_new.is_empty());
        assert!(d.join("rp").join(&new.slug).join("assets/minecraft/textures/item/netherite_sword.png").exists());
        // Export für die manuelle Gegenprüfung mit Python (CI-Skript tools/verify_export.py)
        if let Ok(out) = std::env::var("MALES_EXPORT_DIR") {
            export_zip(&d.join("rp"), &old.slug, &Path::new(&out).join("red-1.8.9.zip")).unwrap();
            export_zip(&d.join("rp"), &new.slug, &Path::new(&out).join("red-1.21.4.zip")).unwrap();
        }
    }
}
