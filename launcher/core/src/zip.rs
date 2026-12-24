//! ZIP lesen (stored + deflate) und schreiben (stored). Nur Standardbibliothek.
//!
//! Schreiben: Resource Packs bestehen fast nur aus PNGs, die ohnehin komprimiert sind; "stored" ist gültig
//! und von Minecraft lesbar. Lesen: Importierte Fremd-Packs sind meist deflate-komprimiert, daher gibt es einen Inflate-Decoder.
//! Schutz: Zip-Slip (`..`, absolute Pfade) und Zip-Bomben (Größenlimits).

use crate::errors::{MalesError, Result};
use crate::fsutil;
use crate::hash::crc32;
use std::fs;
use std::path::Path;

const MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024; // 1 GiB entpackt
const MAX_ENTRY_BYTES: u64 = 256 * 1024 * 1024;

fn perr(m: &str) -> MalesError {
    MalesError::PackError(m.to_string())
}

// ------------------------------------------------------------------ Schreiben

pub struct ZipWriter {
    out: Vec<u8>,
    central: Vec<u8>,
    count: u16,
}

impl ZipWriter {
    pub fn new() -> Self {
        ZipWriter { out: Vec::new(), central: Vec::new(), count: 0 }
    }

    pub fn add(&mut self, name: &str, data: &[u8]) -> Result<()> {
        if name.is_empty() || name.starts_with('/') || name.contains("..") || name.contains('\\') {
            return Err(perr(&format!("Unzulässiger Dateiname im Archiv: {name}")));
        }
        if data.len() as u64 > u32::MAX as u64 || self.out.len() as u64 > u32::MAX as u64 - 1_000_000 || self.count == u16::MAX {
            return Err(perr("Archiv zu groß (ZIP64 wird nicht unterstützt)"));
        }
        let crc = crc32(data);
        let offset = self.out.len() as u32;
        let nb = name.as_bytes();
        // lokaler Header
        self.out.extend_from_slice(&0x04034b50u32.to_le_bytes());
        self.out.extend_from_slice(&20u16.to_le_bytes()); // benötigte Version
        self.out.extend_from_slice(&0x0800u16.to_le_bytes()); // Flag: UTF-8-Namen
        self.out.extend_from_slice(&0u16.to_le_bytes()); // Methode: stored
        self.out.extend_from_slice(&0u16.to_le_bytes()); // Zeit
        self.out.extend_from_slice(&0x0021u16.to_le_bytes()); // Datum 1980-01-01
        self.out.extend_from_slice(&crc.to_le_bytes());
        self.out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        self.out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        self.out.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out.extend_from_slice(nb);
        self.out.extend_from_slice(data);
        // zentraler Eintrag
        let c = &mut self.central;
        c.extend_from_slice(&0x02014b50u32.to_le_bytes());
        c.extend_from_slice(&20u16.to_le_bytes());
        c.extend_from_slice(&20u16.to_le_bytes());
        c.extend_from_slice(&0x0800u16.to_le_bytes());
        c.extend_from_slice(&0u16.to_le_bytes());
        c.extend_from_slice(&0u16.to_le_bytes());
        c.extend_from_slice(&0x0021u16.to_le_bytes());
        c.extend_from_slice(&crc.to_le_bytes());
        c.extend_from_slice(&(data.len() as u32).to_le_bytes());
        c.extend_from_slice(&(data.len() as u32).to_le_bytes());
        c.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        c.extend_from_slice(&0u16.to_le_bytes()); // extra
        c.extend_from_slice(&0u16.to_le_bytes()); // comment
        c.extend_from_slice(&0u16.to_le_bytes()); // disk
        c.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        c.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        c.extend_from_slice(&offset.to_le_bytes());
        c.extend_from_slice(nb);
        self.count += 1;
        Ok(())
    }

    pub fn finish(mut self) -> Vec<u8> {
        let cd_offset = self.out.len() as u32;
        let cd_size = self.central.len() as u32;
        self.out.extend_from_slice(&self.central);
        self.out.extend_from_slice(&0x06054b50u32.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out.extend_from_slice(&self.count.to_le_bytes());
        self.out.extend_from_slice(&self.count.to_le_bytes());
        self.out.extend_from_slice(&cd_size.to_le_bytes());
        self.out.extend_from_slice(&cd_offset.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out
    }
}

/// Packt den *Inhalt* eines Ordners (nicht den Ordner selbst) in ein ZIP; `pack.mcmeta` landet so im Wurzelverzeichnis.
pub fn zip_dir(src: &Path, dest: &Path) -> Result<()> {
    zip_dir_skipping(src, dest, &[])
}

/// Wie `zip_dir`, lässt aber Dateien im Wurzelverzeichnis aus, deren Name in `skip_root` steht.
pub fn zip_dir_skipping(src: &Path, dest: &Path, skip_root: &[&str]) -> Result<()> {
    fn walk(base: &Path, dir: &Path, files: &mut Vec<(String, std::path::PathBuf)>) -> Result<()> {
        let mut entries: Vec<_> = fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let ty = e.file_type()?;
            let path = e.path();
            if ty.is_dir() {
                walk(base, &path, files)?;
            } else if ty.is_file() {
                let rel = path.strip_prefix(base).map_err(|_| perr("Pfadfehler"))?;
                let name = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
                files.push((name, path));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(src, src, &mut files)?;
    // pack.mcmeta zuerst: manche Tools erwarten es früh im Archiv
    files.retain(|(n, _)| !skip_root.contains(&n.as_str()));
    files.sort_by_key(|(n, _)| (n != "pack.mcmeta", n.clone()));
    let mut w = ZipWriter::new();
    for (name, path) in files {
        w.add(&name, &fs::read(path)?)?;
    }
    fsutil::atomic_write(dest, &w.finish())
}

// ------------------------------------------------------------------ Lesen

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub data: Vec<u8>,
}

fn u16le(b: &[u8], i: usize) -> Result<u16> {
    b.get(i..i + 2).map(|s| u16::from_le_bytes([s[0], s[1]])).ok_or_else(|| perr("ZIP abgeschnitten"))
}
fn u32le(b: &[u8], i: usize) -> Result<u32> {
    b.get(i..i + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or_else(|| perr("ZIP abgeschnitten"))
}

/// Liest alle Dateien (keine Ordner-Einträge) aus einem ZIP im Speicher.
pub fn read_all(bytes: &[u8]) -> Result<Vec<Entry>> {
    if bytes.len() < 22 {
        return Err(perr("Das ist kein ZIP-Archiv."));
    }
    let mut eocd = None;
    let lowest = bytes.len().saturating_sub(22 + 65535);
    let mut i = bytes.len() - 22;
    loop {
        if u32le(bytes, i)? == 0x06054b50 {
            eocd = Some(i);
            break;
        }
        if i == lowest {
            break;
        }
        i -= 1;
    }
    let eocd = eocd.ok_or_else(|| perr("Das ist kein ZIP-Archiv (Endkennung fehlt)."))?;
    let count = u16le(bytes, eocd + 10)? as usize;
    let mut p = u32le(bytes, eocd + 16)? as usize;
    if count == 0xFFFF || u32le(bytes, eocd + 16)? == 0xFFFF_FFFF {
        return Err(perr("ZIP64-Archive werden nicht unterstützt."));
    }
    let mut out = Vec::new();
    let mut total: u64 = 0;
    for _ in 0..count {
        if u32le(bytes, p)? != 0x02014b50 {
            return Err(perr("ZIP-Verzeichnis beschädigt."));
        }
        let flags = u16le(bytes, p + 8)?;
        let method = u16le(bytes, p + 10)?;
        let crc = u32le(bytes, p + 16)?;
        let csize = u32le(bytes, p + 20)? as usize;
        let usize_ = u32le(bytes, p + 24)? as u64;
        let nlen = u16le(bytes, p + 28)? as usize;
        let elen = u16le(bytes, p + 30)? as usize;
        let clen = u16le(bytes, p + 32)? as usize;
        let local = u32le(bytes, p + 42)? as usize;
        let name_bytes = bytes.get(p + 46..p + 46 + nlen).ok_or_else(|| perr("ZIP abgeschnitten"))?;
        let name = String::from_utf8_lossy(name_bytes).into_owned();
        p += 46 + nlen + elen + clen;
        if flags & 1 != 0 {
            return Err(perr("Verschlüsselte ZIP-Archive werden nicht unterstützt."));
        }
        if name.ends_with('/') {
            continue;
        }
        total += usize_;
        if usize_ > MAX_ENTRY_BYTES || total > MAX_TOTAL_BYTES {
            return Err(perr("Das Archiv ist verdächtig groß (mögliche Zip-Bombe) und wurde abgelehnt."));
        }
        if u32le(bytes, local)? != 0x04034b50 {
            return Err(perr("ZIP-Eintrag beschädigt."));
        }
        let lnlen = u16le(bytes, local + 26)? as usize;
        let lelen = u16le(bytes, local + 28)? as usize;
        let start = local + 30 + lnlen + lelen;
        let raw = bytes.get(start..start + csize).ok_or_else(|| perr("ZIP abgeschnitten"))?;
        let data = match method {
            0 => raw.to_vec(),
            8 => inflate(raw, usize_ as usize)?,
            m => return Err(perr(&format!("Nicht unterstützte ZIP-Kompression ({m})."))),
        };
        if data.len() as u64 != usize_ || crc32(&data) != crc {
            return Err(perr(&format!("Prüfsumme von '{name}' stimmt nicht: Archiv beschädigt.")));
        }
        out.push(Entry { name, data });
    }
    Ok(out)
}

/// Entpackt in `dest`. Jeder Eintrag wird auf Zip-Slip geprüft. Gibt die Anzahl entpackter Dateien zurück.
pub fn unzip_to_dir(bytes: &[u8], dest: &Path) -> Result<usize> {
    let entries = read_all(bytes)?;
    for e in &entries {
        fsutil::safe_relative(&e.name).map_err(|_| perr(&format!("Unsicherer Pfad im Archiv: {}", e.name)))?;
    }
    for e in &entries {
        let rel = fsutil::safe_relative(&e.name)?;
        fsutil::atomic_write(&dest.join(rel), &e.data)?;
    }
    Ok(entries.len())
}

// ------------------------------------------------------------------ Inflate (RFC 1951)

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u32,
    cnt: u32,
}

impl<'a> Bits<'a> {
    fn bits(&mut self, need: u32) -> Result<u32> {
        let mut val = self.buf;
        while self.cnt < need {
            let b = *self.data.get(self.pos).ok_or_else(|| perr("Deflate-Daten abgeschnitten"))? as u32;
            self.pos += 1;
            val |= b << self.cnt;
            self.cnt += 8;
        }
        self.buf = if need >= 32 { 0 } else { val >> need };
        self.cnt -= need;
        Ok(if need >= 32 { val } else { val & ((1u32 << need) - 1) })
    }
}

struct Huff {
    count: [u16; 16],
    symbol: Vec<u16>,
}

fn build(lengths: &[u8]) -> Huff {
    let mut count = [0u16; 16];
    for &l in lengths {
        count[l as usize] += 1;
    }
    let mut offs = [0u16; 16];
    for i in 1..15 {
        offs[i + 1] = offs[i] + count[i];
    }
    let mut symbol = vec![0u16; lengths.len()];
    for (s, &l) in lengths.iter().enumerate() {
        if l != 0 {
            symbol[offs[l as usize] as usize] = s as u16;
            offs[l as usize] += 1;
        }
    }
    Huff { count, symbol }
}

fn decode(b: &mut Bits, h: &Huff) -> Result<u16> {
    let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
    for len in 1..16 {
        code |= b.bits(1)? as i32;
        let count = h.count[len] as i32;
        if code - count < first {
            return h.symbol.get((index + (code - first)) as usize).copied().ok_or_else(|| perr("Ungültiger Huffman-Code"));
        }
        index += count;
        first += count;
        first <<= 1;
        code <<= 1;
    }
    Err(perr("Ungültiger Huffman-Code"))
}

const LBASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEXT: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DBASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DEXT: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

pub fn inflate(data: &[u8], expected: usize) -> Result<Vec<u8>> {
    let mut b = Bits { data, pos: 0, buf: 0, cnt: 0 };
    let mut out: Vec<u8> = Vec::with_capacity(expected.min(1 << 24));
    let limit = expected.max(1);
    loop {
        let last = b.bits(1)?;
        match b.bits(2)? {
            0 => {
                b.buf = 0;
                b.cnt = 0; // auf Bytegrenze ausrichten
                let len = u16le(data, b.pos)? as usize;
                let nlen = u16le(data, b.pos + 2)? as usize;
                if len != (!nlen & 0xFFFF) {
                    return Err(perr("Deflate: Blocklänge ungültig"));
                }
                let chunk = data.get(b.pos + 4..b.pos + 4 + len).ok_or_else(|| perr("Deflate-Daten abgeschnitten"))?;
                out.extend_from_slice(chunk);
                b.pos += 4 + len;
            }
            t @ (1 | 2) => {
                let (lit, dist) = if t == 1 {
                    let mut l = [0u8; 288];
                    for (i, v) in l.iter_mut().enumerate() {
                        *v = match i {
                            0..=143 => 8,
                            144..=255 => 9,
                            256..=279 => 7,
                            _ => 8,
                        };
                    }
                    (build(&l), build(&[5u8; 30]))
                } else {
                    let nlen = b.bits(5)? as usize + 257;
                    let ndist = b.bits(5)? as usize + 1;
                    let ncode = b.bits(4)? as usize + 4;
                    if nlen > 286 || ndist > 30 {
                        return Err(perr("Deflate: zu viele Codes"));
                    }
                    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                    let mut cl = [0u8; 19];
                    for &o in ORDER.iter().take(ncode) {
                        cl[o] = b.bits(3)? as u8;
                    }
                    let clh = build(&cl);
                    let mut lengths = vec![0u8; nlen + ndist];
                    let mut idx = 0;
                    while idx < nlen + ndist {
                        let sym = decode(&mut b, &clh)?;
                        if sym < 16 {
                            lengths[idx] = sym as u8;
                            idx += 1;
                        } else {
                            let (prev, rep) = match sym {
                                16 => {
                                    if idx == 0 {
                                        return Err(perr("Deflate: ungültige Wiederholung"));
                                    }
                                    (lengths[idx - 1], 3 + b.bits(2)? as usize)
                                }
                                17 => (0, 3 + b.bits(3)? as usize),
                                _ => (0, 11 + b.bits(7)? as usize),
                            };
                            if idx + rep > nlen + ndist {
                                return Err(perr("Deflate: zu viele Längen"));
                            }
                            for _ in 0..rep {
                                lengths[idx] = prev;
                                idx += 1;
                            }
                        }
                    }
                    (build(&lengths[..nlen]), build(&lengths[nlen..]))
                };
                loop {
                    let sym = decode(&mut b, &lit)? as usize;
                    if sym < 256 {
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let s = sym - 257;
                        if s >= 29 {
                            return Err(perr("Deflate: ungültiges Längensymbol"));
                        }
                        let len = LBASE[s] as usize + b.bits(LEXT[s] as u32)? as usize;
                        let ds = decode(&mut b, &dist)? as usize;
                        if ds >= 30 {
                            return Err(perr("Deflate: ungültiges Distanzsymbol"));
                        }
                        let d = DBASE[ds] as usize + b.bits(DEXT[ds] as u32)? as usize;
                        if d > out.len() {
                            return Err(perr("Deflate: Distanz vor Datenanfang"));
                        }
                        for _ in 0..len {
                            let c = out[out.len() - d];
                            out.push(c);
                        }
                    }
                    if out.len() > limit.max(1) * 2 + (1 << 20) {
                        return Err(perr("Deflate: Ausgabe größer als angegeben (mögliche Zip-Bombe)"));
                    }
                }
            }
            _ => return Err(perr("Deflate: ungültiger Blocktyp")),
        }
        if last == 1 {
            break;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    #[test]
    fn write_then_read_roundtrip() {
        let mut w = ZipWriter::new();
        w.add("pack.mcmeta", b"{}").unwrap();
        w.add("assets/minecraft/textures/item/ä.png", &[1, 2, 3, 4, 5]).unwrap();
        let bytes = w.finish();
        let e = read_all(&bytes).unwrap();
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].name, "pack.mcmeta");
        assert_eq!(e[1].data, vec![1, 2, 3, 4, 5]);
    }

    #[test]
    fn writer_rejects_bad_names() {
        let mut w = ZipWriter::new();
        for bad in ["", "/abs", "../x", "a/../b", "a\\b"] {
            assert!(w.add(bad, b"x").is_err(), "{bad}");
        }
    }

    #[test]
    fn zip_dir_puts_mcmeta_at_root_first() {
        let d = test_dir("zipdir");
        fs::create_dir_all(d.join("p/assets/minecraft/textures")).unwrap();
        fs::write(d.join("p/pack.mcmeta"), b"{}").unwrap();
        fs::write(d.join("p/assets/minecraft/textures/a.png"), b"png").unwrap();
        zip_dir(&d.join("p"), &d.join("out.zip")).unwrap();
        let e = read_all(&fs::read(d.join("out.zip")).unwrap()).unwrap();
        assert_eq!(e[0].name, "pack.mcmeta");
        assert!(e.iter().any(|x| x.name == "assets/minecraft/textures/a.png"));
    }

    #[test]
    fn reads_real_deflate_zip_created_by_python() {
        // tests/fixtures/deflate.zip wurde mit Pythons zipfile (ZIP_DEFLATED) erzeugt: siehe tools/make_fixtures.py
        let bytes = include_bytes!("../tests/fixtures/deflate.zip");
        let e = read_all(bytes).unwrap();
        let find = |n: &str| e.iter().find(|x| x.name == n).unwrap_or_else(|| panic!("{n} fehlt")).data.clone();
        assert_eq!(find("pack.mcmeta"), br#"{"pack":{"pack_format":1,"description":"deflate"}}"#.to_vec());
        let big = find("assets/minecraft/textures/items/big.bin");
        assert_eq!(big.len(), 200_000);
        assert_eq!(big[0], 0);
        assert_eq!(big[199_999], ((199_999u32 * 7) % 251) as u8);
        assert_eq!(find("text.txt"), "Hallo Welt – äöü ".repeat(500).into_bytes());
    }

    #[test]
    fn zip_slip_is_blocked() {
        let evil = include_bytes!("../tests/fixtures/zipslip.zip");
        let d = test_dir("slip");
        let err = unzip_to_dir(evil, &d.join("out")).unwrap_err().to_string();
        assert!(err.contains("Unsicherer Pfad"), "{err}");
        assert!(!d.join("evil.txt").exists());
    }

    #[test]
    fn corrupt_archives_are_rejected() {
        assert!(read_all(b"kein zip").is_err());
        let mut w = ZipWriter::new();
        w.add("a.txt", b"hallo").unwrap();
        let mut bytes = w.finish();
        bytes[40] ^= 0xFF; // Daten kippen → CRC muss anschlagen
        assert!(read_all(&bytes).is_err());
    }

    #[test]
    fn unzip_to_dir_extracts() {
        let d = test_dir("unzip");
        let n = unzip_to_dir(include_bytes!("../tests/fixtures/deflate.zip"), &d.join("x")).unwrap();
        assert_eq!(n, 3);
        assert!(d.join("x/pack.mcmeta").exists());
        assert_eq!(fs::read(d.join("x/assets/minecraft/textures/items/big.bin")).unwrap().len(), 200_000);
    }
}
