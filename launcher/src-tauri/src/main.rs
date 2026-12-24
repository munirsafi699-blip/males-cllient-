//! Tauri-Hülle: echte HTTP-Zugriffe, Credential Manager, Prozessstart. Die Logik liegt in `males-core` (getestet).
//!
//! STATUS: NICHT KOMPILIERT UND NICHT GETESTET. In der Entwicklungsumgebung gab es keinen Zugriff auf crates.io,
//! daher konnte `cargo build` für dieses Paket nie laufen. Erwartet werden Anpassungen an die Tauri-2-API.
//! Alle Befehle liefern JSON-Text, damit das Frontend ohne weitere Typen auskommt.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use males_core::auth::{self, Accounts, SecretStore};
use males_core::errors::{MalesError, Result as MResult};
use males_core::json::{self, Value};
use males_core::launch::{self, LaunchInput, Os};
use males_core::mods::{self, Http, Target};
use males_core::profile::{Loader, Settings, Store};
use males_core::studio;
use males_core::versions;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

// ------------------------------------------------------------------ Infrastruktur

fn data_root() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("MalesClient")
}

fn store() -> MResult<Store> {
    Store::open(&data_root())
}

struct Net {
    client: reqwest::blocking::Client,
    curseforge_key: Option<String>,
}

impl Net {
    fn new() -> Net {
        let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(60)).user_agent("MalesClient/0.1 (club.males.client)").build().expect("HTTP-Client");
        let curseforge_key = std::fs::read_to_string(data_root().join("config").join("curseforge.key")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        Net { client, curseforge_key }
    }

    fn post(&self, url: &str, body: &str, content_type: &str) -> MResult<(u16, String)> {
        let r = self.client.post(url).header("Content-Type", content_type).header("Accept", "application/json").body(body.to_string()).send().map_err(|e| MalesError::DownloadFailed { url: url.into(), reason: e.to_string() })?;
        let status = r.status().as_u16();
        Ok((status, r.text().unwrap_or_default()))
    }

    fn get_auth(&self, url: &str, bearer: &str) -> MResult<(u16, String)> {
        let r = self.client.get(url).bearer_auth(bearer).send().map_err(|e| MalesError::DownloadFailed { url: url.into(), reason: e.to_string() })?;
        let status = r.status().as_u16();
        Ok((status, r.text().unwrap_or_default()))
    }
}

impl Http for Net {
    fn get(&self, url: &str) -> MResult<Vec<u8>> {
        let mut req = self.client.get(url);
        if url.starts_with("https://api.curseforge.com") {
            match &self.curseforge_key {
                Some(k) => req = req.header("x-api-key", k),
                None => return Err(MalesError::DownloadFailed { url: url.into(), reason: "Kein CurseForge-API-Key hinterlegt (config/curseforge.key).".into() }),
            }
        }
        let r = req.send().map_err(|e| MalesError::DownloadFailed { url: url.into(), reason: e.to_string() })?;
        if !r.status().is_success() {
            return Err(MalesError::DownloadFailed { url: url.into(), reason: format!("HTTP {}", r.status().as_u16()) });
        }
        r.bytes().map(|b| b.to_vec()).map_err(|e| MalesError::DownloadFailed { url: url.into(), reason: e.to_string() })
    }
}

/// Refresh-Tokens liegen ausschließlich im Windows Credential Manager.
struct Keyring;
impl SecretStore for Keyring {
    fn set(&self, uuid: &str, secret: &str) -> MResult<()> {
        keyring::Entry::new("MalesClient", uuid).and_then(|e| e.set_password(secret)).map_err(|e| MalesError::Auth(format!("Credential Manager: {e}")))
    }
    fn get(&self, uuid: &str) -> MResult<Option<String>> {
        match keyring::Entry::new("MalesClient", uuid).and_then(|e| e.get_password()) {
            Ok(s) => Ok(Some(s)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(MalesError::Auth(format!("Credential Manager: {e}"))),
        }
    }
    fn delete(&self, uuid: &str) -> MResult<()> {
        match keyring::Entry::new("MalesClient", uuid).and_then(|e| e.delete_credential()) {
            Ok(_) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(MalesError::Auth(format!("Credential Manager: {e}"))),
        }
    }
}

fn ms_client_id() -> MResult<String> {
    std::fs::read_to_string(data_root().join("config").join("ms_client_id.txt"))
        .map(|s| s.trim().to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| MalesError::Auth("Keine Azure-Client-ID hinterlegt (config/ms_client_id.txt). Siehe docs/AUTH_SETUP.md.".into()))
}

fn out<T>(r: MResult<T>, f: impl FnOnce(T) -> Value) -> Result<String, String> {
    r.map(|v| f(v).to_string_compact()).map_err(|e| e.to_string())
}

fn profile_json(p: &males_core::profile::Profile) -> Value {
    Value::obj().with("id", Value::str(&p.id)).with("name", Value::str(&p.name)).with("mcVersion", Value::str(&p.mc_version)).with("loader", Value::str(p.loader.as_str()))
}

// ------------------------------------------------------------------ Profile

#[tauri::command]
fn profiles_list() -> Result<String, String> {
    out(store().and_then(|s| s.list()), |l| Value::Arr(l.iter().map(profile_json).collect()))
}

#[tauri::command]
fn profile_create(name: String, mc_version: String, loader: String) -> Result<String, String> {
    out(store().and_then(|s| s.create(&name, &mc_version, Loader::parse(&loader)?)), |p| profile_json(&p))
}

#[tauri::command]
fn profile_delete(id: String) -> Result<String, String> {
    out(store().and_then(|s| s.delete(&id)), |_| Value::Bool(true))
}

#[tauri::command]
fn profile_duplicate(id: String, name: String) -> Result<String, String> {
    out(store().and_then(|s| s.duplicate(&id, &name)), |p| profile_json(&p))
}

#[tauri::command]
fn profile_backup(id: String) -> Result<String, String> {
    out(store().and_then(|s| s.backup(&id)), |p| Value::str(&p.to_string_lossy()))
}

#[tauri::command]
fn settings_get(id: String) -> Result<String, String> {
    out(store().and_then(|s| s.settings(&id)), |s| {
        Value::obj().with("ramMinMb", Value::num(s.ram_min_mb)).with("ramMaxMb", Value::num(s.ram_max_mb)).with("preset", Value::str(&s.preset)).with("javaPath", s.java_path.as_deref().map_or(Value::Null, Value::str))
    })
}

#[tauri::command]
fn settings_preset(id: String, preset: String) -> Result<String, String> {
    let (min, max, jvm): (u32, u32, Vec<String>) = match preset.as_str() {
        "low_end" => (512, 2048, vec![]),
        "balanced" => (1024, 4096, vec!["-XX:+UseG1GC".into()]),
        "high" => (2048, 8192, vec!["-XX:+UseG1GC".into(), "-XX:MaxGCPauseMillis=50".into()]),
        other => return Err(format!("Unbekanntes Preset: {other}")),
    };
    out(
        store().and_then(|st| {
            let mut s: Settings = st.settings(&id)?;
            s.ram_min_mb = min;
            s.ram_max_mb = max;
            s.jvm_args = jvm;
            s.preset = preset.clone();
            st.save_settings(&id, &s)
        }),
        |_| Value::Bool(true),
    )
}

// ------------------------------------------------------------------ Mods

#[tauri::command]
fn mods_search(profile: String, query: String) -> Result<String, String> {
    let r = (|| -> MResult<Vec<mods::SearchHit>> {
        let p = store()?.get(&profile)?;
        let t = Target { mc_version: p.mc_version, loader: p.loader };
        let body = Net::new().get(&mods::modrinth_search_url(&query, &t, 20, 0))?;
        mods::parse_modrinth_search(&String::from_utf8_lossy(&body))
    })();
    out(r, |hits| Value::Arr(hits.iter().map(|h| Value::obj().with("id", Value::str(&h.project_id)).with("title", Value::str(&h.title)).with("description", Value::str(&h.description)).with("downloads", Value::num(h.downloads as f64))).collect()))
}

#[tauri::command]
fn mod_install(profile: String, project: String) -> Result<String, String> {
    out(store().and_then(|s| mods::install(&s, &profile, &project, &Net::new())), |l| Value::Arr(l.iter().map(|m| Value::str(&m.name)).collect()))
}

#[tauri::command]
fn mods_installed(profile: String) -> Result<String, String> {
    out(store().and_then(|s| s.mods(&profile)), |l| Value::Arr(l.iter().map(|m| m.to_json()).collect()))
}

#[tauri::command]
fn mod_set_enabled(profile: String, project: String, enabled: bool) -> Result<String, String> {
    out(store().and_then(|s| mods::set_enabled(&s, &profile, &project, enabled)), |_| Value::Bool(true))
}

#[tauri::command]
fn mod_remove(profile: String, project: String) -> Result<String, String> {
    out(store().and_then(|s| mods::remove(&s, &profile, &project)), |o| Value::Arr(o.iter().map(|m| Value::str(&m.name)).collect()))
}

// ------------------------------------------------------------------ Texturepacks + Studio

fn packs_dir() -> MResult<PathBuf> {
    Ok(store()?.resourcepacks_dir())
}

#[tauri::command]
fn packs_list() -> Result<String, String> {
    out(packs_dir().and_then(|d| studio::list_packs(&d)), |l| {
        Value::Arr(l.iter().map(|p| Value::obj().with("slug", Value::str(&p.slug)).with("name", Value::str(&p.name)).with("mcVersion", Value::str(&p.mc_version)).with("packFormat", Value::num(p.pack_format)).with("formatVerified", Value::Bool(p.format_verified)).with("source", Value::str(&p.source)).with("license", Value::str(&p.license))).collect())
    })
}

#[tauri::command]
fn pack_create(name: String, mc_version: String) -> Result<String, String> {
    out(packs_dir().and_then(|d| studio::create_pack(&d, &name, &mc_version)), |p| Value::str(&p.slug))
}

#[tauri::command]
fn pack_from_template(template: String, name: String, mc_version: String, app: tauri::AppHandle) -> Result<String, String> {
    use tauri::Manager;
    let r = (|| -> MResult<(studio::PackInfo, Vec<String>)> {
        males_core::fsutil::safe_relative(&template)?;
        let res = app.path().resource_dir().map_err(|e| MalesError::Io(e.to_string()))?.join("templates").join(&template);
        studio::create_from_template(&packs_dir()?, &res, &name, &mc_version)
    })();
    out(r, |(p, skipped)| Value::obj().with("slug", Value::str(&p.slug)).with("skipped", Value::Arr(skipped.iter().map(|s| Value::str(s)).collect())))
}

#[tauri::command]
fn pack_slots(slug: String) -> Result<String, String> {
    out(packs_dir().and_then(|d| studio::slots(&d, &slug)), |l| {
        Value::Arr(l.iter().map(|s| Value::obj().with("id", Value::str(&s.entry.id)).with("category", Value::str(&s.entry.category)).with("label", Value::str(&s.entry.label)).with("present", Value::Bool(s.present)).with("verified", Value::Bool(s.entry.verified))).collect())
    })
}

/// `png_hex`: PNG-Bytes als Hex-Text (vom Frontend aus dem Datei-Dialog gelesen).
#[tauri::command]
fn pack_import_texture(slug: String, item_id: String, png_hex: String) -> Result<String, String> {
    let bytes: Vec<u8> = (0..png_hex.len() / 2).filter_map(|i| u8::from_str_radix(&png_hex[2 * i..2 * i + 2], 16).ok()).collect();
    out(packs_dir().and_then(|d| studio::import_texture(&d, &slug, &item_id, &bytes)), |r| {
        Value::obj().with("path", Value::str(&r.path)).with("warnings", Value::Arr(r.warnings.iter().map(|w| Value::str(w)).collect()))
    })
}

#[tauri::command]
fn pack_export(slug: String, dest: String) -> Result<String, String> {
    out(packs_dir().and_then(|d| studio::export_zip(&d, &slug, std::path::Path::new(&dest))), |p| Value::str(&p.to_string_lossy()))
}

#[tauri::command]
fn pack_assign(profile: String, slugs: Vec<String>) -> Result<String, String> {
    out(store().and_then(|s| s.save_texturepacks(&profile, &slugs)), |_| Value::Bool(true))
}

// ------------------------------------------------------------------ Microsoft-Login

#[tauri::command]
fn auth_start() -> Result<String, String> {
    let r = (|| -> MResult<auth::DeviceCode> {
        let (st, body) = Net::new().post(auth::DEVICE_CODE_URL, &auth::device_code_body(&ms_client_id()?), "application/x-www-form-urlencoded")?;
        let _ = st;
        auth::parse_device_code(&body)
    })();
    out(r, |d| Value::obj().with("deviceCode", Value::str(&d.device_code)).with("userCode", Value::str(&d.user_code)).with("url", Value::str(&d.verification_uri)).with("interval", Value::num(d.interval as f64)).with("expiresIn", Value::num(d.expires_in as f64)))
}

/// Fragt einmal ab. Das Frontend ruft das im Intervall auf, bis "done" oder ein Fehler kommt.
#[tauri::command]
fn auth_poll(device_code: String) -> Result<String, String> {
    let r = (|| -> MResult<Value> {
        let net = Net::new();
        let (_, body) = net.post(auth::TOKEN_URL, &auth::device_token_body(&ms_client_id()?, &device_code), "application/x-www-form-urlencoded")?;
        match auth::parse_token_response(&body)? {
            auth::TokenPoll::Pending => Ok(Value::obj().with("state", Value::str("pending"))),
            auth::TokenPoll::SlowDown => Ok(Value::obj().with("state", Value::str("slow_down"))),
            auth::TokenPoll::Ready { access_token, refresh_token, .. } => {
                let p = login_chain(&net, &access_token)?;
                let mut acc = Accounts::load(&data_root().join("config"))?;
                acc.add_verified(&p, &refresh_token, &Keyring)?;
                Ok(Value::obj().with("state", Value::str("done")).with("name", Value::str(&p.name)).with("uuid", Value::str(&p.uuid)))
            }
        }
    })();
    out(r, |v| v)
}

/// Microsoft-Token → Xbox → XSTS → Minecraft → Besitz prüfen → Profil. Ohne Besitz gibt es keinen Account.
fn login_chain(net: &Net, ms_token: &str) -> MResult<auth::McProfile> {
    let (_, xbl) = net.post(auth::XBL_URL, &auth::xbl_body(ms_token), "application/json")?;
    let (xbl_token, _) = auth::parse_xbox_token(&xbl)?;
    let (st, xsts) = net.post(auth::XSTS_URL, &auth::xsts_body(&xbl_token), "application/json")?;
    if st == 401 {
        return Err(auth::explain_xsts_error(&xsts));
    }
    let (xsts_token, uhs) = auth::parse_xbox_token(&xsts)?;
    let (_, mc) = net.post(auth::MC_LOGIN_URL, &auth::mc_login_body(&uhs, &xsts_token), "application/json")?;
    let (mc_token, _) = auth::parse_mc_access_token(&mc)?;
    let (_, ent) = net.get_auth(auth::MC_ENTITLEMENTS_URL, &mc_token)?;
    let (pst, prof) = net.get_auth(auth::MC_PROFILE_URL, &mc_token)?;
    if !auth::owns_minecraft(&ent, pst == 200) {
        return Err(MalesError::Auth("Dieses Konto besitzt Minecraft: Java Edition nicht.".into()));
    }
    auth::parse_profile(&prof)
}

#[tauri::command]
fn accounts_get() -> Result<String, String> {
    out(Accounts::load(&data_root().join("config")), |a| {
        Value::obj().with("active", a.active.as_deref().map_or(Value::Null, Value::str)).with("accounts", Value::Arr(a.list.iter().map(|x| Value::obj().with("uuid", Value::str(&x.uuid)).with("name", Value::str(&x.name))).collect()))
    })
}

#[tauri::command]
fn account_switch(uuid: String) -> Result<String, String> {
    out(Accounts::load(&data_root().join("config")).and_then(|mut a| a.switch(&uuid)), |_| Value::Bool(true))
}

#[tauri::command]
fn account_sign_out(uuid: String) -> Result<String, String> {
    out(Accounts::load(&data_root().join("config")).and_then(|mut a| a.sign_out(&uuid, &Keyring)), |_| Value::Bool(true))
}

// ------------------------------------------------------------------ Start

fn detect_java(path: Option<&str>) -> Option<(String, u32)> {
    let exe = path.unwrap_or(if cfg!(windows) { "javaw" } else { "java" });
    let o = Command::new(exe).arg("-version").output().ok()?;
    let text = format!("{}{}", String::from_utf8_lossy(&o.stderr), String::from_utf8_lossy(&o.stdout));
    versions::parse_java_major(&text).map(|m| (exe.to_string(), m))
}

fn fetch_text(net: &Net, url: &str) -> MResult<String> {
    String::from_utf8(net.get(url)?).map_err(|_| MalesError::Json(format!("{url}: kein UTF-8")))
}

/// Startet das Profil. Reihenfolge wie im Pflichtenheft: Profil laden → Version → Loader → Dateien → Java → Packs → Start.
#[tauri::command]
fn launch_profile(id: String) -> Result<String, String> {
    let r = (|| -> MResult<String> {
        let st = store()?;
        let p = st.get(&id)?;
        let settings = st.settings(&id)?;
        let net = Net::new();
        let acc = Accounts::load(&data_root().join("config"))?;
        let account = acc.active_account().ok_or_else(|| MalesError::Auth("Bitte zuerst mit Microsoft anmelden.".into()))?;
        let refresh = Keyring.get(&account.uuid)?.ok_or_else(|| MalesError::Auth("Die gespeicherte Anmeldung fehlt. Bitte erneut anmelden.".into()))?;
        let (_, tok) = net.post(auth::TOKEN_URL, &auth::refresh_body(&ms_client_id()?, &refresh), "application/x-www-form-urlencoded")?;
        let (ms_access, new_refresh) = match auth::parse_token_response(&tok)? {
            auth::TokenPoll::Ready { access_token, refresh_token, .. } => (access_token, refresh_token),
            _ => return Err(MalesError::Auth("Anmeldung konnte nicht erneuert werden.".into())),
        };
        Keyring.set(&account.uuid, &new_refresh)?;
        // Minecraft-Token (nur im Speicher, nie auf der Platte)
        let (_, xbl) = net.post(auth::XBL_URL, &auth::xbl_body(&ms_access), "application/json")?;
        let (xbl_t, _) = auth::parse_xbox_token(&xbl)?;
        let (_, xsts) = net.post(auth::XSTS_URL, &auth::xsts_body(&xbl_t), "application/json")?;
        let (xsts_t, uhs) = auth::parse_xbox_token(&xsts)?;
        let (_, mc) = net.post(auth::MC_LOGIN_URL, &auth::mc_login_body(&uhs, &xsts_t), "application/json")?;
        let (mc_token, _) = auth::parse_mc_access_token(&mc)?;

        // Version
        let manifest = versions::parse_manifest(&fetch_text(&net, "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")?)?;
        let entry = manifest.iter().find(|e| e.id == p.mc_version).ok_or_else(|| MalesError::UnknownVersion(p.mc_version.clone()))?;
        let mut vjson = json::parse(&fetch_text(&net, &entry.url)?)?;
        // Loader (nur Fabric ist angebunden; Forge/NeoForge/Quilt brauchen eigene Installer-Logik und sind OFFEN)
        match p.loader {
            Loader::Vanilla => {}
            Loader::Fabric => {
                let url = format!("https://meta.fabricmc.net/v2/versions/loader/{}", p.mc_version);
                let list = json::parse(&fetch_text(&net, &url)?)?;
                let lv = list.as_array().and_then(|a| a.first()).and_then(|f| f.get("loader")).map(|l| l.str_or("version", "")).filter(|s| !s.is_empty()).ok_or_else(|| MalesError::ModIncompatible { name: "Fabric".into(), reason: format!("Kein Fabric-Loader für {}", p.mc_version) })?;
                let profile_url = format!("https://meta.fabricmc.net/v2/versions/loader/{}/{}/profile/json", p.mc_version, lv);
                vjson = launch::merge_version_json(&vjson, &json::parse(&fetch_text(&net, &profile_url)?)?);
            }
            other => return Err(MalesError::ModIncompatible { name: other.as_str().into(), reason: "Dieser Mod-Loader ist im Launcher noch nicht angebunden.".into() }),
        }
        let root = data_root();
        let (libs, versions_dir, assets, natives) = (root.join("minecraft/libraries"), root.join("minecraft/versions"), root.join("minecraft/assets"), root.join("minecraft/natives").join(&p.id));
        launch::prepare_files(&net, &vjson, Os::current(), &libs, &versions_dir, &natives)?;
        // Assets
        let idx_id = vjson.get("assetIndex").map(|a| a.str_or("id", "")).unwrap_or_default();
        if let Some(ai) = vjson.get("assetIndex") {
            let idx_path = assets.join("indexes").join(format!("{idx_id}.json"));
            launch::ensure_file(&net, &ai.str_or("url", ""), &idx_path, &ai.str_or("sha1", ""))?;
            for o in launch::parse_asset_index(&std::fs::read_to_string(&idx_path)?)? {
                launch::ensure_file(&net, &launch::asset_url(&o.hash), &assets.join(launch::asset_rel_path(&o.hash)), &o.hash)?;
            }
        }
        // Java
        let java_needed = vjson.get("javaVersion").and_then(|j| j.get("majorVersion")).and_then(|m| m.as_i64()).unwrap_or(8) as u32;
        let found = detect_java(settings.java_path.as_deref());
        versions::check_java(java_needed, found.as_ref().map(|f| f.1))?;
        // Packs
        let folders = st.sync_texturepacks(&id)?;
        launch::set_resource_packs_option(&st.instance_dir(&id).join("options.txt"), &folders, &p.mc_version)?;
        // Start
        let game_dir = st.instance_dir(&id);
        let spec = launch::build_launch(&LaunchInput { version: &vjson, profile: &p, settings: &settings, java: &found.unwrap().0, game_dir: &game_dir, libraries_dir: &libs, assets_dir: &assets, natives_dir: &natives, versions_dir: &versions_dir, player_name: &account.name, uuid: &account.uuid, access_token: &mc_token, os: Os::current(), system_props: vec![("males.profile".into(), p.id.clone())], window: None })?;
        let log = root.join("logs").join(format!("{}.log", p.id));
        let logf = std::fs::File::create(&log)?;
        Command::new(&spec.java).args(&spec.args).current_dir(&spec.cwd).stdout(logf.try_clone()?).stderr(logf).spawn().map_err(|e| MalesError::Io(format!("Start fehlgeschlagen: {e}")))?;
        Ok(log.to_string_lossy().into_owned())
    })();
    out(r, |log| Value::obj().with("log", Value::str(&log)))
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            profiles_list, profile_create, profile_delete, profile_duplicate, profile_backup, settings_get, settings_preset,
            mods_search, mod_install, mods_installed, mod_set_enabled, mod_remove,
            packs_list, pack_create, pack_from_template, pack_slots, pack_import_texture, pack_export, pack_assign,
            auth_start, auth_poll, accounts_get, account_switch, account_sign_out, launch_profile
        ])
        .run(tauri::generate_context!())
        .expect("Males Client konnte nicht gestartet werden");
}
