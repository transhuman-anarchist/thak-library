//! Indice dei plugin: lettura delle cache di REAPER (sola lettura) e allineamento del DB.

pub mod db;
pub mod files;
pub mod ini;
pub mod watch;

use ini::{Entry, Parsed};
use std::path::{Path, PathBuf};

/// File di REAPER da cui si costruisce l'indice; anche quelli osservati dal watcher.
pub const SOURCES: &[&str] = &[
    "reaper-vstplugins64.ini",
    "reaper-clapplugins64.ini",
    "reaper-jsfx.ini",
    "reaper-fxtags.ini",
];

/// Una cartella è una cartella risorse di REAPER se contiene `reaper.ini`.
pub fn is_resource_dir(dir: &Path) -> bool {
    dir.join("reaper.ini").is_file()
}

/// Cartella risorse di default: `%APPDATA%\REAPER`, se valida.
pub fn default_resource_dir() -> Option<PathBuf> {
    let d = Path::new(&std::env::var("APPDATA").ok()?).join("REAPER");
    is_resource_dir(&d).then_some(d)
}

#[derive(Debug, Default, serde::Serialize)]
pub struct ScanReport {
    pub vst2: usize,
    pub vst3: usize,
    pub clap: usize,
    pub jsfx: usize,
    /// File presenti nella cache ma senza plugin, con il motivo.
    pub scartati: Vec<(String, &'static str)>,
    /// File sorgente non trovati (es. nessun CLAP installato).
    pub file_assenti: Vec<&'static str>,
    /// Plugin ancora nella cache di REAPER ma il cui file non esiste più (REAPER li nasconde).
    pub disinstallati: Vec<String>,
    /// File VST presenti su disco in cui REAPER non ha trovato un plugin (nella cache solo la
    /// data, senza nome): plugin che REAPER non riesce a caricare, o librerie di supporto (R3).
    pub non_caricabili: Vec<Unloadable>,
    /// Lo stesso file di plugin in più cartelle di ricerca, con tutte le copie.
    pub copie_multiple: Vec<(String, Vec<files::FileInfo>)>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Unloadable {
    /// Nome del file come nella cache di REAPER.
    pub file: String,
    pub path: String,
    pub size: u64,
}

/// Motivo con cui `ini::parse_vst` scarta le righe con la sola data.
const NO_PLUGIN: &str = "nessun plugin nel file";

/// Legge le cache e restituisce gli FX, con marca e categoria da `reaper-fxtags.ini`.
pub fn scan(dir: &Path) -> (Vec<Entry>, ScanReport) {
    let mut rep = ScanReport::default();
    let mut read = |name: &'static str| -> Option<String> {
        // le cache possono contenere byte non UTF-8 (nomi in codifiche locali)
        match std::fs::read(dir.join(name)) {
            Ok(b) => Some(String::from_utf8_lossy(&b).into_owned()),
            Err(_) => {
                rep.file_assenti.push(name);
                None
            }
        }
    };
    let vst = read(SOURCES[0]).map(|t| ini::parse_vst(&t)).unwrap_or_default();
    let clap = read(SOURCES[1]).map(|t| ini::parse_clap(&t)).unwrap_or_default();
    let js = read(SOURCES[2]).map(|t| ini::parse_jsfx(&t)).unwrap_or_default();
    let tags = read(SOURCES[3]).map(|t| ini::parse_fxtags(&t)).unwrap_or_default();

    let mut entries = Vec::new();
    for Parsed { entries: e, skipped } in [vst, clap, js] {
        entries.extend(e);
        rep.scartati.extend(skipped);
    }
    ini::apply_tags(&mut entries, &tags);
    resolve_files(dir, &mut entries, &mut rep);
    ini::disambiguate(&mut entries);
    for e in &entries {
        match e.format {
            ini::Format::Vst2 => rep.vst2 += 1,
            ini::Format::Vst3 => rep.vst3 += 1,
            ini::Format::Clap => rep.clap += 1,
            ini::Format::Js => rep.jsfx += 1,
        }
    }
    (entries, rep)
}

/// Percorso e dimensione dei VST; quelli il cui file non esiste più escono dall'indice.
/// Se non si trova nessuna cartella di plugin non si filtra niente, per non marcare tutto mancante.
fn resolve_files(dir: &Path, entries: &mut Vec<Entry>, rep: &mut ScanReport) {
    let all = files::index_files_all(&files::search_dirs(dir));
    if all.is_empty() {
        return;
    }
    let mut copies: Vec<_> = all.iter().filter(|(_, v)| v.len() > 1).map(|(k, v)| (k.clone(), v.clone())).collect();
    copies.sort_by(|a, b| a.0.cmp(&b.0));
    rep.copie_multiple = copies;
    let found: std::collections::HashMap<String, files::FileInfo> =
        all.into_iter().map(|(k, mut v)| (k, v.swap_remove(0))).collect();
    for (file, why) in &rep.scartati {
        if *why != NO_PLUGIN {
            continue;
        }
        if let Some(f) = found.get(&files::mangle(file)).filter(|f| !files::inside_lv2(&f.path)) {
            rep.non_caricabili.push(Unloadable { file: file.clone(), path: f.path.display().to_string(), size: f.size });
        }
    }
    entries.retain_mut(|e| {
        if !matches!(e.format, ini::Format::Vst2 | ini::Format::Vst3) {
            return true;
        }
        match found.get(&files::mangle(&e.file)) {
            Some(f) => {
                e.path = Some(f.path.display().to_string());
                e.size = Some(f.size);
                true
            }
            None => {
                rep.disinstallati.push(e.key.clone());
                false
            }
        }
    });
}

#[derive(Debug, serde::Serialize)]
pub struct RescanResult {
    pub scan: ScanReport,
    pub sync: db::SyncReport,
}

/// Scansione completa più allineamento del DB. I plugin non più presenti diventano `mancante`.
pub fn rescan(conn: &mut rusqlite::Connection, dir: &Path) -> Result<RescanResult, String> {
    if !is_resource_dir(dir) {
        return Err(format!("{} non è una cartella risorse di REAPER (manca reaper.ini)", dir.display()));
    }
    let (entries, scan) = scan(dir);
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    // `visto_il` deve crescere a ogni scansione, anche se due cadono nello stesso millisecondo
    let last: i64 = conn
        .query_row("SELECT COALESCE(MAX(visto_il), 0) FROM plugin", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let sync = db::sync(conn, &entries, now_ms.max(last + 1)).map_err(|e| e.to_string())?;
    let files: Vec<&str> = scan.non_caricabili.iter().map(|u| u.file.as_str()).collect();
    db::mark_unloadable(conn, &files).map_err(|e| e.to_string())?;
    Ok(RescanResult { scan, sync })
}
