//! Procedura guidata, disinstallazione, backup e avvio con Windows (iterazione 12).
//!
//! Cosa si scrive fuori dalla cartella dell'app (descrizione §3), solo col consenso della procedura:
//! - `Scripts\thak-library\` (il ponte, `json.lua`, il backup di `__startup.lua`);
//! - `Scripts\__startup.lua`, solo il blocco tra `-- THAK-LIBRARY BEGIN` e `-- THAK-LIBRARY END`.
//! La disinstallazione toglie il blocco, la cartella `Scripts\thak-library\` e la cartella IPC.

use std::fs;
use std::path::{Path, PathBuf};

pub const BEGIN: &str = "-- THAK-LIBRARY BEGIN";
pub const END: &str = "-- THAK-LIBRARY END";
/// Il ponte e la libreria JSON fanno parte dell'eseguibile: l'installazione li scrive in `Scripts\thak-library\`.
pub const BRIDGE_LUA: &str = include_str!("../../bridge/bridge.lua");
pub const JSON_LUA: &str = include_str!("../../bridge/json.lua");
pub const KEY_DONE: &str = "procedura_completata";
pub const KEY_LAST_BACKUP: &str = "ultimo_backup";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Thak Library";
/// Argomento con cui Windows avvia l'app al login: parte nella barra di sistema, senza finestra.
pub const ARG_AUTOSTART: &str = "--autostart";
/// Avvio dal ponte all'apertura di REAPER (vedi `sync_app_path`).
pub const ARG_REAPER: &str = "--da-reaper";
/// Impostazione nel DB: "0" = REAPER non apre l'app. Attiva se manca.
pub const KEY_OPEN_WITH_REAPER: &str = "apri_con_reaper";

/// Scrive (o toglie) il percorso dell'app in `thak-library-ipc\app-path`: il ponte lo legge
/// all'avvio di REAPER e apre l'app. Solo la build installata: quella di sviluppo non si annuncia.
pub fn sync_app_path(ipc: &Path, on: bool) -> std::io::Result<()> {
    let file = ipc.join("app-path");
    if !on {
        return match fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    if cfg!(debug_assertions) {
        return Ok(());
    }
    fs::create_dir_all(ipc)?;
    fs::write(file, std::env::current_exe()?.display().to_string())
}
/// Argomento usato dal disinstallatore: pulizia del lato REAPER, poi uscita.
pub const ARG_CLEANUP: &str = "--cleanup";

/// Versione del ponte incluso (`local BRIDGE_VERSION = "x.y.z"`).
pub fn bridge_version() -> &'static str {
    BRIDGE_LUA
        .lines()
        .find_map(|l| l.trim().strip_prefix("local BRIDGE_VERSION = \"")?.strip_suffix('"'))
        .unwrap_or("?")
}

pub fn scripts_dir(res: &Path) -> PathBuf {
    res.join("Scripts")
}
pub fn bridge_dir(res: &Path) -> PathBuf {
    scripts_dir(res).join("thak-library")
}
pub fn startup_path(res: &Path) -> PathBuf {
    scripts_dir(res).join("__startup.lua")
}

/// Il blocco di avvio per la cartella del ponte (con la barra finale).
pub fn block(dir: &Path) -> String {
    let mut d = dir.display().to_string();
    if !d.ends_with('\\') {
        d.push('\\');
    }
    format!(
        "{BEGIN}\n\
-- Avvia il ponte di Thak Library all'apertura di REAPER. Per disattivarlo, cancella\n\
-- questo blocco (dalla riga BEGIN alla riga END); il resto del file non va toccato.\n\
THAK_BRIDGE_DIR = [[{d}]]\n\
do\n\
  local ok, err = pcall(dofile, THAK_BRIDGE_DIR .. \"bridge.lua\")\n\
  if not ok then reaper.ShowConsoleMsg(\"Thak Library: ponte non avviato: \" .. tostring(err) .. \"\\n\") end\n\
end\n\
{END}\n"
    )
}

/// Posizione del blocco nel testo: (inizio, fine esclusa, a capo finale compreso).
fn find_block(text: &str) -> Option<(usize, usize)> {
    let start = text.find(BEGIN)?;
    let end_rel = text[start..].find(END)?;
    let mut end = start + end_rel + END.len();
    if text[end..].starts_with("\r\n") {
        end += 2;
    } else if text[end..].starts_with('\n') {
        end += 1;
    }
    Some((start, end))
}

/// Cartella a cui punta il blocco esistente (`THAK_BRIDGE_DIR = [[…]]`).
pub fn block_dir(text: &str) -> Option<String> {
    let (s, e) = find_block(text)?;
    let b = &text[s..e];
    let i = b.find("THAK_BRIDGE_DIR = [[")? + "THAK_BRIDGE_DIR = [[".len();
    let j = b[i..].find("]]")?;
    Some(b[i..i + j].to_string())
}

/// Il testo con il blocco al posto di quello vecchio, o aggiunto in fondo. Il resto non cambia.
pub fn with_block(text: &str, block: &str) -> String {
    match find_block(text) {
        Some((s, e)) => format!("{}{}{}", &text[..s], block, &text[e..]),
        None if text.is_empty() => block.to_string(),
        None => {
            let sep = if text.ends_with('\n') { "\n" } else { "\n\n" };
            format!("{text}{sep}{block}")
        }
    }
}

/// Il testo senza il blocco (e senza la riga vuota che lo separava dal resto, se l'abbiamo aggiunta noi).
pub fn without_block(text: &str) -> String {
    match find_block(text) {
        Some((s, e)) => {
            let before = &text[..s];
            let before = before.strip_suffix("\n\n").map(|b| format!("{b}\n")).unwrap_or_else(|| before.to_string());
            format!("{before}{}", &text[e..])
        }
        None => text.to_string(),
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Status {
    pub resource_dir: Option<String>,
    pub resource_valid: bool,
    /// `assente`, `nostro` (punta a Scripts\thak-library), `altro` (punta altrove, es. la cartella di sviluppo).
    pub avvio: String,
    pub avvio_dir: Option<String>,
    pub ponte_installato: bool,
    /// Versione scritta in Scripts\thak-library\bridge.lua.
    pub ponte_versione_installata: Option<String>,
    pub ponte_versione_inclusa: String,
    pub completata: bool,
    pub avvio_windows: bool,
    pub ultimo_backup: Option<i64>,
}

pub fn status(res: Option<&Path>, valid: bool, completata: bool, ultimo_backup: Option<i64>) -> Status {
    let (avvio, avvio_dir, inst, ver) = match res {
        Some(r) => {
            let text = std::fs::read_to_string(startup_path(r)).unwrap_or_default();
            let dir = block_dir(&text);
            let ours = bridge_dir(r).display().to_string();
            let avvio = match &dir {
                None => "assente",
                Some(d) if same_dir(d, &ours) => "nostro",
                Some(_) => "altro",
            };
            let installed = std::fs::read_to_string(bridge_dir(r).join("bridge.lua")).ok();
            let ver = installed.as_deref().and_then(|t| {
                t.lines().find_map(|l| Some(l.trim().strip_prefix("local BRIDGE_VERSION = \"")?.strip_suffix('"')?.to_string()))
            });
            (avvio.to_string(), dir, installed.is_some() && bridge_dir(r).join("json.lua").exists(), ver)
        }
        None => ("assente".into(), None, false, None),
    };
    Status {
        resource_dir: res.map(|r| r.display().to_string()),
        resource_valid: valid,
        avvio,
        avvio_dir,
        ponte_installato: inst,
        ponte_versione_installata: ver,
        ponte_versione_inclusa: bridge_version().into(),
        completata,
        avvio_windows: autostart_enabled(),
        ultimo_backup,
    }
}

fn same_dir(a: &str, b: &str) -> bool {
    let n = |s: &str| s.trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase();
    n(a) == n(b)
}

/// Scrive il ponte in `Scripts\thak-library\` e il blocco in `__startup.lua`, dopo averne salvato
/// una copia in `Scripts\thak-library\__startup.lua.backup` (solo la prima volta: è l'originale).
pub fn install(res: &Path) -> Result<(), String> {
    let dir = bridge_dir(res);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    write_atomic(&dir.join("json.lua"), JSON_LUA)?;
    write_atomic(&dir.join("bridge.lua"), BRIDGE_LUA)?;
    let sp = startup_path(res);
    let old = match std::fs::read_to_string(&sp) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{}: {e}", sp.display())),
    };
    let backup = dir.join("__startup.lua.backup");
    if let Some(t) = &old {
        if !backup.exists() {
            write_atomic(&backup, t)?;
        }
    }
    let new = with_block(old.as_deref().unwrap_or(""), &block(&dir));
    if old.as_deref() != Some(new.as_str()) {
        write_atomic(&sp, &new)?;
    }
    Ok(())
}

/// Pulizia del lato REAPER: blocco di avvio, `Scripts\thak-library\` e, con `ipc`, la cartella IPC
/// (dall'app aperta no: il ponte in esecuzione la usa). Non tocca altro. Se `__startup.lua` resta
/// vuoto, lo si cancella (l'aveva creato l'app). Restituisce cosa ha fatto.
pub fn cleanup(res: &Path, ipc: bool) -> Vec<String> {
    let mut done = Vec::new();
    let sp = startup_path(res);
    if let Ok(t) = std::fs::read_to_string(&sp) {
        if find_block(&t).is_some() {
            let rest = without_block(&t);
            let r = if rest.trim().is_empty() { std::fs::remove_file(&sp) } else { write_atomic(&sp, &rest).map_err(std::io::Error::other) };
            done.push(match r {
                Ok(()) => format!("blocco tolto da {}", sp.display()),
                Err(e) => format!("ERRORE {}: {e}", sp.display()),
            });
        }
    }
    for d in [bridge_dir(res), res.join("thak-library-ipc")] {
        if d.exists() && (ipc || d == bridge_dir(res)) {
            done.push(match std::fs::remove_dir_all(&d) {
                Ok(()) => format!("cancellata {}", d.display()),
                Err(e) => format!("ERRORE {}: {e}", d.display()),
            });
        }
    }
    done
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("thak-tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

// ------------------------------------------------------------------ backup del DB

/// Copia coerente del DB (anche con l'app aperta e il WAL attivo).
pub fn backup_to(c: &rusqlite::Connection, dest: &Path) -> Result<(), String> {
    if dest.exists() {
        std::fs::remove_file(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    }
    c.execute("VACUUM INTO ?1", [dest.display().to_string()]).map_err(|e| e.to_string())?;
    Ok(())
}

pub const AUTO_EVERY_MS: i64 = 7 * 24 * 3600 * 1000;
pub const AUTO_KEEP: usize = 4;

/// Backup automatico settimanale in `<dati>\backup\thak-library-<data>.db`, tenendo gli ultimi 4.
pub fn auto_backup(c: &rusqlite::Connection, data: &Path, now_ms: i64) -> Result<Option<PathBuf>, String> {
    let last: i64 = crate::index::db::get_setting(c, KEY_LAST_BACKUP).and_then(|s| s.parse().ok()).unwrap_or(0);
    if now_ms - last < AUTO_EVERY_MS {
        return Ok(None);
    }
    let dir = data.join("backup");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(format!("thak-library-{}.db", date(now_ms)));
    backup_to(c, &dest)?;
    crate::index::db::set_setting(c, KEY_LAST_BACKUP, &now_ms.to_string()).map_err(|e| e.to_string())?;
    let mut old: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("thak-library-") && n.ends_with(".db")))
        .collect();
    old.sort();
    while old.len() > AUTO_KEEP {
        let _ = std::fs::remove_file(old.remove(0));
    }
    Ok(Some(dest))
}

/// `AAAA-MM-GG` (UTC) da millisecondi dall'epoca, senza dipendenze.
pub fn date(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    // algoritmo di Howard Hinnant (civil_from_days)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

// ------------------------------------------------------------------ avvio con Windows

#[cfg(windows)]
pub fn autostart_enabled() -> bool {
    let hk = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    hk.open_subkey(RUN_KEY).and_then(|k| k.get_value::<String, _>(RUN_VALUE)).is_ok()
}

#[cfg(windows)]
pub fn set_autostart(on: bool) -> Result<(), String> {
    let hk = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let (k, _) = hk.create_subkey(RUN_KEY).map_err(|e| e.to_string())?;
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        k.set_value(RUN_VALUE, &format!("\"{}\" {ARG_AUTOSTART}", exe.display())).map_err(|e| e.to_string())
    } else {
        match k.delete_value(RUN_VALUE) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}

#[cfg(not(windows))]
pub fn autostart_enabled() -> bool {
    false
}
#[cfg(not(windows))]
pub fn set_autostart(_: bool) -> Result<(), String> {
    Err("solo su Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocco_aggiunto_sostituito_tolto() {
        let b1 = block(Path::new(r"C:\R\Scripts\thak-library"));
        assert!(b1.contains(r"THAK_BRIDGE_DIR = [[C:\R\Scripts\thak-library\]]"));
        assert_eq!(block_dir(&b1).as_deref(), Some(r"C:\R\Scripts\thak-library\"));

        // file nuovo
        assert_eq!(with_block("", &b1), b1);
        // file dell'utente: il blocco va in fondo, il resto resta identico
        let user = "-- mio script\nreaper.Main_OnCommand(40001, 0)\n";
        let t = with_block(user, &b1);
        assert!(t.starts_with(user));
        assert_eq!(without_block(&t), user);
        // blocco vecchio che punta altrove: si sostituisce, non si duplica
        let old = with_block(user, &block(Path::new(r"C:\dev\bridge")));
        let t2 = with_block(&old, &b1);
        assert_eq!(t2.matches(BEGIN).count(), 1);
        assert_eq!(block_dir(&t2).as_deref(), Some(r"C:\R\Scripts\thak-library\"));
        assert!(t2.starts_with(user));
        // con le terminazioni di Windows
        let crlf = format!("a\r\n\r\n{}\r\nb\r\n", b1.trim_end().replace('\n', "\r\n"));
        assert_eq!(without_block(&crlf), "a\r\n\r\nb\r\n");
        // senza blocco non cambia nulla
        assert_eq!(without_block(user), user);
    }

    #[test]
    fn installa_e_pulisce() {
        let tmp = std::env::temp_dir().join(format!("thak-setup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let res = tmp.join("REAPER");
        std::fs::create_dir_all(scripts_dir(&res)).unwrap();
        std::fs::create_dir_all(res.join("thak-library-ipc").join("in")).unwrap();
        let user = "-- dell'utente\n";
        std::fs::write(startup_path(&res), user).unwrap();

        install(&res).unwrap();
        let s = status(Some(&res), true, false, None);
        assert_eq!(s.avvio, "nostro");
        assert!(s.ponte_installato);
        assert_eq!(s.ponte_versione_installata.as_deref(), Some(bridge_version()));
        assert_eq!(std::fs::read_to_string(bridge_dir(&res).join("__startup.lua.backup")).unwrap(), user);
        let text = std::fs::read_to_string(startup_path(&res)).unwrap();
        assert!(text.starts_with(user) && text.contains(BEGIN));
        install(&res).unwrap(); // una seconda volta: nessun doppione
        assert_eq!(std::fs::read_to_string(startup_path(&res)).unwrap().matches(BEGIN).count(), 1);

        let done = cleanup(&res, true);
        assert_eq!(done.len(), 3, "{done:?}");
        assert_eq!(std::fs::read_to_string(startup_path(&res)).unwrap(), user);
        assert!(!bridge_dir(&res).exists() && !res.join("thak-library-ipc").exists());

        // __startup.lua creato dall'app: alla pulizia sparisce
        std::fs::remove_file(startup_path(&res)).unwrap();
        install(&res).unwrap();
        assert_eq!(cleanup(&res, false).len(), 2, "senza la cartella IPC");
        cleanup(&res, true);
        assert!(!startup_path(&res).exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn versione_e_date() {
        assert!(bridge_version().split('.').count() == 3, "{}", bridge_version());
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(1_794_573_195_650), "2026-11-13");
        assert_eq!(date(951_782_400_000), "2000-02-29");
    }

    #[test]
    fn backup_coerente_e_rotazione() {
        let tmp = std::env::temp_dir().join(format!("thak-backup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let c = crate::index::db::open(&tmp.join("db.db")).unwrap();
        crate::index::db::set_setting(&c, "x", "1").unwrap();
        let day = 86_400_000;
        let t0 = 1_794_573_195_650;
        assert!(auto_backup(&c, &tmp, t0).unwrap().is_some());
        assert!(auto_backup(&c, &tmp, t0 + day).unwrap().is_none(), "meno di una settimana");
        for w in 1..=5 {
            auto_backup(&c, &tmp, t0 + w * 8 * day).unwrap().unwrap();
        }
        let n = std::fs::read_dir(tmp.join("backup")).unwrap().count();
        assert_eq!(n, AUTO_KEEP);
        // il backup si apre ed è un DB completo
        let last = std::fs::read_dir(tmp.join("backup")).unwrap().map(|e| e.unwrap().path()).max().unwrap();
        let b = rusqlite::Connection::open(&last).unwrap();
        assert_eq!(crate::index::db::get_setting(&b, "x").as_deref(), Some("1"));
        drop(b);
        drop(c);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
