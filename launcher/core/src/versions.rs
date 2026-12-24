//! Minecraft-Versionen: Vergleich, Java-Anforderung, pack_format, Mojang-Manifest, Java-Erkennung.

use crate::errors::{MalesError, Result};
use crate::json;
use std::cmp::Ordering;

#[derive(Debug, Clone)]
pub struct McVersion(pub Vec<u32>);

impl PartialEq for McVersion {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for McVersion {}

impl McVersion {
    /// Akzeptiert Release-Versionen wie `1.8.9`, `1.21`, `26.1`. Snapshots (`24w14a`) werden abgelehnt.
    pub fn parse(s: &str) -> Result<McVersion> {
        let parts: std::result::Result<Vec<u32>, _> = s.trim().split('.').map(|p| p.parse::<u32>()).collect();
        match parts {
            Ok(p) if !p.is_empty() && p.len() <= 4 => Ok(McVersion(p)),
            _ => Err(MalesError::UnknownVersion(s.to_string())),
        }
    }
}

impl Ord for McVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        let n = self.0.len().max(other.0.len());
        for i in 0..n {
            let a = self.0.get(i).copied().unwrap_or(0);
            let b = other.0.get(i).copied().unwrap_or(0);
            match a.cmp(&b) {
                Ordering::Equal => continue,
                o => return o,
            }
        }
        Ordering::Equal
    }
}
impl PartialOrd for McVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Fallback-Tabelle. Maßgeblich ist `javaVersion.majorVersion` aus der Versions-JSON von Mojang (siehe launch.rs).
pub fn java_major_fallback(v: &McVersion) -> u32 {
    let at = |s: &str| McVersion::parse(s).unwrap();
    if *v >= at("1.20.5") {
        21
    } else if *v >= at("1.18") {
        17
    } else if *v >= at("1.17") {
        16
    } else {
        8
    }
}

// ------------------------------------------------------------ pack_format

#[derive(Debug, Clone, PartialEq)]
pub struct PackFormat {
    pub format: u32,
    /// false: Eintrag stammt aus dem Gedächtnis oder die Version liegt hinter der Tabelle
    pub verified: bool,
}

/// `table` ist der Inhalt von shared/pack_formats.tsv.
pub fn pack_format_for(v: &McVersion, table: &str) -> Result<PackFormat> {
    let mut best: Option<(McVersion, u32, bool)> = None;
    let mut last: Option<McVersion> = None;
    for line in table.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 3 {
            return Err(MalesError::PackError(format!("pack_formats.tsv: fehlerhafte Zeile '{line}'")));
        }
        let since = McVersion::parse(cols[0])?;
        let format: u32 = cols[1].parse().map_err(|_| MalesError::PackError(format!("ungültiges Format '{}'", cols[1])))?;
        let ok = cols[2] == "ok";
        if since <= *v && best.as_ref().map_or(true, |(b, _, _)| since >= *b) {
            best = Some((since.clone(), format, ok));
        }
        if last.as_ref().map_or(true, |l| since > *l) {
            last = Some(since);
        }
    }
    match best {
        None => Err(MalesError::UnknownVersion(format!("{:?} (älter als die Tabelle)", v.0))),
        Some((since, format, ok)) => {
            // Liegt die Version hinter dem letzten Tabelleneintrag, kennen wir das echte Format nicht sicher.
            let beyond = last.as_ref().map_or(false, |l| since == *l && v > l && !is_same_release(v, l));
            Ok(PackFormat { format, verified: ok && !beyond })
        }
    }
}

fn is_same_release(a: &McVersion, b: &McVersion) -> bool {
    // 1.21.8 gehört noch zur Zeile 1.21.7, wenn nur die letzte Stelle abweicht
    a.0.len() == b.0.len() && a.0[..a.0.len() - 1] == b.0[..b.0.len() - 1]
}

/// pack.mcmeta für die gegebene Version. Ab 1.20.2 kennt Minecraft zusätzlich min/max_format; wir bleiben
/// beim klassischen Feld `pack_format`, das alle Versionen lesen.
pub fn pack_mcmeta(format: u32, description: &str) -> String {
    json::Value::obj()
        .with(
            "pack",
            json::Value::obj()
                .with("pack_format", json::Value::num(format))
                .with("description", json::Value::str(description)),
        )
        .to_string_pretty()
}

// ------------------------------------------------------------ Mojang-Manifest

#[derive(Debug, Clone, PartialEq)]
pub struct ManifestEntry {
    pub id: String,
    pub kind: String, // release | snapshot | old_beta | old_alpha
    pub url: String,
    pub sha1: String,
}

/// Parst `version_manifest_v2.json`. Struktur laut Mojang: `{ "latest": {...}, "versions": [ {id,type,url,sha1,...} ] }`.
pub fn parse_manifest(text: &str) -> Result<Vec<ManifestEntry>> {
    let v = json::parse(text)?;
    let arr = v
        .get("versions")
        .and_then(|a| a.as_array())
        .ok_or_else(|| MalesError::Json("Manifest ohne 'versions'".into()))?;
    Ok(arr
        .iter()
        .filter_map(|e| {
            Some(ManifestEntry {
                id: e.get("id")?.as_str()?.to_string(),
                kind: e.get("type")?.as_str()?.to_string(),
                url: e.get("url")?.as_str()?.to_string(),
                sha1: e.get("sha1").and_then(|s| s.as_str()).unwrap_or("").to_string(),
            })
        })
        .collect())
}

// ------------------------------------------------------------ Java-Erkennung

/// Liest die Hauptversion aus der Ausgabe von `java -version`.
/// `1.8.0_392` → 8, `17.0.9` → 17, `21` → 21. Zeilen wie "Picked up JAVA_TOOL_OPTIONS" werden ignoriert.
pub fn parse_java_major(output: &str) -> Option<u32> {
    for line in output.lines() {
        if line.starts_with("Picked up") {
            continue;
        }
        if let Some(start) = line.find('"') {
            let rest = &line[start + 1..];
            let end = rest.find('"')?;
            let ver = &rest[..end];
            let mut parts = ver.split(|c| c == '.' || c == '_' || c == '-' || c == '+');
            let first: u32 = parts.next()?.parse().ok()?;
            if first == 1 {
                return parts.next()?.parse().ok();
            }
            return Some(first);
        }
    }
    None
}

pub fn check_java(needed: u32, found: Option<u32>) -> Result<()> {
    match found {
        Some(f) if f >= needed => Ok(()),
        other => Err(MalesError::JavaMissing { needed, found: other }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = include_str!("../../../shared/pack_formats.tsv");

    fn v(s: &str) -> McVersion {
        McVersion::parse(s).unwrap()
    }

    #[test]
    fn ordering() {
        assert!(v("1.8.9") < v("1.13"));
        assert!(v("1.21") == v("1.21.0"));
        assert!(v("1.21.4") > v("1.21.1"));
        assert!(v("26.1") > v("1.21.11"));
        assert!(McVersion::parse("24w14a").is_err());
        assert!(McVersion::parse("").is_err());
    }

    #[test]
    fn java_requirements() {
        assert_eq!(java_major_fallback(&v("1.8.9")), 8);
        assert_eq!(java_major_fallback(&v("1.16.5")), 8);
        assert_eq!(java_major_fallback(&v("1.17.1")), 16);
        assert_eq!(java_major_fallback(&v("1.20.4")), 17);
        assert_eq!(java_major_fallback(&v("1.20.5")), 21);
        assert_eq!(java_major_fallback(&v("1.21.4")), 21);
    }

    #[test]
    fn pack_formats_known_versions() {
        let f = |s: &str| pack_format_for(&v(s), TABLE).unwrap();
        assert_eq!(f("1.8.9"), PackFormat { format: 1, verified: true });
        assert_eq!(f("1.12.2").format, 3);
        assert_eq!(f("1.16.5").format, 6);
        assert_eq!(f("1.20.1").format, 15);
        assert_eq!(f("1.21.1").format, 34);
        assert_eq!(f("1.21.4").format, 46);
        assert_eq!(f("1.21.8").format, 64);
        assert!(f("1.21.8").verified);
    }

    #[test]
    fn pack_format_unverified_beyond_table() {
        let r = pack_format_for(&v("1.21.11"), TABLE).unwrap();
        assert_eq!(r.format, 75);
        assert!(!r.verified);
        let far = pack_format_for(&v("27.2"), TABLE).unwrap();
        assert!(!far.verified, "Versionen hinter der Tabelle dürfen nie als geprüft gelten");
        assert!(pack_format_for(&v("1.5"), TABLE).is_err());
    }

    #[test]
    fn mcmeta_is_valid_json() {
        let s = pack_mcmeta(1, "Males \"PvP\"");
        let j = json::parse(&s).unwrap();
        assert_eq!(j.get("pack").unwrap().get("pack_format").unwrap().as_i64(), Some(1));
        assert_eq!(j.get("pack").unwrap().get("description").unwrap().as_str(), Some("Males \"PvP\""));
    }

    #[test]
    fn manifest_parsing_fixture() {
        // Nachgebautes Fixture nach der dokumentierten Struktur von version_manifest_v2.json (keine echten Daten).
        let fixture = r#"{"latest":{"release":"1.21.4","snapshot":"1.21.4"},
          "versions":[{"id":"1.21.4","type":"release","url":"https://example.invalid/1.21.4.json","sha1":"aa","complianceLevel":1},
                      {"id":"24w14a","type":"snapshot","url":"https://example.invalid/s.json","sha1":"bb"},
                      {"kaputt":true}]}"#;
        let list = parse_manifest(fixture).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, "1.21.4");
        assert_eq!(list[1].kind, "snapshot");
        assert!(parse_manifest("{}").is_err());
    }

    #[test]
    fn java_output_parsing() {
        let real = "Picked up JAVA_TOOL_OPTIONS: -Dx=y\nopenjdk version \"21.0.13.1\" 2026-11-17\nOpenJDK Runtime Environment";
        assert_eq!(parse_java_major(real), Some(21));
        assert_eq!(parse_java_major("java version \"1.8.0_392\"\nJava(TM) SE"), Some(8));
        assert_eq!(parse_java_major("openjdk version \"17\" 2021-09-14"), Some(17));
        assert_eq!(parse_java_major("nicht gefunden"), None);
    }

    #[test]
    fn java_check_messages() {
        assert!(check_java(17, Some(21)).is_ok());
        let e = check_java(17, Some(8)).unwrap_err().to_string();
        assert!(e.contains("zu alt") && e.contains("17"));
        assert!(check_java(8, None).unwrap_err().to_string().contains("kein Java"));
    }
}
