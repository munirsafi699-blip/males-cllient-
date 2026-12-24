//! Microsoft → Xbox Live → XSTS → Minecraft Services (offizielle Kette, Device-Code-Flow).
//!
//! Dieses Modul enthält nur die reine Logik: Anfragekörper bauen, Antworten lesen, Konten verwalten.
//! Die eigentlichen HTTP-Aufrufe und die Ablage des Refresh-Tokens im Windows Credential Manager
//! passieren in `src-tauri` (Trait `SecretStore`). Es gibt keinen Weg, Konten ohne Besitzprüfung anzulegen.
//!
//! Voraussetzungen, die nur der Projektinhaber erfüllen kann:
//!  * eigene Azure-App-Registrierung ("Public client", Konten: persönliche Microsoft-Konten) → `client_id`
//!  * Freischaltung dieser App für die Minecraft-Services-API durch Mojang/Microsoft

use crate::errors::{MalesError, Result};
use crate::fsutil;
use crate::json::{self, Value};
use crate::mods::percent_encode;
use std::path::{Path, PathBuf};

pub const DEVICE_CODE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
pub const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
pub const XBL_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
pub const XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
pub const MC_LOGIN_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
pub const MC_ENTITLEMENTS_URL: &str = "https://api.minecraftservices.com/entitlements/mcstore";
pub const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
pub const SCOPE: &str = "XboxLive.signin offline_access";

fn form(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v))).collect::<Vec<_>>().join("&")
}

fn err(m: &str) -> MalesError {
    MalesError::Auth(m.to_string())
}

// ------------------------------------------------------------------ Schritt 1: Microsoft (Device Code)

pub fn device_code_body(client_id: &str) -> String {
    form(&[("client_id", client_id), ("scope", SCOPE)])
}

#[derive(Debug, PartialEq)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

pub fn parse_device_code(text: &str) -> Result<DeviceCode> {
    let v = json::parse(text)?;
    if let Some(e) = v.get("error") {
        return Err(err(&format!("Microsoft meldet: {}", e.as_str().unwrap_or("unbekannter Fehler"))));
    }
    let need = |k: &str| v.get(k).and_then(|x| x.as_str()).map(String::from).ok_or_else(|| err(&format!("Antwort ohne '{k}'")));
    Ok(DeviceCode {
        device_code: need("device_code")?,
        user_code: need("user_code")?,
        verification_uri: need("verification_uri")?,
        expires_in: v.i64_or("expires_in", 900) as u64,
        interval: v.i64_or("interval", 5).max(1) as u64,
    })
}

pub fn device_token_body(client_id: &str, device_code: &str) -> String {
    form(&[("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("client_id", client_id), ("device_code", device_code)])
}

pub fn refresh_body(client_id: &str, refresh_token: &str) -> String {
    form(&[("grant_type", "refresh_token"), ("client_id", client_id), ("refresh_token", refresh_token), ("scope", SCOPE)])
}

#[derive(Debug, PartialEq)]
pub enum TokenPoll {
    Ready { access_token: String, refresh_token: String, expires_in: u64 },
    Pending,
    SlowDown,
}

pub fn parse_token_response(text: &str) -> Result<TokenPoll> {
    let v = json::parse(text)?;
    if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
        return match e {
            "authorization_pending" => Ok(TokenPoll::Pending),
            "slow_down" => Ok(TokenPoll::SlowDown),
            "authorization_declined" => Err(err("Die Anmeldung wurde abgelehnt.")),
            "expired_token" | "code_expired" => Err(err("Der Anmeldecode ist abgelaufen. Bitte neu starten.")),
            "invalid_grant" => Err(err("Die gespeicherte Anmeldung ist abgelaufen. Bitte erneut anmelden.")),
            other => Err(err(&format!("Microsoft meldet: {other}"))),
        };
    }
    let g = |k: &str| v.get(k).and_then(|x| x.as_str()).map(String::from).ok_or_else(|| err(&format!("Token-Antwort ohne '{k}'")));
    Ok(TokenPoll::Ready { access_token: g("access_token")?, refresh_token: g("refresh_token")?, expires_in: v.i64_or("expires_in", 3600) as u64 })
}

// ------------------------------------------------------------------ Schritt 2+3: Xbox Live, XSTS

pub fn xbl_body(ms_access_token: &str) -> String {
    Value::obj()
        .with(
            "Properties",
            Value::obj()
                .with("AuthMethod", Value::str("RPS"))
                .with("SiteName", Value::str("user.auth.xboxlive.com"))
                .with("RpsTicket", Value::Str(format!("d={ms_access_token}"))),
        )
        .with("RelyingParty", Value::str("http://auth.xboxlive.com"))
        .with("TokenType", Value::str("JWT"))
        .to_string_compact()
}

pub fn xsts_body(xbl_token: &str) -> String {
    Value::obj()
        .with("Properties", Value::obj().with("SandboxId", Value::str("RETAIL")).with("UserTokens", Value::Arr(vec![Value::str(xbl_token)])))
        .with("RelyingParty", Value::str("rp://api.minecraftservices.com/"))
        .with("TokenType", Value::str("JWT"))
        .to_string_compact()
}

/// (Token, user hash)
pub fn parse_xbox_token(text: &str) -> Result<(String, String)> {
    let v = json::parse(text)?;
    let token = v.get("Token").and_then(|t| t.as_str()).ok_or_else(|| err("Xbox-Antwort ohne Token"))?;
    let uhs = v
        .get("DisplayClaims")
        .and_then(|d| d.get("xui"))
        .and_then(|x| x.as_array())
        .and_then(|a| a.first())
        .and_then(|x| x.get("uhs"))
        .and_then(|u| u.as_str())
        .ok_or_else(|| err("Xbox-Antwort ohne User-Hash"))?;
    Ok((token.to_string(), uhs.to_string()))
}

/// XSTS liefert bei Problemen HTTP 401 mit einem `XErr`-Code. Das sind die bekannten Fälle.
pub fn explain_xsts_error(text: &str) -> MalesError {
    let code = json::parse(text).ok().and_then(|v| v.get("XErr").and_then(|x| x.as_f64())).map(|f| f as u64);
    let msg = match code {
        Some(2148916233) => "Zu diesem Microsoft-Konto gibt es kein Xbox-Konto. Bitte zuerst auf xbox.com ein Profil anlegen.",
        Some(2148916235) => "Xbox Live ist in deinem Land/deiner Region nicht verfügbar.",
        Some(2148916236) | Some(2148916237) => "Für dieses Konto ist eine Altersprüfung nötig (Microsoft verlangt sie in manchen Ländern).",
        Some(2148916238) => "Das Konto gehört zu einer Person unter 18. Ein Elternteil muss es in eine Microsoft-Familiengruppe aufnehmen.",
        _ => "Die Xbox-Anmeldung wurde abgelehnt.",
    };
    err(msg)
}

// ------------------------------------------------------------------ Schritt 4: Minecraft Services

pub fn mc_login_body(uhs: &str, xsts_token: &str) -> String {
    Value::obj().with("identityToken", Value::Str(format!("XBL3.0 x={uhs};{xsts_token}"))).to_string_compact()
}

pub fn parse_mc_access_token(text: &str) -> Result<(String, u64)> {
    let v = json::parse(text)?;
    let t = v.get("access_token").and_then(|t| t.as_str()).ok_or_else(|| err("Minecraft-Antwort ohne access_token"))?;
    Ok((t.to_string(), v.i64_or("expires_in", 86400) as u64))
}

/// Besitz-Prüfung: `entitlements` ist die Antwort von /entitlements/mcstore, `profile_ok` ob /minecraft/profile ein Profil lieferte.
/// Game-Pass-Konten haben manchmal keine Store-Einträge, aber ein Profil; deshalb zählt beides.
pub fn owns_minecraft(entitlements_text: &str, profile_ok: bool) -> bool {
    let from_items = json::parse(entitlements_text)
        .ok()
        .and_then(|v| v.get("items").and_then(|i| i.as_array()).cloned())
        .map(|items| items.iter().any(|i| matches!(i.get("name").and_then(|n| n.as_str()), Some("product_minecraft") | Some("game_minecraft"))))
        .unwrap_or(false);
    from_items || profile_ok
}

#[derive(Debug, Clone, PartialEq)]
pub struct McProfile {
    pub uuid: String,
    pub name: String,
    pub skin_url: Option<String>,
    pub skin_variant: String,
}

pub fn parse_profile(text: &str) -> Result<McProfile> {
    let v = json::parse(text)?;
    if v.get("path").is_some() && v.get("id").is_none() {
        return Err(err("Zu diesem Konto gehört kein Minecraft-Profil (Java Edition nicht gekauft oder Profilname noch nicht gewählt)."));
    }
    let id = v.get("id").and_then(|x| x.as_str()).ok_or_else(|| err("Profil ohne id"))?;
    let name = v.get("name").and_then(|x| x.as_str()).ok_or_else(|| err("Profil ohne name"))?;
    let skin = v
        .get("skins")
        .and_then(|s| s.as_array())
        .and_then(|a| a.iter().find(|s| s.str_or("state", "") == "ACTIVE").or_else(|| a.first()).cloned());
    Ok(McProfile {
        uuid: id.to_string(),
        name: name.to_string(),
        skin_url: skin.as_ref().and_then(|s| s.get("url")).and_then(|u| u.as_str()).map(String::from),
        skin_variant: skin.as_ref().map(|s| s.str_or("variant", "CLASSIC")).unwrap_or_else(|| "CLASSIC".into()),
    })
}

// ------------------------------------------------------------------ Konten (ohne Geheimnisse)

/// Ablage für Refresh-Tokens. Produktiv: Windows Credential Manager (crate `keyring`). Nie eine Datei.
pub trait SecretStore {
    fn set(&self, account_uuid: &str, secret: &str) -> Result<()>;
    fn get(&self, account_uuid: &str) -> Result<Option<String>>;
    fn delete(&self, account_uuid: &str) -> Result<()>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    pub uuid: String,
    pub name: String,
    pub skin_url: Option<String>,
}

pub struct Accounts {
    file: PathBuf,
    pub list: Vec<Account>,
    pub active: Option<String>,
}

impl Accounts {
    pub fn load(config_dir: &Path) -> Result<Accounts> {
        let file = config_dir.join("accounts.json");
        if !file.exists() {
            return Ok(Accounts { file, list: vec![], active: None });
        }
        let v = json::parse(&std::fs::read_to_string(&file)?)?;
        let list = v
            .get("accounts")
            .and_then(|a| a.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| {
                        Some(Account {
                            uuid: x.get("uuid")?.as_str()?.to_string(),
                            name: x.str_or("name", ""),
                            skin_url: x.get("skinUrl").and_then(|s| s.as_str()).map(String::from),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(Accounts { file, list, active: v.get("active").and_then(|a| a.as_str()).map(String::from) })
    }

    fn save(&self) -> Result<()> {
        let v = Value::obj()
            .with("schema", Value::num(1))
            .with("active", self.active.as_deref().map_or(Value::Null, Value::str))
            .with(
                "accounts",
                Value::Arr(
                    self.list
                        .iter()
                        .map(|a| {
                            Value::obj()
                                .with("uuid", Value::str(&a.uuid))
                                .with("name", Value::str(&a.name))
                                .with("skinUrl", a.skin_url.as_deref().map_or(Value::Null, Value::str))
                        })
                        .collect(),
                ),
            );
        fsutil::atomic_write(&self.file, v.to_string_pretty().as_bytes())
    }

    /// Nach erfolgreicher Anmeldung UND bestandener Besitz-Prüfung aufrufen.
    pub fn add_verified(&mut self, p: &McProfile, refresh_token: &str, secrets: &dyn SecretStore) -> Result<()> {
        secrets.set(&p.uuid, refresh_token)?;
        let acc = Account { uuid: p.uuid.clone(), name: p.name.clone(), skin_url: p.skin_url.clone() };
        if let Some(slot) = self.list.iter_mut().find(|a| a.uuid == p.uuid) {
            *slot = acc;
        } else {
            self.list.push(acc);
        }
        self.active = Some(p.uuid.clone());
        self.save()
    }

    pub fn switch(&mut self, uuid: &str) -> Result<()> {
        if !self.list.iter().any(|a| a.uuid == uuid) {
            return Err(err("Dieses Konto ist nicht angemeldet."));
        }
        self.active = Some(uuid.to_string());
        self.save()
    }

    /// Meldet ein Konto ab und löscht sein Geheimnis aus dem Credential Manager.
    pub fn sign_out(&mut self, uuid: &str, secrets: &dyn SecretStore) -> Result<()> {
        secrets.delete(uuid)?;
        self.list.retain(|a| a.uuid != uuid);
        if self.active.as_deref() == Some(uuid) {
            self.active = self.list.first().map(|a| a.uuid.clone());
        }
        self.save()
    }

    pub fn active_account(&self) -> Option<&Account> {
        self.active.as_ref().and_then(|u| self.list.iter().find(|a| &a.uuid == u))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct MemSecrets(RefCell<HashMap<String, String>>);
    impl SecretStore for MemSecrets {
        fn set(&self, k: &str, v: &str) -> Result<()> {
            self.0.borrow_mut().insert(k.into(), v.into());
            Ok(())
        }
        fn get(&self, k: &str) -> Result<Option<String>> {
            Ok(self.0.borrow().get(k).cloned())
        }
        fn delete(&self, k: &str) -> Result<()> {
            self.0.borrow_mut().remove(k);
            Ok(())
        }
    }

    // Alle Antworten unten sind NACHGEBAUT nach der dokumentierten Struktur. Sie beweisen die Parser-Logik,
    // nicht das Verhalten der echten Server.

    #[test]
    fn request_bodies_have_required_shape() {
        let b = device_code_body("abc-123");
        assert_eq!(b, "client_id=abc-123&scope=XboxLive.signin%20offline_access");
        assert!(device_token_body("c", "dc").contains("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code"));
        assert!(refresh_body("c", "r").contains("grant_type=refresh_token"));
        let x = json::parse(&xbl_body("TOKEN")).unwrap();
        assert_eq!(x.get("Properties").unwrap().str_or("RpsTicket", ""), "d=TOKEN");
        assert_eq!(x.str_or("RelyingParty", ""), "http://auth.xboxlive.com");
        let s = json::parse(&xsts_body("XBL")).unwrap();
        assert_eq!(s.get("Properties").unwrap().str_or("SandboxId", ""), "RETAIL");
        assert_eq!(s.str_or("RelyingParty", ""), "rp://api.minecraftservices.com/");
        let m = json::parse(&mc_login_body("UHS", "XSTS")).unwrap();
        assert_eq!(m.str_or("identityToken", ""), "XBL3.0 x=UHS;XSTS");
    }

    #[test]
    fn device_flow_polling_states() {
        let d = parse_device_code(r#"{"device_code":"D","user_code":"ABCD-EFGH","verification_uri":"https://www.microsoft.com/link","expires_in":900,"interval":5}"#).unwrap();
        assert_eq!(d.user_code, "ABCD-EFGH");
        assert_eq!(parse_token_response(r#"{"error":"authorization_pending"}"#).unwrap(), TokenPoll::Pending);
        assert_eq!(parse_token_response(r#"{"error":"slow_down"}"#).unwrap(), TokenPoll::SlowDown);
        assert!(parse_token_response(r#"{"error":"authorization_declined"}"#).unwrap_err().to_string().contains("abgelehnt"));
        assert!(parse_token_response(r#"{"error":"expired_token"}"#).unwrap_err().to_string().contains("abgelaufen"));
        match parse_token_response(r#"{"access_token":"A","refresh_token":"R","expires_in":3599}"#).unwrap() {
            TokenPoll::Ready { access_token, refresh_token, expires_in } => {
                assert_eq!((access_token.as_str(), refresh_token.as_str(), expires_in), ("A", "R", 3599));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn xbox_and_xsts_parsing_and_errors() {
        let (t, u) = parse_xbox_token(r#"{"Token":"T","DisplayClaims":{"xui":[{"uhs":"U"}]}}"#).unwrap();
        assert_eq!((t.as_str(), u.as_str()), ("T", "U"));
        assert!(parse_xbox_token(r#"{"Token":"T"}"#).is_err());
        assert!(explain_xsts_error(r#"{"XErr":2148916233}"#).to_string().contains("kein Xbox-Konto"));
        assert!(explain_xsts_error(r#"{"XErr":2148916238}"#).to_string().contains("unter 18"));
        assert!(explain_xsts_error("kaputt").to_string().contains("abgelehnt"));
    }

    #[test]
    fn ownership_and_profile() {
        assert!(owns_minecraft(r#"{"items":[{"name":"game_minecraft"}]}"#, false));
        assert!(owns_minecraft(r#"{"items":[]}"#, true), "Game-Pass-Fall: Profil vorhanden");
        assert!(!owns_minecraft(r#"{"items":[{"name":"something_else"}]}"#, false));
        assert!(!owns_minecraft("kein json", false));
        let p = parse_profile(r#"{"id":"069a79f444e94726a5befca90e38aaf5","name":"Notch","skins":[{"state":"INACTIVE","url":"http://x/old"},{"state":"ACTIVE","url":"http://x/a","variant":"SLIM"}],"capes":[]}"#).unwrap();
        assert_eq!(p.name, "Notch");
        assert_eq!(p.skin_url.as_deref(), Some("http://x/a"));
        assert_eq!(p.skin_variant, "SLIM");
        let none = parse_profile(r#"{"path":"/minecraft/profile","errorType":"NOT_FOUND"}"#).unwrap_err();
        assert!(none.to_string().contains("kein Minecraft-Profil"));
    }

    #[test]
    fn accounts_persist_switch_and_sign_out_wipes_secret() {
        let dir = test_dir("acc");
        let secrets = MemSecrets::default();
        let p1 = McProfile { uuid: "u1".into(), name: "Eins".into(), skin_url: None, skin_variant: "CLASSIC".into() };
        let p2 = McProfile { uuid: "u2".into(), name: "Zwei".into(), skin_url: Some("http://s".into()), skin_variant: "CLASSIC".into() };
        let mut a = Accounts::load(&dir).unwrap();
        a.add_verified(&p1, "refresh-1", &secrets).unwrap();
        a.add_verified(&p2, "refresh-2", &secrets).unwrap();
        assert_eq!(a.active.as_deref(), Some("u2"));
        // Neustart
        let mut b = Accounts::load(&dir).unwrap();
        assert_eq!(b.list.len(), 2);
        assert_eq!(b.active_account().unwrap().name, "Zwei");
        b.switch("u1").unwrap();
        assert!(b.switch("nope").is_err());
        assert_eq!(Accounts::load(&dir).unwrap().active.as_deref(), Some("u1"));
        b.sign_out("u1", &secrets).unwrap();
        assert_eq!(secrets.get("u1").unwrap(), None);
        assert_eq!(b.active.as_deref(), Some("u2"));
        // In der Datei darf kein Token stehen
        let file = std::fs::read_to_string(dir.join("accounts.json")).unwrap();
        assert!(!file.contains("refresh-"), "Tokens dürfen nie in Klartextdateien landen");
    }
}
