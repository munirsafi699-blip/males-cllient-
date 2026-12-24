//! Minecraft-Start: Versions-JSON auswerten (alt und neu), Bibliotheken, Classpath, Argumente, Downloads, Natives.
//!
//! Alles hier arbeitet auf dem Mojang-Versions-JSON-Format. Fabric/Forge-Profile erben per `inheritsFrom`
//! und werden mit `merge_version_json` zusammengeführt. Der Aufruf von `java` selbst passiert in src-tauri.

use crate::errors::{MalesError, Result};
use crate::fsutil;
use crate::hash::sha1_hex;
use crate::json::Value;
use crate::mods::Http;
use crate::profile::{Profile, Settings};
use crate::versions::{java_major_fallback, McVersion};
use crate::zip;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    Linux,
    MacOs,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(target_os = "windows") {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else {
            Os::Linux
        }
    }
    fn mojang_name(self) -> &'static str {
        match self {
            Os::Windows => "windows",
            Os::Linux => "linux",
            Os::MacOs => "osx",
        }
    }
    pub fn classpath_separator(self) -> &'static str {
        if self == Os::Windows { ";" } else { ":" }
    }
}

fn io(m: String) -> MalesError {
    MalesError::Io(m)
}

// ------------------------------------------------------------------ Regeln

/// Mojang-Regeln: Standard ist "verboten", die letzte zutreffende Regel entscheidet.
/// `features` sind die aktiven Feature-Flags (z. B. "has_custom_resolution").
pub fn rules_allow(rules: Option<&Value>, os: Os, features: &[&str]) -> bool {
    let Some(arr) = rules.and_then(|r| r.as_array()) else { return true };
    if arr.is_empty() {
        return true;
    }
    let mut allowed = false;
    for r in arr {
        let os_ok = match r.get("os") {
            Some(o) => o.get("name").and_then(|n| n.as_str()).map_or(true, |n| n == os.mojang_name()),
            None => true,
        };
        let feat_ok = match r.get("features") {
            Some(Value::Obj(items)) => items.iter().all(|(k, v)| features.contains(&k.as_str()) == v.as_bool().unwrap_or(false)),
            _ => true,
        };
        if os_ok && feat_ok {
            allowed = r.str_or("action", "allow") == "allow";
        }
    }
    allowed
}

// ------------------------------------------------------------------ Bibliotheken

#[derive(Debug, Clone, PartialEq)]
pub struct LibFile {
    pub name: String,
    /// relativ zum libraries-Ordner
    pub path: String,
    pub url: String,
    pub sha1: String,
    pub size: u64,
    /// alte Natives-Jars, die entpackt statt auf den Classpath gelegt werden
    pub native: bool,
    pub extract_excludes: Vec<String>,
}

/// `group:artifact:version[:classifier][@ext]` → Maven-Pfad
pub fn maven_path(name: &str) -> Result<String> {
    let (coords, ext) = name.split_once('@').unwrap_or((name, "jar"));
    let p: Vec<&str> = coords.split(':').collect();
    if p.len() < 3 || p.iter().any(|s| s.is_empty() || s.contains("..") || s.contains('/') || s.contains('\\')) {
        return Err(io(format!("Ungültiger Bibliotheksname: {name}")));
    }
    let (g, a, v) = (p[0].replace('.', "/"), p[1], p[2]);
    let cls = p.get(3).map(|c| format!("-{c}")).unwrap_or_default();
    Ok(format!("{g}/{a}/{v}/{a}-{v}{cls}.{ext}"))
}

pub fn libraries(version: &Value, os: Os, features: &[&str]) -> Result<Vec<LibFile>> {
    let mut out = Vec::new();
    for lib in version.get("libraries").and_then(|l| l.as_array()).cloned().unwrap_or_default() {
        if !rules_allow(lib.get("rules"), os, features) {
            continue;
        }
        let name = lib.str_or("name", "");
        let downloads = lib.get("downloads");
        let excludes: Vec<String> = lib
            .get("extract")
            .and_then(|e| e.get("exclude"))
            .and_then(|e| e.as_array())
            .map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect())
            .unwrap_or_default();

        // Altes Natives-Format: natives { windows: "natives-windows" } + downloads.classifiers
        if let Some(classifier) = lib.get("natives").and_then(|n| n.get(os.mojang_name())).and_then(|c| c.as_str()) {
            let classifier = classifier.replace("${arch}", "64");
            if let Some(f) = downloads.and_then(|d| d.get("classifiers")).and_then(|c| c.get(&classifier)) {
                out.push(LibFile {
                    name: format!("{name}:{classifier}"),
                    path: f.str_or("path", &maven_path(&format!("{name}:{classifier}"))?),
                    url: f.str_or("url", ""),
                    sha1: f.str_or("sha1", ""),
                    size: f.i64_or("size", 0) as u64,
                    native: true,
                    extract_excludes: excludes.clone(),
                });
            }
        }
        if let Some(a) = downloads.and_then(|d| d.get("artifact")) {
            out.push(LibFile {
                name: name.clone(),
                path: a.str_or("path", &maven_path(&name)?),
                url: a.str_or("url", ""),
                sha1: a.str_or("sha1", ""),
                size: a.i64_or("size", 0) as u64,
                native: false,
                extract_excludes: vec![],
            });
        } else if lib.get("natives").is_none() && !name.is_empty() {
            // Fabric/Forge-Stil: nur Name (+ optional Repository-URL)
            let path = maven_path(&name)?;
            let base = lib.str_or("url", "https://libraries.minecraft.net/");
            let base = if base.ends_with('/') { base } else { format!("{base}/") };
            out.push(LibFile { name: name.clone(), url: format!("{base}{path}"), path, sha1: lib.str_or("sha1", ""), size: lib.i64_or("size", 0) as u64, native: false, extract_excludes: vec![] });
        }
    }
    Ok(out)
}

pub fn client_download(version: &Value) -> Option<LibFile> {
    let c = version.get("downloads")?.get("client")?;
    let id = version.str_or("id", "client");
    Some(LibFile { name: format!("client {id}"), path: format!("versions/{id}/{id}.jar"), url: c.str_or("url", ""), sha1: c.str_or("sha1", ""), size: c.i64_or("size", 0) as u64, native: false, extract_excludes: vec![] })
}

/// Führt ein Loader-Profil (Fabric/Forge, `inheritsFrom`) mit seiner Vanilla-Basis zusammen.
pub fn merge_version_json(parent: &Value, child: &Value) -> Value {
    let mut merged = parent.clone();
    let Value::Obj(items) = child else { return merged };
    for (k, v) in items {
        match k.as_str() {
            "inheritsFrom" => {}
            "libraries" => {
                let mut libs = v.as_array().cloned().unwrap_or_default();
                let key = |l: &Value| {
                    let n = l.str_or("name", "");
                    let p: Vec<&str> = n.split(':').collect();
                    if p.len() >= 2 { format!("{}:{}:{}", p[0], p[1], p.get(3).unwrap_or(&"")) } else { n }
                };
                let child_keys: Vec<String> = libs.iter().map(&key).collect();
                for l in parent.get("libraries").and_then(|l| l.as_array()).cloned().unwrap_or_default() {
                    if !child_keys.contains(&key(&l)) {
                        libs.push(l);
                    }
                }
                merged.set("libraries", Value::Arr(libs));
            }
            "arguments" => {
                let mut args = parent.get("arguments").cloned().unwrap_or_else(Value::obj);
                for part in ["jvm", "game"] {
                    let mut list = parent.get("arguments").and_then(|a| a.get(part)).and_then(|a| a.as_array()).cloned().unwrap_or_default();
                    list.extend(v.get(part).and_then(|a| a.as_array()).cloned().unwrap_or_default());
                    args.set(part, Value::Arr(list));
                }
                merged.set("arguments", args);
            }
            other => merged.set(other, v.clone()),
        }
    }
    merged
}

// ------------------------------------------------------------------ Start-Befehl

pub struct LaunchInput<'a> {
    pub version: &'a Value,
    pub profile: &'a Profile,
    pub settings: &'a Settings,
    pub java: &'a str,
    pub game_dir: &'a Path,
    pub libraries_dir: &'a Path,
    pub assets_dir: &'a Path,
    pub natives_dir: &'a Path,
    pub versions_dir: &'a Path,
    pub player_name: &'a str,
    pub uuid: &'a str,
    pub access_token: &'a str,
    pub os: Os,
    /// zusätzliche -D-Systemeigenschaften, z. B. ("males.profile", id)
    pub system_props: Vec<(String, String)>,
    pub window: Option<(u32, u32)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LaunchSpec {
    pub java: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub java_major: u32,
}

impl LaunchSpec {
    /// Für Logs und Fehlermeldungen: Zugriffstoken wird nie angezeigt.
    pub fn display_redacted(&self, token: &str) -> String {
        let all = format!("{} {}", self.java, self.args.join(" "));
        if token.is_empty() { all } else { all.replace(token, "***") }
    }
}

fn expand(s: &str, vars: &[(&str, String)]) -> Result<String> {
    let mut out = s.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("${{{k}}}"), v);
    }
    if let Some(i) = out.find("${") {
        let rest: String = out[i..].chars().take(40).collect();
        return Err(io(format!("Unbekannter Platzhalter im Start-Argument: {rest}")));
    }
    Ok(out)
}

fn collect_args(list: Option<&Value>, os: Os, features: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for item in list.and_then(|l| l.as_array()).cloned().unwrap_or_default() {
        match &item {
            Value::Str(s) => out.push(s.clone()),
            Value::Obj(_) => {
                if !rules_allow(item.get("rules"), os, features) {
                    continue;
                }
                match item.get("value") {
                    Some(Value::Str(s)) => out.push(s.clone()),
                    Some(Value::Arr(a)) => out.extend(a.iter().filter_map(|s| s.as_str().map(String::from))),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}

pub fn build_launch(i: &LaunchInput) -> Result<LaunchSpec> {
    let v = i.version;
    let features: Vec<&str> = if i.window.is_some() { vec!["has_custom_resolution"] } else { vec![] };
    let libs = libraries(v, i.os, &features)?;
    let sep = i.os.classpath_separator();
    let version_id = v.str_or("id", &i.profile.mc_version);
    let client_jar = i.versions_dir.join(&version_id).join(format!("{version_id}.jar"));
    let mut cp: Vec<String> = libs.iter().filter(|l| !l.native).map(|l| i.libraries_dir.join(&l.path).to_string_lossy().into_owned()).collect();
    cp.push(client_jar.to_string_lossy().into_owned());
    let classpath = cp.join(sep);

    let asset_index = v.get("assetIndex").map(|a| a.str_or("id", "")).filter(|s| !s.is_empty()).unwrap_or_else(|| v.str_or("assets", "legacy"));
    let (w, h) = i.window.unwrap_or((854, 480));
    let vars: Vec<(&str, String)> = vec![
        ("auth_player_name", i.player_name.into()),
        ("version_name", version_id.clone()),
        ("game_directory", i.game_dir.to_string_lossy().into()),
        ("assets_root", i.assets_dir.to_string_lossy().into()),
        ("assets_index_name", asset_index),
        ("auth_uuid", i.uuid.into()),
        ("auth_access_token", i.access_token.into()),
        ("auth_session", format!("token:{}:{}", i.access_token, i.uuid)),
        ("clientid", String::new()),
        ("auth_xuid", String::new()),
        ("user_type", "msa".into()),
        ("version_type", v.str_or("type", "release")),
        ("user_properties", "{}".into()),
        ("natives_directory", i.natives_dir.to_string_lossy().into()),
        ("launcher_name", "MalesClient".into()),
        ("launcher_version", env!("CARGO_PKG_VERSION").into()),
        ("classpath", classpath),
        ("classpath_separator", sep.into()),
        ("library_directory", i.libraries_dir.to_string_lossy().into()),
        ("resolution_width", w.to_string()),
        ("resolution_height", h.to_string()),
    ];

    let mut args: Vec<String> = vec![format!("-Xms{}M", i.settings.ram_min_mb), format!("-Xmx{}M", i.settings.ram_max_mb)];
    args.extend(i.settings.jvm_args.iter().cloned());
    for (k, val) in &i.system_props {
        args.push(format!("-D{k}={val}"));
    }
    let modern = v.get("arguments").is_some();
    let jvm_raw: Vec<String> = if modern {
        collect_args(v.get("arguments").and_then(|a| a.get("jvm")), i.os, &features)
    } else {
        vec!["-Djava.library.path=${natives_directory}".into(), "-Dminecraft.launcher.brand=${launcher_name}".into(), "-Dminecraft.launcher.version=${launcher_version}".into(), "-cp".into(), "${classpath}".into()]
    };
    for a in jvm_raw {
        args.push(expand(&a, &vars)?);
    }
    args.push(v.get("mainClass").and_then(|m| m.as_str()).ok_or_else(|| io("Versions-JSON ohne mainClass".into()))?.to_string());
    let game_raw: Vec<String> = if modern {
        collect_args(v.get("arguments").and_then(|a| a.get("game")), i.os, &features)
    } else {
        v.str_or("minecraftArguments", "").split_whitespace().map(String::from).collect()
    };
    for a in game_raw {
        args.push(expand(&a, &vars)?);
    }
    args.extend(i.settings.game_args.iter().cloned());

    let java_major = v
        .get("javaVersion")
        .and_then(|j| j.get("majorVersion"))
        .and_then(|m| m.as_i64())
        .map(|m| m as u32)
        .or_else(|| McVersion::parse(&i.profile.mc_version).ok().map(|mv| java_major_fallback(&mv)))
        .unwrap_or(8);
    Ok(LaunchSpec { java: i.java.to_string(), args, cwd: i.game_dir.to_path_buf(), java_major })
}

// ------------------------------------------------------------------ Downloads, Assets, Natives

/// Lädt `url` nach `dest`, falls die Datei fehlt oder die Prüfsumme nicht passt. true = heruntergeladen.
pub fn ensure_file(http: &dyn Http, url: &str, dest: &Path, sha1: &str) -> Result<bool> {
    if dest.exists() {
        if sha1.is_empty() || sha1_hex(&fs::read(dest)?) == sha1.to_lowercase() {
            return Ok(false);
        }
    }
    if url.is_empty() {
        return Err(MalesError::DownloadFailed { url: "(keine URL)".into(), reason: format!("Für {} gibt es keine Download-Adresse.", dest.display()) });
    }
    let bytes = http.get(url).map_err(|e| MalesError::DownloadFailed { url: url.to_string(), reason: e.to_string() })?;
    if !sha1.is_empty() && sha1_hex(&bytes) != sha1.to_lowercase() {
        return Err(MalesError::HashMismatch { file: dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() });
    }
    fsutil::atomic_write(dest, &bytes)?;
    Ok(true)
}

/// Lädt Bibliotheken und Client-Jar, entpackt alte Natives. Gibt die Anzahl neu geladener Dateien zurück.
pub fn prepare_files(http: &dyn Http, version: &Value, os: Os, libraries_dir: &Path, versions_dir: &Path, natives_dir: &Path) -> Result<usize> {
    let mut downloaded = 0;
    for lib in libraries(version, os, &[])? {
        let dest = libraries_dir.join(fsutil::safe_relative(&lib.path)?);
        if ensure_file(http, &lib.url, &dest, &lib.sha1)? {
            downloaded += 1;
        }
        if lib.native {
            fs::create_dir_all(natives_dir)?;
            extract_natives(&fs::read(&dest)?, natives_dir, &lib.extract_excludes)?;
        }
    }
    if let Some(c) = client_download(version) {
        let dest = versions_dir.join(fsutil::safe_relative(c.path.trim_start_matches("versions/"))?);
        if ensure_file(http, &c.url, &dest, &c.sha1)? {
            downloaded += 1;
        }
    }
    Ok(downloaded)
}

/// Entpackt Betriebssystem-Bibliotheken flach in `dest`, ohne die ausgeschlossenen Pfade (meist META-INF/).
pub fn extract_natives(jar: &[u8], dest: &Path, excludes: &[String]) -> Result<usize> {
    let mut n = 0;
    for e in zip::read_all(jar)? {
        if excludes.iter().any(|x| e.name.starts_with(x.as_str())) {
            continue;
        }
        let file = e.name.rsplit('/').next().unwrap_or("");
        if [".dll", ".so", ".dylib", ".jnilib"].iter().any(|ext| file.ends_with(ext)) {
            fsutil::atomic_write(&dest.join(file), &e.data)?;
            n += 1;
        }
    }
    Ok(n)
}

#[derive(Debug, PartialEq)]
pub struct AssetObject {
    pub name: String,
    pub hash: String,
    pub size: u64,
}

pub fn parse_asset_index(text: &str) -> Result<Vec<AssetObject>> {
    let v = crate::json::parse(text)?;
    match v.get("objects") {
        Some(Value::Obj(items)) => Ok(items
            .iter()
            .filter_map(|(name, o)| Some(AssetObject { name: name.clone(), hash: o.get("hash")?.as_str()?.to_string(), size: o.i64_or("size", 0) as u64 }))
            .collect()),
        _ => Err(MalesError::Json("Asset-Index ohne 'objects'".into())),
    }
}

pub fn asset_url(hash: &str) -> String {
    format!("https://resources.download.minecraft.net/{}/{}", &hash[..2], hash)
}

pub fn asset_rel_path(hash: &str) -> String {
    format!("objects/{}/{}", &hash[..2], hash)
}

// ------------------------------------------------------------------ Resource-Pack-Auswahl in options.txt

/// Trägt die Packs in `options.txt` ein. `packs_top_first`: erstes Element = höchste Priorität.
/// ACHTUNG: Formatgrenze (ab 1.13 "vanilla" + "file/"-Präfix) aus dem Gedächtnis, gegen das echte Spiel noch nicht geprüft.
pub fn set_resource_packs_option(options_txt: &Path, packs_top_first: &[String], mc_version: &str) -> Result<()> {
    let v = McVersion::parse(mc_version)?;
    let modern = v >= McVersion::parse("1.13")?;
    let mut names: Vec<Value> = Vec::new();
    if modern {
        names.push(Value::str("vanilla"));
    }
    for p in packs_top_first.iter().rev() {
        names.push(Value::Str(if modern { format!("file/{p}") } else { p.clone() }));
    }
    let line = format!("resourcePacks:{}", Value::Arr(names).to_string_compact());
    let existing = fs::read_to_string(options_txt).unwrap_or_default();
    let mut lines: Vec<String> = existing.lines().filter(|l| !l.starts_with("resourcePacks:")).map(String::from).collect();
    lines.push(line);
    fsutil::atomic_write(options_txt, (lines.join("\n") + "\n").as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;
    use crate::json;
    use crate::profile::Loader;
    use std::collections::HashMap;

    // Die Versions-JSONs sind verkürzte, NACHGEBAUTE Fixtures nach Mojangs Format (alt: 1.8.9-Stil, neu: 1.21-Stil).
    const OLD: &str = r#"{"id":"1.8.9","type":"release","mainClass":"net.minecraft.client.main.Main","assets":"1.8",
      "minecraftArguments":"--username ${auth_player_name} --version ${version_name} --gameDir ${game_directory} --assetsDir ${assets_root} --assetIndex ${assets_index_name} --uuid ${auth_uuid} --accessToken ${auth_access_token} --userProperties ${user_properties} --userType ${user_type}",
      "assetIndex":{"id":"1.8"},
      "downloads":{"client":{"url":"https://dl.invalid/client.jar","sha1":"","size":1}},
      "libraries":[
        {"name":"com.google.guava:guava:17.0","downloads":{"artifact":{"path":"com/google/guava/guava/17.0/guava-17.0.jar","url":"https://dl.invalid/guava.jar","sha1":"","size":1}}},
        {"name":"org.lwjgl.lwjgl:lwjgl-platform:2.9.4-nightly-20150209","natives":{"windows":"natives-windows","linux":"natives-linux"},
          "extract":{"exclude":["META-INF/"]},
          "downloads":{"classifiers":{"natives-windows":{"path":"org/lwjgl/lwjgl/lwjgl-platform/2.9.4-nightly-20150209/lwjgl-platform-2.9.4-nightly-20150209-natives-windows.jar","url":"https://dl.invalid/nw.jar","sha1":"","size":1}}}},
        {"name":"only.linux:lib:1","rules":[{"action":"allow","os":{"name":"linux"}}],"downloads":{"artifact":{"path":"only/linux/lib/1/lib-1.jar","url":"u","sha1":"","size":1}}}
      ]}"#;

    const NEW: &str = r#"{"id":"1.21.1","type":"release","mainClass":"net.minecraft.client.main.Main","assetIndex":{"id":"17"},
      "javaVersion":{"component":"java-runtime-delta","majorVersion":21},
      "arguments":{
        "game":["--username","${auth_player_name}","--version","${version_name}","--gameDir","${game_directory}","--assetsDir","${assets_root}","--assetIndex","${assets_index_name}","--accessToken","${auth_access_token}","--userType","${user_type}",
          {"rules":[{"action":"allow","features":{"has_custom_resolution":true}}],"value":["--width","${resolution_width}","--height","${resolution_height}"]},
          {"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"}],
        "jvm":[{"rules":[{"action":"allow","os":{"name":"windows"}}],"value":"-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump"},
          "-Djava.library.path=${natives_directory}","-cp","${classpath}"]},
      "downloads":{"client":{"url":"https://dl.invalid/c.jar","sha1":"","size":1}},
      "libraries":[{"name":"org.ow2.asm:asm:9.6","downloads":{"artifact":{"path":"org/ow2/asm/asm/9.6/asm-9.6.jar","url":"https://dl.invalid/asm.jar","sha1":"","size":1}}}]}"#;

    const FABRIC: &str = r#"{"id":"fabric-loader-0.16.5-1.21.1","inheritsFrom":"1.21.1","type":"release","mainClass":"net.fabricmc.loader.impl.launch.knot.KnotClient",
      "arguments":{"game":[],"jvm":["-DFabricMcEmu= net.minecraft.client.main.Main "]},
      "libraries":[{"name":"net.fabricmc:fabric-loader:0.16.5","url":"https://maven.fabricmc.net/"},{"name":"org.ow2.asm:asm:9.7"}]}"#;

    fn profile(v: &str) -> Profile {
        Profile { id: "p".into(), name: "P".into(), icon: String::new(), mc_version: v.into(), loader: Loader::Vanilla, loader_version: None, created_at: String::new() }
    }

    fn input<'a>(v: &'a Value, p: &'a Profile, s: &'a Settings, os: Os, d: &'a Path) -> LaunchInput<'a> {
        LaunchInput { version: v, profile: p, settings: s, java: "java", game_dir: d, libraries_dir: d, assets_dir: d, natives_dir: d, versions_dir: d, player_name: "Steve", uuid: "uuid-1", access_token: "SECRET-TOKEN", os, system_props: vec![("males.profile".into(), "p".into())], window: None }
    }

    #[test]
    fn rules_semantics() {
        let r = json::parse(r#"[{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]"#).unwrap();
        assert!(rules_allow(Some(&r), Os::Windows, &[]));
        assert!(!rules_allow(Some(&r), Os::MacOs, &[]));
        assert!(rules_allow(None, Os::Linux, &[]));
        let f = json::parse(r#"[{"action":"allow","features":{"is_demo_user":true}}]"#).unwrap();
        assert!(!rules_allow(Some(&f), Os::Linux, &[]));
        assert!(rules_allow(Some(&f), Os::Linux, &["is_demo_user"]));
    }

    #[test]
    fn maven_paths() {
        assert_eq!(maven_path("net.fabricmc:fabric-loader:0.16.5").unwrap(), "net/fabricmc/fabric-loader/0.16.5/fabric-loader-0.16.5.jar");
        assert_eq!(maven_path("org.lwjgl:lwjgl:3.3.3:natives-windows").unwrap(), "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-windows.jar");
        assert_eq!(maven_path("a.b:c:1@zip").unwrap(), "a/b/c/1/c-1.zip");
        assert!(maven_path("kaputt").is_err());
        assert!(maven_path("a:../b:1").is_err());
    }

    #[test]
    fn old_format_libs_natives_and_os_rules() {
        let v = json::parse(OLD).unwrap();
        let win = libraries(&v, Os::Windows, &[]).unwrap();
        assert_eq!(win.len(), 2, "guava + windows-natives, aber nicht die linux-only-Lib");
        assert!(win.iter().any(|l| l.native && l.path.ends_with("natives-windows.jar") && l.extract_excludes == vec!["META-INF/".to_string()]));
        let linux = libraries(&v, Os::Linux, &[]).unwrap();
        assert!(linux.iter().any(|l| l.name == "only.linux:lib:1"));
    }

    #[test]
    fn old_style_launch_command() {
        let v = json::parse(OLD).unwrap();
        let (p, s) = (profile("1.8.9"), Settings::default());
        let d = Path::new("/g");
        let spec = build_launch(&input(&v, &p, &s, Os::Windows, d)).unwrap();
        assert_eq!(spec.java_major, 8, "Fallback aus der Versionstabelle");
        assert!(spec.args.contains(&"-Xmx2048M".to_string()));
        assert!(spec.args.contains(&"-Dmales.profile=p".to_string()));
        let i = spec.args.iter().position(|a| a == "net.minecraft.client.main.Main").unwrap();
        assert!(spec.args[..i].contains(&"-cp".to_string()));
        let cp = &spec.args[spec.args.iter().position(|a| a == "-cp").unwrap() + 1];
        assert!(cp.contains("guava-17.0.jar") && cp.contains(';') && cp.ends_with("1.8.9.jar"));
        assert!(!cp.contains("natives-windows"), "Natives gehören nicht auf den Classpath");
        let game = &spec.args[i + 1..];
        let at = game.iter().position(|a| a == "--accessToken").unwrap();
        assert_eq!(game[at + 1], "SECRET-TOKEN");
        assert!(!spec.args.iter().any(|a| a.contains("${")));
    }

    #[test]
    fn new_style_launch_command_with_features() {
        let v = json::parse(NEW).unwrap();
        let (p, s) = (profile("1.21.1"), Settings::default());
        let d = Path::new("/g");
        let plain = build_launch(&input(&v, &p, &s, Os::Linux, d)).unwrap();
        assert_eq!(plain.java_major, 21, "kommt aus javaVersion.majorVersion");
        assert!(!plain.args.iter().any(|a| a == "--width" || a == "--demo" || a.contains("HeapDump")));
        let mut inp = input(&v, &p, &s, Os::Windows, d);
        inp.window = Some((1280, 720));
        let win = build_launch(&inp).unwrap();
        assert!(win.args.iter().any(|a| a.contains("HeapDump")), "Windows-Regel");
        let w = win.args.iter().position(|a| a == "--width").unwrap();
        assert_eq!(win.args[w + 1], "1280");
    }

    #[test]
    fn token_is_redacted_in_display() {
        let v = json::parse(NEW).unwrap();
        let (p, s) = (profile("1.21.1"), Settings::default());
        let spec = build_launch(&input(&v, &p, &s, Os::Linux, Path::new("/g"))).unwrap();
        let shown = spec.display_redacted("SECRET-TOKEN");
        assert!(!shown.contains("SECRET-TOKEN") && shown.contains("***"));
    }

    #[test]
    fn unknown_placeholder_is_an_error() {
        let mut v = json::parse(NEW).unwrap();
        v.set("arguments", json::parse(r#"{"game":["${gibt_es_nicht}"],"jvm":[]}"#).unwrap());
        let (p, s) = (profile("1.21.1"), Settings::default());
        assert!(build_launch(&input(&v, &p, &s, Os::Linux, Path::new("/g"))).is_err());
    }

    #[test]
    fn fabric_inheritance_merges_correctly() {
        let parent = json::parse(NEW).unwrap();
        let child = json::parse(FABRIC).unwrap();
        let m = merge_version_json(&parent, &child);
        assert_eq!(m.str_or("mainClass", ""), "net.fabricmc.loader.impl.launch.knot.KnotClient");
        assert_eq!(m.str_or("id", ""), "fabric-loader-0.16.5-1.21.1");
        assert!(m.get("inheritsFrom").is_none() || m.str_or("inheritsFrom", "") == "", "inheritsFrom darf nicht überleben");
        let names: Vec<String> = m.get("libraries").unwrap().as_array().unwrap().iter().map(|l| l.str_or("name", "")).collect();
        assert_eq!(names, ["net.fabricmc:fabric-loader:0.16.5", "org.ow2.asm:asm:9.7"], "Kind-ASM ersetzt Eltern-ASM (gleiche group:artifact)");
        let jvm = m.get("arguments").unwrap().get("jvm").unwrap().as_array().unwrap();
        assert!(jvm.len() > 3, "jvm-Argumente von Eltern und Kind zusammengeführt");
        // Maven-Bibliothek ohne downloads bekommt URL aus Repo + Pfad
        let libs = libraries(&m, Os::Linux, &[]).unwrap();
        assert_eq!(libs[0].url, "https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.16.5/fabric-loader-0.16.5.jar");
    }

    struct Fake(HashMap<String, Vec<u8>>);
    impl Http for Fake {
        fn get(&self, url: &str) -> Result<Vec<u8>> {
            self.0.get(url).cloned().ok_or_else(|| MalesError::Io(format!("404 {url}")))
        }
    }

    #[test]
    fn ensure_file_verifies_and_skips() {
        let d = test_dir("ensure");
        let body = b"BIBLIOTHEK".to_vec();
        let sha = sha1_hex(&body);
        let http = Fake(HashMap::from([("https://x/a.jar".to_string(), body.clone())]));
        assert!(ensure_file(&http, "https://x/a.jar", &d.join("a.jar"), &sha).unwrap());
        assert!(!ensure_file(&http, "https://x/a.jar", &d.join("a.jar"), &sha).unwrap(), "zweites Mal nichts laden");
        fs::write(d.join("a.jar"), b"beschaedigt").unwrap();
        assert!(ensure_file(&http, "https://x/a.jar", &d.join("a.jar"), &sha).unwrap(), "beschädigte Datei wird ersetzt");
        assert_eq!(fs::read(d.join("a.jar")).unwrap(), body);
        let bad = Fake(HashMap::from([("https://x/b.jar".to_string(), b"falsch".to_vec())]));
        assert!(matches!(ensure_file(&bad, "https://x/b.jar", &d.join("b.jar"), &sha), Err(MalesError::HashMismatch { .. })));
        assert!(!d.join("b.jar").exists(), "nichts Unverifiziertes auf der Platte");
        assert!(matches!(ensure_file(&bad, "https://x/fehlt.jar", &d.join("c.jar"), ""), Err(MalesError::DownloadFailed { .. })));
    }

    #[test]
    fn prepare_files_downloads_libs_client_and_extracts_natives() {
        let d = test_dir("prep");
        let mut nat = zip::ZipWriter::new();
        nat.add("lwjgl64.dll", b"DLL").unwrap();
        nat.add("META-INF/MANIFEST.MF", b"x").unwrap();
        nat.add("sub/openal64.dll", b"AL").unwrap();
        let natives_jar = nat.finish();
        let v = json::parse(OLD).unwrap();
        let http = Fake(HashMap::from([
            ("https://dl.invalid/guava.jar".to_string(), b"G".to_vec()),
            ("https://dl.invalid/nw.jar".to_string(), natives_jar),
            ("https://dl.invalid/client.jar".to_string(), b"C".to_vec()),
        ]));
        let n = prepare_files(&http, &v, Os::Windows, &d.join("libs"), &d.join("versions"), &d.join("natives")).unwrap();
        assert_eq!(n, 3);
        assert!(d.join("libs/com/google/guava/guava/17.0/guava-17.0.jar").exists());
        assert!(d.join("versions/1.8.9/1.8.9.jar").exists());
        assert_eq!(fs::read(d.join("natives/lwjgl64.dll")).unwrap(), b"DLL");
        assert!(d.join("natives/openal64.dll").exists(), "flach entpackt");
        assert!(!d.join("natives/MANIFEST.MF").exists(), "META-INF ausgeschlossen");
    }

    #[test]
    fn asset_index_and_urls() {
        let idx = r#"{"objects":{"icons/icon_16x16.png":{"hash":"bdf48ef6b5d0d23bbb02e17d04865216179f510a","size":3665}}}"#;
        let o = parse_asset_index(idx).unwrap();
        assert_eq!(o[0].name, "icons/icon_16x16.png");
        assert_eq!(asset_url(&o[0].hash), "https://resources.download.minecraft.net/bd/bdf48ef6b5d0d23bbb02e17d04865216179f510a");
        assert_eq!(asset_rel_path(&o[0].hash), "objects/bd/bdf48ef6b5d0d23bbb02e17d04865216179f510a");
        assert!(parse_asset_index("{}").is_err());
    }

    #[test]
    fn options_txt_resource_packs() {
        let d = test_dir("opts");
        let f = d.join("options.txt");
        fs::write(&f, "fov:90.0\nresourcePacks:[\"alt.zip\"]\ngamma:1.0\n").unwrap();
        set_resource_packs_option(&f, &["males-top".into(), "males-bottom".into()], "1.8.9").unwrap();
        let t = fs::read_to_string(&f).unwrap();
        assert!(t.contains("fov:90.0") && t.contains("gamma:1.0") && !t.contains("alt.zip"));
        assert!(t.contains(r#"resourcePacks:["males-bottom","males-top"]"#), "{t}");
        set_resource_packs_option(&f, &["males-top".into()], "1.21.1").unwrap();
        assert!(fs::read_to_string(&f).unwrap().contains(r#"resourcePacks:["vanilla","file/males-top"]"#));
        assert_eq!(fs::read_to_string(&f).unwrap().matches("resourcePacks:").count(), 1);
    }
}
