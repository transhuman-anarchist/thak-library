//! Varianti di caricamento di un plugin singolo (descrizione §4, iterazione 9): lo stesso plugin
//! con preset diversi. Una variante è un nome più il preset da applicare dopo il caricamento con
//! `TrackFX_SetPreset` / `TakeFX_SetPreset`: il nome come nel menu dei preset di REAPER, oppure
//! il percorso completo di un file `.vstpreset` (accettato da REAPER per i VST3).
//!
//! I preset disponibili si leggono dai file, in sola lettura:
//! - `<risorse>\presets\<tipo>-<file>.ini`: preset dell'utente salvati o importati in REAPER
//!   (anche da `.RPL`), sezioni `[PresetN]` con `Name=`;
//! - `<risorse>\presets\<tipo>-<file>-builtin.ini`: programmi di fabbrica che REAPER ha letto dal
//!   plugin, sezione `[factory]` con righe `00001=Nome`;
//! - `<risorse>\Effects\<jsfx>.rpl`: librerie di preset dei JSFX, caricate da REAPER in automatico;
//! - `.vstpreset` in `Documenti\VST3 Presets\<Marca>\<Plugin>` e nelle cartelle condivise.

use crate::index::files::mangle;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::{Path, PathBuf};

type R<T> = rusqlite::Result<T>;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Variant {
    pub id: i64,
    pub plugin_id: i64,
    pub nome: String,
    pub preset: String,
    /// `reaper`, `fabbrica`, `rpl`, `vstpreset` o `manuale`.
    pub fonte: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Found {
    pub nome: String,
    pub preset: String,
    pub fonte: &'static str,
    /// Sottocartella del `.vstpreset` (es. `Basics`), per raggruppare.
    pub gruppo: Option<String>,
}

// ---------------------------------------------------------------- scoperta dei preset

/// Radice con cui REAPER nomina i file dei preset di un plugin: il nome del file senza
/// estensione (VST, CLAP) o il percorso del JSFX con `/` → `_`. Confronto con `mangle`.
fn preset_stem(formato: &str, file: &str) -> String {
    let base = if formato == "JSFX" { file.to_string() } else { file.rsplit(['\\', '/']).next().unwrap_or(file).to_string() };
    let lower = base.to_lowercase();
    let cut = [".vst3", ".dll", ".clap", ".jsfx"].iter().find(|e| lower.ends_with(*e)).map(|e| base.len() - e.len());
    mangle(&base[..cut.unwrap_or(base.len())])
}

fn ini_prefixes(formato: &str) -> &'static [&'static str] {
    match formato {
        "VST3" => &["vst3-"],
        "VST2" => &["vst-", "vsti-"],
        "CLAP" => &["clap-"],
        "JSFX" => &["js-"],
        _ => &[],
    }
}

/// Nomi dei preset in un `.ini` di REAPER: `[PresetN] Name=` (utente) o `[factory] N=Nome` (fabbrica).
pub fn parse_preset_ini(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut sec = String::new();
    for line in text.lines() {
        let l = line.trim_end_matches('\r');
        if let Some(s) = l.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
            sec = s.to_lowercase();
        } else if sec.starts_with("preset") {
            if let Some(n) = l.strip_prefix("Name=") {
                out.push(n.to_string());
            }
        } else if sec == "factory" {
            if let Some((k, v)) = l.split_once('=') {
                if k.chars().all(|c| c.is_ascii_digit()) && !v.is_empty() {
                    out.push(v.to_string());
                }
            }
        }
    }
    out
}

/// Nomi dei preset in una libreria `.rpl`: righe `<PRESET \`nome\``. Restituisce anche il plugin
/// dell'intestazione (`<REAPER_PRESET_LIBRARY \`JS: x/y\``).
pub fn parse_rpl(text: &str) -> (Option<String>, Vec<String>) {
    let quoted = |s: &str| -> Option<String> {
        let s = s.trim();
        let (q, rest) = s.split_at(s.chars().next().map(char::len_utf8)?);
        let end = rest.find(q)?;
        Some(rest[..end].to_string())
    };
    let mut head = None;
    let mut names = Vec::new();
    for line in text.lines() {
        let l = line.trim_start();
        if let Some(r) = l.strip_prefix("<REAPER_PRESET_LIBRARY ") {
            head = quoted(r);
        } else if let Some(r) = l.strip_prefix("<PRESET ") {
            if let Some(n) = quoted(r) {
                names.push(n);
            }
        }
    }
    (head, names)
}

/// Cartelle standard dei `.vstpreset`: utente, condivisa, di fabbrica.
pub fn vstpreset_roots() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(u) = std::env::var("USERPROFILE") {
        v.push(Path::new(&u).join("Documents").join("VST3 Presets"));
    }
    for var in ["PROGRAMDATA", "COMMONPROGRAMFILES"] {
        if let Ok(d) = std::env::var(var) {
            v.push(Path::new(&d).join("VST3 Presets"));
        }
    }
    v.retain(|d| d.is_dir());
    v
}

fn walk_vstpresets(dir: &Path, base: &Path, depth: u32, out: &mut Vec<Found>) {
    if depth > 6 {
        return;
    }
    let Ok(it) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = it.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        if p.is_dir() {
            walk_vstpresets(&p, base, depth + 1, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("vstpreset")) {
            let gruppo = p.parent().and_then(|d| d.strip_prefix(base).ok()).map(|r| r.display().to_string()).filter(|s| !s.is_empty());
            out.push(Found {
                nome: p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                preset: p.display().to_string(),
                fonte: "vstpreset",
                gruppo,
            });
        }
    }
}

/// Plugin come serve alla scoperta.
pub struct Target<'a> {
    pub formato: &'a str,
    /// `percorso_file` dell'indice (VST: percorso completo; JSFX: percorso relativo a Effects).
    pub file: &'a str,
    pub nome: &'a str,
    pub marca: Option<&'a str>,
}

/// Tutti i preset noti per un plugin, senza doppioni di nome nella stessa fonte.
pub fn discover(resource_dir: &Path, vst_roots: &[PathBuf], t: &Target) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    let stem = preset_stem(t.formato, t.file);
    let push = |out: &mut Vec<Found>, nome: String, fonte: &'static str| {
        if !out.iter().any(|f| f.fonte == fonte && f.nome == nome) {
            out.push(Found { preset: nome.clone(), nome, fonte, gruppo: None });
        }
    };

    // .ini di REAPER (utente e fabbrica)
    if let Ok(it) = std::fs::read_dir(resource_dir.join("presets")) {
        let mut files: Vec<_> = it.flatten().map(|e| e.path()).collect();
        files.sort();
        for p in files {
            let Some(name) = p.file_stem().map(|s| s.to_string_lossy().into_owned()) else { continue };
            if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ini")) {
                continue;
            }
            let lower = name.to_lowercase();
            let Some(prefix) = ini_prefixes(t.formato).iter().find(|pr| lower.starts_with(*pr)) else { continue };
            let rest = &name[prefix.len()..];
            let (rest, fonte) = match rest.strip_suffix("-builtin") {
                Some(r) => (r, "fabbrica"),
                None => (rest, "reaper"),
            };
            if mangle(rest) != stem {
                continue;
            }
            let text = std::fs::read(&p).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            for n in parse_preset_ini(&text) {
                push(&mut out, n, fonte);
            }
        }
    }

    // .rpl accanto al JSFX
    if t.formato == "JSFX" {
        let effects = resource_dir.join("Effects");
        let rel = t.file.replace('/', "\\");
        let rel_noext = rel.strip_suffix(".jsfx").unwrap_or(&rel).to_string();
        for cand in [format!("{rel_noext}.rpl"), format!("{rel}.rpl")] {
            if let Ok(b) = std::fs::read(effects.join(&cand)) {
                let (_, names) = parse_rpl(&String::from_utf8_lossy(&b));
                for n in names {
                    // già nel .ini dell'utente (importato): una voce sola
                    if !out.iter().any(|f| f.nome == n) {
                        push(&mut out, n, "rpl");
                    }
                }
                break;
            }
        }
    }

    // .vstpreset: <radice>\<Marca>\<Plugin>\**
    if t.formato == "VST3" {
        let want = mangle(t.nome);
        for root in vst_roots {
            let Ok(vendors) = std::fs::read_dir(root) else { continue };
            for v in vendors.flatten().filter(|e| e.path().is_dir()) {
                let Ok(plugs) = std::fs::read_dir(v.path()) else { continue };
                for pl in plugs.flatten().filter(|e| e.path().is_dir()) {
                    if mangle(&pl.file_name().to_string_lossy()) == want {
                        walk_vstpresets(&pl.path(), &pl.path(), 0, &mut out);
                    }
                }
            }
        }
    }
    let _ = t.marca;
    out
}

// ---------------------------------------------------------------- varianti nel DB

pub fn list(c: &Connection) -> R<Vec<Variant>> {
    c.prepare("SELECT id, plugin_id, nome, preset, fonte FROM plugin_variante ORDER BY plugin_id, ordine, id")?
        .query_map([], row)?
        .collect()
}

pub fn of_plugin(c: &Connection, plugin_id: i64) -> R<Vec<Variant>> {
    c.prepare("SELECT id, plugin_id, nome, preset, fonte FROM plugin_variante WHERE plugin_id = ?1 ORDER BY ordine, id")?
        .query_map([plugin_id], row)?
        .collect()
}

pub fn get(c: &Connection, id: i64) -> R<Option<Variant>> {
    c.query_row("SELECT id, plugin_id, nome, preset, fonte FROM plugin_variante WHERE id = ?1", [id], row).optional()
}

fn row(r: &rusqlite::Row) -> R<Variant> {
    Ok(Variant { id: r.get(0)?, plugin_id: r.get(1)?, nome: r.get(2)?, preset: r.get(3)?, fonte: r.get(4)? })
}

pub fn add(c: &Connection, plugin_id: i64, nome: &str, preset: &str, fonte: &str) -> Result<i64, String> {
    let nome = nome.trim();
    if nome.is_empty() || preset.trim().is_empty() {
        return Err("nome e preset della variante non possono essere vuoti".into());
    }
    let e = |e: rusqlite::Error| e.to_string();
    if c.query_row("SELECT 1 FROM plugin_variante WHERE plugin_id = ?1 AND preset = ?2", params![plugin_id, preset], |_| Ok(()))
        .optional()
        .map_err(e)?
        .is_some()
    {
        return Err(format!("il preset «{nome}» è già una variante di questo plugin"));
    }
    let ord: i64 = c
        .query_row("SELECT COALESCE(MAX(ordine), -1) + 1 FROM plugin_variante WHERE plugin_id = ?1", [plugin_id], |r| r.get(0))
        .map_err(e)?;
    c.execute(
        "INSERT INTO plugin_variante (plugin_id, nome, preset, fonte, ordine) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![plugin_id, nome, preset, fonte, ord],
    )
    .map_err(e)?;
    Ok(c.last_insert_rowid())
}

pub fn rename(c: &Connection, id: i64, nome: &str) -> Result<(), String> {
    let nome = nome.trim();
    if nome.is_empty() {
        return Err("il nome della variante non può essere vuoto".into());
    }
    c.execute("UPDATE plugin_variante SET nome = ?2 WHERE id = ?1", params![id, nome]).map_err(|e| e.to_string())?;
    Ok(())
}

/// Elimina la variante e i tasti che la caricavano.
pub fn delete(c: &Connection, id: i64) -> R<()> {
    c.execute("DELETE FROM mappatura WHERE tipo = 'variante_plugin' AND ref = ?1", [id.to_string()])?;
    c.execute("DELETE FROM plugin_variante WHERE id = ?1", [id])?;
    Ok(())
}

pub fn reorder(c: &mut Connection, ids: &[i64]) -> R<()> {
    let tx = c.transaction()?;
    for (i, id) in ids.iter().enumerate() {
        tx.execute("UPDATE plugin_variante SET ordine = ?2 WHERE id = ?1", params![id, i as i64])?;
    }
    tx.commit()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::db::{migrate, sync};
    use crate::index::ini::{Entry, Format};

    #[test]
    fn ini_di_reaper() {
        let user = "[General]\nNbPresets=2\n[Preset0]\nData=AAAA\nName=chitarrina\n[Preset1]\nName=bass\n";
        assert_eq!(parse_preset_ini(user), vec!["chitarrina", "bass"]);
        let factory = "[factory]\n00001=Bit Crush\n00002=Cheap Toy\n";
        assert_eq!(parse_preset_ini(factory), vec!["Bit Crush", "Cheap Toy"]);
    }

    #[test]
    fn libreria_rpl() {
        let t = "<REAPER_PRESET_LIBRARY `JS: remaincalm_org/paranoia_mangler`\n  <PRESET `Full Reset`\n    MC4w\n  >\n  <PRESET `Stay Awhile`\n  >\n>\n";
        let (h, n) = parse_rpl(t);
        assert_eq!(h.as_deref(), Some("JS: remaincalm_org/paranoia_mangler"));
        assert_eq!(n, vec!["Full Reset", "Stay Awhile"]);
    }

    #[test]
    fn radici_dei_nomi() {
        assert_eq!(preset_stem("VST3", r"C:\VST3\FabFilter\FabFilter Pro-Q 4.vst3"), mangle("FabFilter Pro-Q 4"));
        assert_eq!(preset_stem("JSFX", "remaincalm_org/paranoia_mangler"), "remaincalm_org_paranoia_mangler");
        assert_eq!(preset_stem("VST2", r"C:\X\reaeq.dll"), "reaeq");
    }

    #[test]
    fn scoperta_da_file() {
        let d = std::env::temp_dir().join(format!("thak-var-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let pre = d.join("presets");
        std::fs::create_dir_all(&pre).unwrap();
        std::fs::write(pre.join("vst3-FabFilter Pro-Q 4-builtin.ini"), "[factory]\n00001=Program 1\n").unwrap();
        std::fs::write(pre.join("vst3-FabFilter Pro-Q 4.ini"), "[General]\nNbPresets=1\n[Preset0]\nName=Basso caldo\n").unwrap();
        std::fs::write(pre.join("vst3-FabFilter Pro-C 2.ini"), "[Preset0]\nName=Altro plugin\n").unwrap();
        std::fs::write(pre.join("js-loser_Saturation.ini"), "[Preset0]\nName=Calda\n").unwrap();
        let fx = d.join("Effects").join("loser");
        std::fs::create_dir_all(&fx).unwrap();
        std::fs::write(fx.join("Saturation.rpl"), "<REAPER_PRESET_LIBRARY `JS: loser/Saturation`\n<PRESET `Calda`\n>\n<PRESET `Fredda`\n>\n>").unwrap();
        let vp = d.join("VST3 Presets").join("Waldorf").join("Lector").join("Basics");
        std::fs::create_dir_all(&vp).unwrap();
        std::fs::write(vp.join("Latch.vstpreset"), b"VST3").unwrap();

        let q = discover(&d, &[], &Target { formato: "VST3", file: r"C:\VST3\FabFilter Pro-Q 4.vst3", nome: "Pro-Q 4", marca: Some("FabFilter") });
        let names: Vec<(&str, &str)> = q.iter().map(|f| (f.nome.as_str(), f.fonte)).collect();
        assert_eq!(names, vec![("Program 1", "fabbrica"), ("Basso caldo", "reaper")]);

        let js = discover(&d, &[], &Target { formato: "JSFX", file: "loser/Saturation", nome: "Saturation", marca: None });
        let names: Vec<(&str, &str)> = js.iter().map(|f| (f.nome.as_str(), f.fonte)).collect();
        assert_eq!(names, vec![("Calda", "reaper"), ("Fredda", "rpl")], "la voce importata non si ripete");

        let lec = discover(&d, &[d.join("VST3 Presets")], &Target { formato: "VST3", file: r"C:\VST3\Lector.vst3", nome: "Lector", marca: Some("Waldorf") });
        assert_eq!(lec.len(), 1);
        assert_eq!((lec[0].nome.as_str(), lec[0].gruppo.as_deref()), ("Latch", Some("Basics")));
        assert!(lec[0].preset.ends_with("Latch.vstpreset"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn varianti_nel_db() {
        let mut c = Connection::open_in_memory().unwrap();
        migrate(&mut c).unwrap();
        let e = Entry {
            key: "VST3: Krush (Tritik)".into(),
            name: "Krush".into(),
            vendor: Some("Tritik".into()),
            format: Format::Vst3,
            instrument: false,
            file: "Krush.vst3".into(),
            category: None,
            path: None,
            size: None,
        };
        sync(&mut c, &[e], 1).unwrap();
        let a = add(&c, 1, "Squeal", "Squeal", "fabbrica").unwrap();
        let b = add(&c, 1, "Punch", "Punch", "fabbrica").unwrap();
        assert!(add(&c, 1, "Ancora", "Squeal", "fabbrica").is_err(), "stesso preset due volte");
        assert!(add(&c, 1, " ", "x", "manuale").is_err());
        reorder(&mut c, &[b, a]).unwrap();
        assert_eq!(of_plugin(&c, 1).unwrap().iter().map(|v| v.nome.as_str()).collect::<Vec<_>>(), vec!["Punch", "Squeal"]);
        rename(&c, a, "Fischio").unwrap();
        c.execute("INSERT INTO mappatura (sorgente, codice, tipo, ref) VALUES ('tasto', 'F1', 'variante_plugin', ?1)", [a.to_string()]).unwrap();
        delete(&c, a).unwrap();
        assert_eq!(list(&c).unwrap().len(), 1);
        let n: i64 = c.query_row("SELECT COUNT(*) FROM mappatura", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "il tasto della variante eliminata si toglie");
        // il plugin eliminato porta via le varianti
        c.execute("DELETE FROM plugin", []).unwrap();
        assert!(list(&c).unwrap().is_empty());
    }
}
