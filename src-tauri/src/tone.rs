//! Preset di tono (descrizione §6.4): catene FX salvate come `.RfxChain` in
//! `FXChains\Thak Library\` più i metadati nel DB (nome, strumento, tag, note, copertina,
//! preferito, varianti). I percorsi delle varianti sono relativi alla cartella `FXChains`, con `/`,
//! cioè la forma che `TrackFX_AddByName` accetta (R1).

use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

type R<T> = rusqlite::Result<T>;

/// Sottocartella di `FXChains` dove l'app scrive (descrizione §3).
pub const OWN_DIR: &str = "Thak Library";
pub const STRUMENTI: &[&str] = &["basso", "chitarra", "voce", "batteria", "bus", "master", "altro"];

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ChainFx {
    /// Chiave nel formato dell'indice (`VST3: Pro-Q 4 (FabFilter)`, `JS: loser/3BandJoiner`).
    pub chiave: String,
    /// Plugin dell'indice corrispondente, se c'è (serve per la copertina).
    pub plugin_id: Option<i64>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Variante {
    pub id: i64,
    pub nome: String,
    pub path: String,
    pub fx: Vec<ChainFx>,
    /// Il file `.RfxChain` non esiste più.
    pub mancante: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Preset {
    pub id: i64,
    pub nome: String,
    pub strumento: String,
    pub note: String,
    pub tag: Vec<i64>,
    pub preferito: bool,
    pub copertina_plugin_id: Option<i64>,
    pub varianti: Vec<Variante>,
    pub creato_il: i64,
}

// ------------------------------------------------------------------ file .RfxChain

/// Chiavi degli FX di una catena, nell'ordine. Solo i blocchi di primo livello
/// (`<VST "…"`, `<JS …`, `<CLAP "…"`); i dati dei plugin (righe base64, blocchi annidati) si saltano.
pub fn parse_chain(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut depth = 0;
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix('<') {
            if depth == 0 {
                if let Some(k) = chain_key(rest) {
                    out.push(k);
                }
            }
            depth += 1;
        } else if t == ">" {
            depth = (depth - 1).max(0);
        }
    }
    out
}

/// Primo argomento della riga, tra virgolette o fino allo spazio.
fn first_arg(s: &str) -> Option<&str> {
    let s = s.trim_start();
    if let Some(q) = s.strip_prefix('"') {
        q.split('"').next()
    } else {
        s.split_whitespace().next()
    }
}

/// `VST "VSTi: X (Y)" …` → `VST2: X (Y)`; `JS loser/3BandJoiner ""` → `JS: loser/3BandJoiner`.
fn chain_key(rest: &str) -> Option<String> {
    let (kind, args) = rest.split_once(' ').unwrap_or((rest, ""));
    match kind {
        "VST" | "CLAP" | "DX" | "AU" | "LV2" => {
            let name = first_arg(args)?;
            let (prefix, tail) = name.split_once(": ")?;
            let prefix = match prefix.trim_end_matches('i') {
                "VST" => "VST2",
                p => p,
            };
            Some(format!("{prefix}: {tail}"))
        }
        "JS" => Some(format!("JS: {}", first_arg(args)?)),
        _ => None,
    }
}

/// Nome di file sicuro su Windows.
pub fn sanitize(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c })
        .collect();
    let t = t.trim().trim_end_matches('.').trim().to_string();
    if t.is_empty() { "tono".into() } else { t }
}

/// Percorso nuovo (relativo a FXChains) per una catena: `Thak Library/<nome>[ - <variante>].RfxChain`,
/// con un numero se il file esiste già.
pub fn new_chain_path(fxchains: &Path, nome: &str, variante: Option<&str>) -> String {
    let base = match variante {
        Some(v) => format!("{} - {}", sanitize(nome), sanitize(v)),
        None => sanitize(nome),
    };
    let mut n = 1;
    loop {
        let file = if n == 1 { format!("{base}.RfxChain") } else { format!("{base} ({n}).RfxChain") };
        if !fxchains.join(OWN_DIR).join(&file).exists() {
            return format!("{OWN_DIR}/{file}");
        }
        n += 1;
    }
}

pub fn abs_path(fxchains: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(fxchains.to_path_buf(), |p, part| p.join(part))
}

/// Scrive una catena nella cartella dell'app. Rifiuta qualunque percorso fuori da `Thak Library/`.
pub fn write_chain(fxchains: &Path, rel: &str, text: &str) -> Result<(), String> {
    if !is_own(rel) {
        return Err(format!("scrittura fuori da FXChains\\{OWN_DIR}: {rel}"));
    }
    let p = abs_path(fxchains, rel);
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))
}

/// La catena è un file dell'app (si può cancellare con il preset); le importate no.
pub fn is_own(rel: &str) -> bool {
    rel.starts_with(&format!("{OWN_DIR}/")) && !rel.contains("..")
}

/// Tutte le `.RfxChain` sotto `FXChains`, come percorsi relativi con `/`.
pub fn scan_fxchains(fxchains: &Path) -> Vec<String> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            let p = e.path();
            if p.is_dir() {
                walk(&p, &r, out);
            } else if name.to_lowercase().ends_with(".rfxchain") {
                out.push(r);
            }
        }
    }
    let mut out = vec![];
    walk(fxchains, "", &mut out);
    out.sort_by_key(|s| s.to_lowercase());
    out
}

/// Nome leggibile da un percorso: `Basso/clean bass.RfxChain` → `clean bass`.
pub fn name_from_path(rel: &str) -> String {
    let f = rel.rsplit('/').next().unwrap_or(rel);
    f.strip_suffix(".RfxChain").or_else(|| f.strip_suffix(".rfxchain")).unwrap_or(f).to_string()
}

// ------------------------------------------------------------------ DB

pub fn list(c: &Connection, fxchains: &Path) -> R<Vec<Preset>> {
    let plugin_ids: HashMap<String, i64> = c
        .prepare("SELECT chiave_reaper, id FROM plugin")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<R<_>>()?;
    let mut tags: HashMap<i64, Vec<i64>> = HashMap::new();
    for row in c.prepare("SELECT preset_id, tag_id FROM preset_tag ORDER BY tag_id")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))? {
        let (p, t): (i64, i64) = row?;
        tags.entry(p).or_default().push(t);
    }
    let mut vars: HashMap<i64, Vec<Variante>> = HashMap::new();
    for row in c
        .prepare("SELECT id, preset_id, nome, rfxchain_path FROM variante ORDER BY ordine, id")?
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?
    {
        let (id, preset, nome, path) = row?;
        let text = std::fs::read_to_string(abs_path(fxchains, &path));
        let fx = text
            .as_deref()
            .map(parse_chain)
            .unwrap_or_default()
            .into_iter()
            .map(|chiave| ChainFx { plugin_id: plugin_ids.get(&chiave).copied(), chiave })
            .collect();
        vars.entry(preset).or_default().push(Variante { id, nome, path, fx, mancante: text.is_err() });
    }
    c.prepare("SELECT id, nome, strumento, note, preferito, copertina_plugin_id, creato_il FROM preset_tono ORDER BY nome COLLATE NOCASE")?
        .query_map([], |r| {
            let id: i64 = r.get(0)?;
            Ok(Preset {
                id,
                nome: r.get(1)?,
                strumento: r.get::<_, Option<String>>(2)?.unwrap_or_else(|| "altro".into()),
                note: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                preferito: r.get(4)?,
                copertina_plugin_id: r.get(5)?,
                creato_il: r.get(6)?,
                tag: tags.remove(&id).unwrap_or_default(),
                varianti: vars.remove(&id).unwrap_or_default(),
            })
        })?
        .collect()
}

pub struct NewPreset<'a> {
    pub nome: &'a str,
    pub strumento: &'a str,
    pub note: &'a str,
    pub tag: &'a [i64],
    pub variante: &'a str,
    pub path: &'a str,
    pub copertina_plugin_id: Option<i64>,
}

pub fn create(c: &mut Connection, p: &NewPreset, now: i64) -> R<i64> {
    let tx = c.transaction()?;
    tx.execute(
        "INSERT INTO preset_tono (nome, strumento, note, copertina_plugin_id, preferito, creato_il) VALUES (?1, ?2, ?3, ?4, 0, ?5)",
        params![p.nome, p.strumento, p.note, p.copertina_plugin_id, now],
    )?;
    let id = tx.last_insert_rowid();
    tx.execute("INSERT INTO variante (preset_id, nome, rfxchain_path, ordine) VALUES (?1, ?2, ?3, 0)", params![id, p.variante, p.path])?;
    for t in p.tag {
        tx.execute("INSERT OR IGNORE INTO preset_tag (preset_id, tag_id) VALUES (?1, ?2)", params![id, t])?;
    }
    tx.commit()?;
    Ok(id)
}

pub fn update(c: &Connection, id: i64, nome: &str, strumento: &str, note: &str) -> R<()> {
    c.execute("UPDATE preset_tono SET nome = ?2, strumento = ?3, note = ?4 WHERE id = ?1", params![id, nome, strumento, note])?;
    Ok(())
}

pub fn set_tags(c: &mut Connection, id: i64, tags: &[i64]) -> R<()> {
    let tx = c.transaction()?;
    tx.execute("DELETE FROM preset_tag WHERE preset_id = ?1", [id])?;
    for t in tags {
        tx.execute("INSERT OR IGNORE INTO preset_tag (preset_id, tag_id) VALUES (?1, ?2)", params![id, t])?;
    }
    tx.commit()
}

pub fn set_favorite(c: &Connection, id: i64, on: bool) -> R<()> {
    c.execute("UPDATE preset_tono SET preferito = ?2 WHERE id = ?1", params![id, on])?;
    Ok(())
}

pub fn set_cover(c: &Connection, id: i64, plugin_id: Option<i64>) -> R<()> {
    c.execute("UPDATE preset_tono SET copertina_plugin_id = ?2 WHERE id = ?1", params![id, plugin_id])?;
    Ok(())
}

/// Elimina il preset e restituisce i percorsi delle sue varianti (il chiamante cancella i propri file).
pub fn delete(c: &mut Connection, id: i64) -> R<Vec<String>> {
    let tx = c.transaction()?;
    let paths = tx
        .prepare("SELECT rfxchain_path FROM variante WHERE preset_id = ?1")?
        .query_map([id], |r| r.get(0))?
        .collect::<R<Vec<String>>>()?;
    tx.execute("DELETE FROM mappatura WHERE (tipo = 'preset' AND ref = ?1) OR (tipo = 'variante' AND ref IN (SELECT CAST(id AS TEXT) FROM variante WHERE preset_id = ?2))", params![id.to_string(), id])?;
    tx.execute("DELETE FROM deck_voce WHERE tipo = 'preset' AND ref_id = ?1", [id])?;
    tx.execute("DELETE FROM preset_tono WHERE id = ?1", [id])?; // varianti e tag in cascata
    tx.commit()?;
    Ok(paths)
}

pub fn variant_add(c: &Connection, preset: i64, nome: &str, path: &str) -> R<i64> {
    let ordine: i64 = c.query_row("SELECT COALESCE(MAX(ordine) + 1, 0) FROM variante WHERE preset_id = ?1", [preset], |r| r.get(0))?;
    c.execute("INSERT INTO variante (preset_id, nome, rfxchain_path, ordine) VALUES (?1, ?2, ?3, ?4)", params![preset, nome, path, ordine])?;
    Ok(c.last_insert_rowid())
}

pub fn variant_rename(c: &Connection, id: i64, nome: &str) -> R<()> {
    c.execute("UPDATE variante SET nome = ?2 WHERE id = ?1", params![id, nome])?;
    Ok(())
}

/// Nuovo ordine delle varianti di un preset: la prima è quella che si carica di default.
pub fn variant_reorder(c: &mut Connection, preset: i64, ids: &[i64]) -> R<()> {
    let tx = c.transaction()?;
    for (i, id) in ids.iter().enumerate() {
        tx.execute("UPDATE variante SET ordine = ?3 WHERE id = ?1 AND preset_id = ?2", params![id, preset, i as i64])?;
    }
    tx.commit()
}

/// Toglie una variante (non l'ultima: un preset ha sempre almeno una catena). Restituisce il percorso.
pub fn variant_delete(c: &Connection, id: i64) -> Result<String, String> {
    let (preset, path): (i64, String) = c
        .query_row("SELECT preset_id, rfxchain_path FROM variante WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?;
    let n: i64 = c.query_row("SELECT COUNT(*) FROM variante WHERE preset_id = ?1", [preset], |r| r.get(0)).map_err(|e| e.to_string())?;
    if n <= 1 {
        return Err("è l'unica variante: per toglierla elimina il preset".into());
    }
    c.execute("DELETE FROM mappatura WHERE tipo = 'variante' AND ref = ?1", [id.to_string()]).map_err(|e| e.to_string())?;
    c.execute("DELETE FROM variante WHERE id = ?1", [id]).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Cosa caricare: la variante indicata o la prima del preset. (preset_id, nome per l'undo, percorso)
pub fn load_target(c: &Connection, preset: Option<i64>, variante: Option<i64>) -> Result<(i64, String, String), String> {
    let row = match variante {
        Some(v) => c.query_row(
            "SELECT p.id, p.nome, v.nome, v.rfxchain_path, (SELECT COUNT(*) FROM variante WHERE preset_id = p.id)
             FROM variante v JOIN preset_tono p ON p.id = v.preset_id WHERE v.id = ?1",
            [v],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?)),
        ),
        None => c.query_row(
            "SELECT p.id, p.nome, v.nome, v.rfxchain_path, (SELECT COUNT(*) FROM variante WHERE preset_id = p.id)
             FROM preset_tono p JOIN variante v ON v.preset_id = p.id WHERE p.id = ?1 ORDER BY v.ordine, v.id LIMIT 1",
            [preset.unwrap_or(-1)],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?)),
        ),
    }
    .optional()
    .map_err(|e| e.to_string())?
    .ok_or("preset o variante non trovati")?;
    let (id, p, v, path, n) = row;
    // nell'undo si legge anche la variante, se il preset ne ha più d'una
    let label = if n > 1 { format!("{p} ({v})") } else { p };
    Ok((id, label, path))
}

/// Percorsi già usati da qualche variante (per non importare due volte la stessa catena).
pub fn known_paths(c: &Connection) -> R<HashSet<String>> {
    c.prepare("SELECT rfxchain_path FROM variante")?.query_map([], |r| r.get::<_, String>(0).map(|s| s.to_lowercase()))?.collect()
}

/// Impostazione: un tono caricato con un clic, un tasto o una forma sostituisce la catena della
/// traccia (predefinito, scelta dell'utente del 09/12/2026) o si aggiunge in coda. La modalità Live
/// ha la sua.
const KEY_MODO: &str = "tono_modo";

pub fn load_mode(c: &Connection) -> &'static str {
    match crate::index::db::get_setting(c, KEY_MODO).as_deref() {
        Some("append") => "append",
        _ => "replace",
    }
}

pub fn set_load_mode(c: &Connection, mode: &str) -> R<()> {
    crate::index::db::set_setting(c, KEY_MODO, if mode == "append" { "append" } else { "replace" })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAIN: &str = r#"BYPASS 0 0
<VST "VST3: NeuralAmpModeler (Steven Atkinson)" NeuralAmpModeler.vst3 0 "" 784268059{F2AE} ""
  G/u+Lu5e7f4CAAAAAQ
  <NESTED
  >
>
FXID {03374910}
WAK 0 0
BYPASS 0 0
<VST "VSTi: ReaSynth (Cockos)" reasynth.dll 0 "" 1919251321<5653545265737972656173796E746800> ""
  eXNlcu5e7f4
>
BYPASS 1 0
<JS loser/3BandJoiner ""
  0 - - -
>
BYPASS 0 0
<JS "utility/volume adjustment" ""
>
BYPASS 0 0
<CLAP "CLAPi: Surge XT (Surge Synth Team)" org.surge-synth-team.surge-xt
>
"#;

    #[test]
    fn chiavi_della_catena() {
        assert_eq!(
            parse_chain(CHAIN),
            [
                "VST3: NeuralAmpModeler (Steven Atkinson)",
                "VST2: ReaSynth (Cockos)",
                "JS: loser/3BandJoiner",
                "JS: utility/volume adjustment",
                "CLAP: Surge XT (Surge Synth Team)",
            ]
        );
    }

    #[test]
    fn nomi_dei_file() {
        assert_eq!(sanitize("Basso: spinto / live?"), "Basso_ spinto _ live_");
        assert_eq!(sanitize("  ...  "), "tono");
        let d = std::env::temp_dir().join(format!("thak-fx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = new_chain_path(&d, "Basso", Some("pulito"));
        assert_eq!(p, "Thak Library/Basso - pulito.RfxChain");
        write_chain(&d, &p, "BYPASS 0 0\n").unwrap();
        assert_eq!(new_chain_path(&d, "Basso", Some("pulito")), "Thak Library/Basso - pulito (2).RfxChain");
        assert!(write_chain(&d, "altro.RfxChain", "x").is_err(), "solo dentro Thak Library");
        assert!(write_chain(&d, "Thak Library/../x.RfxChain", "x").is_err());
        std::fs::create_dir_all(d.join("Basso")).unwrap();
        std::fs::write(d.join("Basso").join("clean bass.RfxChain"), "").unwrap();
        assert_eq!(scan_fxchains(&d), ["Basso/clean bass.RfxChain", "Thak Library/Basso - pulito.RfxChain"]);
        assert_eq!(name_from_path("Basso/clean bass.RfxChain"), "clean bass");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn modo_di_caricamento() {
        let mut c = Connection::open_in_memory().unwrap();
        crate::index::db::migrate(&mut c).unwrap();
        assert_eq!(load_mode(&c), "replace", "predefinito: sostituisce");
        set_load_mode(&c, "append").unwrap();
        assert_eq!(load_mode(&c), "append");
        set_load_mode(&c, "boh").unwrap();
        assert_eq!(load_mode(&c), "replace");
    }

    #[test]
    fn preset_e_varianti() {
        let mut c = Connection::open_in_memory().unwrap();
        c.pragma_update(None, "foreign_keys", true).unwrap();
        crate::index::db::migrate(&mut c).unwrap();
        let d = std::env::temp_dir().join(format!("thak-fx2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        write_chain(&d, "Thak Library/A.RfxChain", CHAIN).unwrap();
        c.execute("INSERT INTO tag (nome) VALUES ('live')", []).unwrap();
        let id = create(&mut c, &NewPreset { nome: "Basso", strumento: "basso", note: "", tag: &[1], variante: "pulito", path: "Thak Library/A.RfxChain", copertina_plugin_id: None }, 5).unwrap();
        let v2 = variant_add(&c, id, "spinto", "Thak Library/B.RfxChain").unwrap();
        let l = list(&c, &d).unwrap();
        assert_eq!(l[0].tag, [1]);
        assert_eq!(l[0].varianti.len(), 2);
        assert_eq!(l[0].varianti[0].fx.len(), 5);
        assert!(!l[0].varianti[0].mancante);
        assert!(l[0].varianti[1].mancante, "B.RfxChain non esiste");
        // la prima variante è quella di default; il riordino la cambia
        assert_eq!(load_target(&c, Some(id), None).unwrap(), (id, "Basso (pulito)".into(), "Thak Library/A.RfxChain".into()));
        let v1 = l[0].varianti[0].id;
        variant_reorder(&mut c, id, &[v2, v1]).unwrap();
        assert_eq!(load_target(&c, Some(id), None).unwrap().2, "Thak Library/B.RfxChain");
        assert_eq!(load_target(&c, None, Some(v1)).unwrap().1, "Basso (pulito)");
        variant_delete(&c, v2).unwrap();
        assert!(variant_delete(&c, v1).is_err(), "l'ultima variante resta");
        assert_eq!(load_target(&c, Some(id), None).unwrap().1, "Basso", "una sola variante: niente nome nell'undo");
        assert!(known_paths(&c).unwrap().contains("thak library/a.rfxchain"));
        c.execute("INSERT INTO mappatura (sorgente, codice, tipo, ref) VALUES ('tasto', 'F1', 'preset', ?1)", [id.to_string()]).unwrap();
        assert_eq!(delete(&mut c, id).unwrap(), ["Thak Library/A.RfxChain"]);
        assert!(list(&c, &d).unwrap().is_empty());
        let n: i64 = c.query_row("SELECT COUNT(*) FROM mappatura", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "le mappature del preset se ne vanno con lui");
        let _ = std::fs::remove_dir_all(&d);
    }
}
