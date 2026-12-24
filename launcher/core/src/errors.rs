//! Typisierte Fehler mit verständlichen deutschen Meldungen (Abschnitt 15 des Prompts).

use std::fmt;

#[derive(Debug)]
pub enum MalesError {
    Io(String),
    Json(String),
    JavaMissing { needed: u32, found: Option<u32> },
    ProfileNotFound(String),
    ProfileExists(String),
    InvalidName(String),
    HashMismatch { file: String },
    DownloadFailed { url: String, reason: String },
    ModIncompatible { name: String, reason: String },
    MissingDependency { name: String, needs: String },
    ModConflict { a: String, b: String },
    PackError(String),
    UnknownVersion(String),
    Auth(String),
}

pub type Result<T> = std::result::Result<T, MalesError>;

impl fmt::Display for MalesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use MalesError::*;
        match self {
            Io(m) => write!(f, "Dateifehler: {m}"),
            Json(m) => write!(f, "Eine Konfigurationsdatei ist beschädigt oder unlesbar: {m}"),
            JavaMissing { needed, found: None } => write!(
                f,
                "Es wurde kein Java gefunden. Für diese Minecraft-Version wird Java {needed} oder neuer benötigt."
            ),
            JavaMissing { needed, found: Some(v) } => write!(
                f,
                "Die installierte Java-Version ({v}) ist zu alt. Diese Minecraft-Version braucht Java {needed} oder neuer."
            ),
            ProfileNotFound(id) => write!(f, "Das Profil '{id}' existiert nicht (mehr)."),
            ProfileExists(n) => write!(f, "Ein Profil mit dem Namen '{n}' gibt es schon."),
            InvalidName(n) => write!(f, "Der Name '{n}' ist ungültig (leer, zu lang oder enthält verbotene Zeichen)."),
            HashMismatch { file } => write!(f, "Die Datei '{file}' ist beschädigt (Prüfsumme stimmt nicht). Bitte erneut herunterladen."),
            DownloadFailed { url, reason } => write!(f, "Download fehlgeschlagen ({url}): {reason}"),
            ModIncompatible { name, reason } => write!(f, "Die Mod '{name}' passt nicht zu diesem Profil: {reason}"),
            MissingDependency { name, needs } => write!(f, "Die Mod '{name}' braucht zusätzlich '{needs}'."),
            ModConflict { a, b } => write!(f, "Die Mods '{a}' und '{b}' vertragen sich nicht."),
            PackError(m) => write!(f, "Texturepack-Fehler: {m}"),
            UnknownVersion(v) => write!(f, "Unbekannte Minecraft-Version: {v}"),
            Auth(m) => write!(f, "Anmeldung fehlgeschlagen: {m}"),
        }
    }
}

impl std::error::Error for MalesError {}

impl From<std::io::Error> for MalesError {
    fn from(e: std::io::Error) -> Self {
        MalesError::Io(e.to_string())
    }
}
