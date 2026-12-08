//! Salute della libreria e progetti (descrizione §6.6, iterazione 8).
//!
//! - duplicati tra formati (stesso plugin in VST2, VST3, CLAP) e tra cartelle (stesso file in più
//!   cartelle di ricerca), con lo spazio recuperabile;
//! - plugin non caricabili: file che REAPER ha esaminato senza trovarci un plugin (R3) e plugin
//!   con la cattura della copertina fallita più volte;
//! - progetti: scansione dei `.RPP` nelle cartelle indicate, tabella plugin ↔ progetti, mancanti;
//! - "Controlla progetto": la lista dei plugin di un `.RPP`, con i mancanti.
//!
//! Sola lettura su tutto: l'app non cancella mai file di plugin né tocca i progetti.

use crate::index::{self, ScanReport, files::mangle, ini::token};
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const KEY_FOLDERS: &str = "cartelle_progetti";
pub const KEY_LAST: &str = "salute_ultimo_controllo";
pub const KEY_REPORT: &str = "salute_esito";
pub const KEY_IGNORED: &str = "salute_ignorati";
/// Controllo automatico: una volta al mese.
pub const MONTH_MS: i64 = 30 * 24 * 3600 * 1000;

// ---------------------------------------------------------------- parser dei .RPP

/// Un FX citato in un progetto, come lo scrive REAPER.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct FxRef {
    /// `VST`, `CLAP` o `JS`.
    pub tipo: String,
    /// Nome mostrato con il prefisso (`VST3: Pro-Q 4 (FabFilter)`); per i JSFX il percorso.
    pub nome: String,
    /// File del plugin (`FabFilter Pro-Q 4.vst3`), id CLAP o percorso JSFX.
    pub file: String,
}

/// Estrae gli FX di un `.RPP`, con il numero di istanze. Le righe sono del tipo
/// `<VST "VST3: Pro-Q 4 (FabFilter)" "FabFilter Pro-Q 4.vst3" 0 "" …`, `<CLAP "CLAP: X (Y)" com.y.x …`
/// e `<JS utility/volume ""`. Valgono ovunque: tracce, master, take FX, contenitori.
pub fn parse_rpp(text: &str) -> BTreeMap<FxRef, u32> {
    let mut out = BTreeMap::new();
    for line in text.lines() {
        let l = line.trim_start();
        if !l.starts_with('<') {
            continue;
        }
        let (tipo, rest) = if let Some(r) = l.strip_prefix("<VST ") {
            ("VST", r)
        } else if let Some(r) = l.strip_prefix("<CLAP ") {
            ("CLAP", r)
        } else if let Some(r) = l.strip_prefix("<JS ") {
            ("JS", r)
        } else {
            continue;
        };
        let Some((first, rest)) = token(rest) else {
            continue;
        };
        let fx = if tipo == "JS" {
            FxRef {
                tipo: tipo.into(),
                nome: first.into(),
                file: first.into(),
            }
        } else {
            let file = token(rest).map(|(f, _)| f).unwrap_or("");
            FxRef {
                tipo: tipo.into(),
                nome: first.into(),
                file: file.into(),
            }
        };
        *out.entry(fx).or_insert(0) += 1;
    }
    out
}

/// `VST3i: Nome (Marca)` → (`VST3`, `Nome (Marca)`). Il suffisso `i` degli strumenti si toglie.
fn split_prefix(nome: &str) -> (String, &str) {
    match nome.split_once(": ") {
        Some((p, rest)) => (p.trim_end_matches('i').to_ascii_uppercase(), rest.trim()),
        None => (String::new(), nome.trim()),
    }
}

fn base_name(p: &str) -> &str {
    p.rsplit(['\\', '/']).next().unwrap_or(p)
}

fn norm_js(p: &str) -> String {
    p.replace('\\', "/").to_lowercase()
}

// ---------------------------------------------------------------- risoluzione verso l'indice

#[derive(Debug, Clone)]
struct Known {
    id: i64,
    nome: String,
    formato: String,
    stato: String,
    /// Nome dopo il prefisso della chiave (`Pro-Q 4 (FabFilter)`).
    full: String,
}

/// Indice dei plugin del DB per riconoscere gli FX dei progetti: i VST per file (come fa REAPER),
/// poi per nome; i JSFX per percorso; i CLAP per nome.
pub struct Resolver {
    by_file: HashMap<String, Vec<Known>>,
    by_name: HashMap<(String, String), Vec<Known>>,
    by_js: HashMap<String, Known>,
}

/// Esito per un FX del progetto.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Resolved {
    pub plugin_id: Option<i64>,
    /// Nome del plugin nell'indice, se riconosciuto.
    pub plugin_nome: Option<String>,
    /// `ok`, `mancante` (era installato, il file non c'è più), `non_caricabile` o `sconosciuto`
    /// (mai visto nell'indice). Gli ultimi tre sono "mancanti" per il progetto.
    pub stato: String,
}

impl Resolved {
    pub fn missing(&self) -> bool {
        self.stato != "ok" && self.stato != "cattura_fallita"
    }
}

impl Resolver {
    pub fn new(c: &Connection) -> rusqlite::Result<Self> {
        let mut st =
            c.prepare("SELECT id, chiave_reaper, nome, formato, percorso_file, stato FROM plugin")?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, String>(5)?,
            ))
        })?;
        let mut me = Resolver {
            by_file: HashMap::new(),
            by_name: HashMap::new(),
            by_js: HashMap::new(),
        };
        for row in rows {
            let (id, chiave, nome, formato, path, stato) = row?;
            let (_, full) = split_prefix(&chiave);
            let k = Known {
                id,
                nome,
                formato: formato.clone(),
                stato,
                full: full.to_string(),
            };
            match formato.as_str() {
                "VST2" | "VST3" => {
                    if let Some(p) = &path {
                        me.by_file
                            .entry(mangle(base_name(p)))
                            .or_default()
                            .push(k.clone());
                    }
                    // le chiavi disambiguate sono il nome del file: non servono per nome
                    if chiave.contains(": ") {
                        me.by_name
                            .entry((formato, full.to_lowercase()))
                            .or_default()
                            .push(k);
                    }
                }
                "CLAP" => me
                    .by_name
                    .entry((formato, full.to_lowercase()))
                    .or_default()
                    .push(k),
                "JSFX" => {
                    if let Some(p) = &path {
                        me.by_js.insert(norm_js(p), k);
                    }
                }
                _ => {}
            }
        }
        Ok(me)
    }

    /// Tra più candidati vale quello installato; a parità, quello col nome uguale.
    fn pick<'a>(cands: impl Iterator<Item = &'a Known>, full: &str) -> Option<&'a Known> {
        let full = full.to_lowercase();
        cands.max_by_key(|k| {
            (
                k.stato != "mancante" && k.stato != "non_caricabile",
                k.full.to_lowercase() == full,
            )
        })
    }

    pub fn resolve(&self, fx: &FxRef) -> Resolved {
        let found = match fx.tipo.as_str() {
            "VST" => {
                let (prefix, full) = split_prefix(&fx.nome);
                let formato = if prefix == "VST3" { "VST3" } else { "VST2" };
                let by_file = self
                    .by_file
                    .get(&mangle(base_name(&fx.file)))
                    .and_then(|v| Self::pick(v.iter(), full));
                let usable = |k: &&Known| k.stato != "mancante" && k.stato != "non_caricabile";
                match by_file {
                    Some(k) if usable(&k) => Some(k),
                    // file non trovato o non più valido: un plugin installato con lo stesso nome e formato
                    other => self
                        .by_name
                        .get(&(formato.to_string(), full.to_lowercase()))
                        .and_then(|v| Self::pick(v.iter(), full))
                        .filter(usable)
                        .or(other),
                }
            }
            "CLAP" => {
                let (_, full) = split_prefix(&fx.nome);
                self.by_name
                    .get(&("CLAP".to_string(), full.to_lowercase()))
                    .and_then(|v| Self::pick(v.iter(), full))
            }
            "JS" => self.by_js.get(&norm_js(&fx.file)),
            _ => None,
        };
        match found {
            Some(k) => Resolved {
                plugin_id: Some(k.id),
                plugin_nome: Some(format!("{} · {}", k.nome, k.formato)),
                stato: k.stato.clone(),
            },
            None => Resolved {
                plugin_id: None,
                plugin_nome: None,
                stato: "sconosciuto".into(),
            },
        }
    }
}

// ---------------------------------------------------------------- "Controlla progetto"

#[derive(Debug, serde::Serialize)]
pub struct ProjectFx {
    pub tipo: String,
    pub nome: String,
    pub file: String,
    pub istanze: u32,
    #[serde(flatten)]
    pub esito: Resolved,
}

#[derive(Debug, serde::Serialize)]
pub struct ProjectCheck {
    pub fx: Vec<ProjectFx>,
    pub mancanti: usize,
}

/// I plugin di un progetto, mancanti per primi.
pub fn check_project(c: &Connection, text: &str) -> rusqlite::Result<ProjectCheck> {
    let r = Resolver::new(c)?;
    let mut fx: Vec<ProjectFx> = parse_rpp(text)
        .into_iter()
        .map(|(f, n)| ProjectFx {
            esito: r.resolve(&f),
            tipo: f.tipo,
            nome: f.nome,
            file: f.file,
            istanze: n,
        })
        .collect();
    fx.sort_by(|a, b| {
        b.esito
            .missing()
            .cmp(&a.esito.missing())
            .then_with(|| a.nome.to_lowercase().cmp(&b.nome.to_lowercase()))
    });
    let mancanti = fx.iter().filter(|f| f.esito.missing()).count();
    Ok(ProjectCheck { fx, mancanti })
}

// ---------------------------------------------------------------- scansione dei progetti

#[derive(Debug, Default, serde::Serialize, serde::Deserialize, Clone)]
pub struct ProjectScan {
    pub trovati: usize,
    /// Progetti letti di nuovo perché nuovi o modificati.
    pub letti: usize,
    /// Progetti spariti dalle cartelle, tolti dal DB.
    pub tolti: usize,
    pub errori: Vec<(String, String)>,
}

fn mtime_ms(p: &Path) -> i64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Tutti i `.RPP` sotto le cartelle (non i backup `.rpp-bak`, né le cartelle di backup automatico).
pub fn find_projects(folders: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(d: &Path, depth: u32, out: &mut Vec<PathBuf>) {
        if depth > 16 {
            return;
        }
        let Ok(it) = std::fs::read_dir(d) else { return };
        for e in it.flatten() {
            let Ok(t) = e.file_type() else { continue };
            let p = e.path();
            if t.is_dir() {
                walk(&p, depth + 1, out);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rpp")) {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    for f in folders {
        walk(f, 0, &mut out);
    }
    out.sort();
    out.dedup();
    out
}

/// Allinea le tabelle `progetto` e `progetto_fx` ai `.RPP` delle cartelle. Si rileggono solo i
/// file nuovi o con una data di modifica diversa. Il riconoscimento dei plugin si fa al momento
/// della lettura del rapporto, così segue l'indice senza riscansionare i progetti.
pub fn scan_projects(c: &mut Connection, folders: &[PathBuf]) -> rusqlite::Result<ProjectScan> {
    let files = find_projects(folders);
    let mut rep = ProjectScan {
        trovati: files.len(),
        ..Default::default()
    };
    let known: HashMap<String, (i64, Option<i64>)> = {
        let mut st = c.prepare("SELECT percorso, id, modificato_il FROM progetto")?;
        st.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?))))?
            .collect::<Result<_, _>>()?
    };
    let tx = c.transaction()?;
    let mut present = HashSet::new();
    for f in &files {
        let key = f.display().to_string();
        present.insert(key.clone());
        let m = mtime_ms(f);
        if let Some((_, Some(old))) = known.get(&key) {
            if *old == m {
                continue;
            }
        }
        let text = match std::fs::read(f) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                rep.errori.push((key, e.to_string()));
                continue;
            }
        };
        tx.execute(
            "INSERT INTO progetto (percorso, modificato_il) VALUES (?1, ?2)
             ON CONFLICT(percorso) DO UPDATE SET modificato_il = excluded.modificato_il",
            params![key, m],
        )?;
        let id: i64 = tx.query_row("SELECT id FROM progetto WHERE percorso = ?1", [&key], |r| {
            r.get(0)
        })?;
        tx.execute("DELETE FROM progetto_fx WHERE progetto_id = ?1", [id])?;
        let mut ins = tx.prepare("INSERT INTO progetto_fx (progetto_id, tipo, nome, file, istanze) VALUES (?1,?2,?3,?4,?5)")?;
        for (fx, n) in parse_rpp(&text) {
            ins.execute(params![id, fx.tipo, fx.nome, fx.file, n])?;
        }
        rep.letti += 1;
    }
    for (path, (id, _)) in &known {
        if !present.contains(path) {
            tx.execute("DELETE FROM progetto WHERE id = ?1", [id])?;
            rep.tolti += 1;
        }
    }
    tx.commit()?;
    Ok(rep)
}

// ---------------------------------------------------------------- rapporto

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DupItem {
    pub plugin_id: i64,
    pub formato: String,
    pub percorso: Option<String>,
    pub dimensione: Option<u64>,
    /// Il formato che si consiglia di tenere (CLAP, poi VST3, poi VST2).
    pub tenuto: bool,
    /// Progetti che usano questa copia: toglierla li romperebbe.
    pub progetti: usize,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DupFormats {
    pub nome: String,
    pub marca: Option<String>,
    pub voci: Vec<DupItem>,
    pub recuperabile: u64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Copy {
    pub percorso: String,
    pub dimensione: u64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DupFolders {
    pub file: String,
    pub copie: Vec<Copy>,
    /// Tutte le copie tranne la più grande.
    pub recuperabile: u64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Unloadable {
    pub file: String,
    pub percorso: Option<String>,
    pub dimensione: Option<u64>,
    /// `reaper` (REAPER non ci trova un plugin) o `cattura` (cattura della copertina fallita più volte).
    pub fonte: String,
    pub motivo: String,
    pub plugin_id: Option<i64>,
    pub ignorato: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Usage {
    pub plugin_id: i64,
    pub nome: String,
    pub formato: String,
    pub progetti: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Missing {
    pub tipo: String,
    pub nome: String,
    pub file: String,
    pub stato: String,
    pub progetti: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectRow {
    pub percorso: String,
    pub fx: usize,
    pub mancanti: usize,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Report {
    pub quando: i64,
    pub duplicati_formati: Vec<DupFormats>,
    pub duplicati_cartelle: Vec<DupFolders>,
    /// Somma delle copie ridondanti (ogni file contato una volta).
    pub spazio_recuperabile: u64,
    pub non_caricabili: Vec<Unloadable>,
    pub cartelle: Vec<String>,
    pub scansione: ProjectScan,
    pub progetti: Vec<ProjectRow>,
    pub usati: Vec<Usage>,
    pub mancanti: Vec<Missing>,
    /// Plugin installati mai usati nei progetti scansionati.
    pub mai_usati: usize,
}

const CAPTURE_REPEAT: i64 = 2;

fn format_rank(f: &str) -> u8 {
    match f {
        "CLAP" => 3,
        "VST3" => 2,
        "VST2" => 1,
        _ => 0,
    }
}

pub fn get_list(c: &Connection, key: &str) -> Vec<String> {
    index::db::get_setting(c, key)
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default()
}

pub fn set_list(c: &Connection, key: &str, v: &[String]) -> rusqlite::Result<()> {
    index::db::set_setting(c, key, &serde_json::to_string(v).unwrap_or_default())
}

/// Costruisce il rapporto dalla scansione dell'indice appena fatta e dalle tabelle dei progetti.
pub fn report(
    c: &Connection,
    scan: &ScanReport,
    pscan: ProjectScan,
    now: i64,
) -> rusqlite::Result<Report> {
    let ignored: HashSet<String> = get_list(c, KEY_IGNORED).into_iter().collect();

    // progetti e riconoscimento dei loro FX
    let resolver = Resolver::new(c)?;
    let mut uses: HashMap<i64, Vec<String>> = HashMap::new();
    let mut missing: BTreeMap<(String, String, String), (String, Vec<String>)> = BTreeMap::new();
    let mut progetti = Vec::new();
    {
        let mut st =
            c.prepare("SELECT id, percorso FROM progetto ORDER BY percorso COLLATE NOCASE")?;
        let projects: Vec<(i64, String)> = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let mut fx_st =
            c.prepare("SELECT tipo, nome, file FROM progetto_fx WHERE progetto_id = ?1")?;
        for (id, path) in projects {
            let refs: Vec<FxRef> = fx_st
                .query_map([id], |r| {
                    Ok(FxRef {
                        tipo: r.get(0)?,
                        nome: r.get(1)?,
                        file: r.get(2)?,
                    })
                })?
                .collect::<Result<_, _>>()?;
            let mut n_missing = 0;
            for f in &refs {
                let res = resolver.resolve(f);
                if let Some(pid) = res.plugin_id {
                    let v = uses.entry(pid).or_default();
                    if v.last() != Some(&path) {
                        v.push(path.clone());
                    }
                }
                if res.missing() {
                    n_missing += 1;
                    let e = missing
                        .entry((f.tipo.clone(), f.nome.clone(), f.file.clone()))
                        .or_insert((res.stato.clone(), vec![]));
                    e.1.push(path.clone());
                }
            }
            progetti.push(ProjectRow {
                percorso: path,
                fx: refs.len(),
                mancanti: n_missing,
            });
        }
    }

    // plugin installati
    struct P {
        id: i64,
        nome: String,
        marca: Option<String>,
        formato: String,
        path: Option<String>,
        size: Option<u64>,
        stato: String,
        tentativi: i64,
        motivo: Option<String>,
    }
    let plugins: Vec<P> = {
        let mut st = c.prepare(
            "SELECT id, nome, marca, formato, percorso_file, dimensione_byte, stato, cattura_tentativi, cattura_motivo
             FROM plugin ORDER BY nome COLLATE NOCASE",
        )?;
        st.query_map([], |r| {
            Ok(P {
                id: r.get(0)?,
                nome: r.get(1)?,
                marca: r.get(2)?,
                formato: r.get(3)?,
                path: r.get(4)?,
                size: r.get::<_, Option<i64>>(5)?.map(|s| s as u64),
                stato: r.get(6)?,
                tentativi: r.get(7)?,
                motivo: r.get(8)?,
            })
        })?
        .collect::<Result<_, _>>()?
    };
    let installed = |p: &P| p.stato != "mancante" && p.stato != "non_caricabile";

    let mut usati: Vec<Usage> = plugins
        .iter()
        .filter_map(|p| {
            uses.get(&p.id).map(|v| Usage {
                plugin_id: p.id,
                nome: p.nome.clone(),
                formato: p.formato.clone(),
                progetti: v.clone(),
            })
        })
        .collect();
    usati.sort_by(|a, b| {
        b.progetti
            .len()
            .cmp(&a.progetti.len())
            .then_with(|| a.nome.to_lowercase().cmp(&b.nome.to_lowercase()))
    });
    let mai_usati = plugins
        .iter()
        .filter(|p| installed(p) && !uses.contains_key(&p.id))
        .count();

    // duplicati tra formati: stesso nome e stessa marca in più formati (JSFX esclusi)
    let mut groups: BTreeMap<(String, String), Vec<&P>> = BTreeMap::new();
    for p in plugins
        .iter()
        .filter(|p| installed(p) && p.formato != "JSFX")
    {
        groups
            .entry((
                p.nome.to_lowercase(),
                p.marca.clone().unwrap_or_default().to_lowercase(),
            ))
            .or_default()
            .push(p);
    }
    // un file con più plugin (shell) si recupera solo se tutti i suoi plugin sono copie in più
    let mut ids_of_path: HashMap<&str, Vec<i64>> = HashMap::new();
    for p in plugins.iter().filter(|p| installed(p)) {
        if let Some(path) = &p.path {
            ids_of_path.entry(path.as_str()).or_default().push(p.id);
        }
    }
    let mut redundant: HashSet<i64> = HashSet::new();
    let mut dup_groups: Vec<(Vec<&P>, i64)> = Vec::new();
    for (_, v) in groups {
        let formats: HashSet<&str> = v.iter().map(|p| p.formato.as_str()).collect();
        if formats.len() < 2 {
            continue;
        }
        let keep = v.iter().max_by_key(|p| format_rank(&p.formato)).unwrap().id;
        for p in &v {
            if p.id != keep {
                redundant.insert(p.id);
            }
        }
        dup_groups.push((v, keep));
    }
    let mut counted: HashSet<String> = HashSet::new();
    let mut spazio = 0u64;
    let mut duplicati_formati = Vec::new();
    for (v, keep) in dup_groups {
        let mut rec = 0;
        let mut voci = Vec::new();
        for p in &v {
            if p.id != keep {
                if let (Some(path), Some(size)) = (&p.path, p.size) {
                    let whole = ids_of_path
                        .get(path.as_str())
                        .is_none_or(|ids| ids.iter().all(|i| redundant.contains(i)));
                    if whole && counted.insert(path.to_lowercase()) {
                        rec += size;
                    }
                }
            }
            voci.push(DupItem {
                plugin_id: p.id,
                formato: p.formato.clone(),
                percorso: p.path.clone(),
                dimensione: p.size,
                tenuto: p.id == keep,
                progetti: uses.get(&p.id).map_or(0, Vec::len),
            });
        }
        voci.sort_by_key(|d| std::cmp::Reverse(format_rank(&d.formato)));
        spazio += rec;
        duplicati_formati.push(DupFormats {
            nome: v[0].nome.clone(),
            marca: v[0].marca.clone(),
            voci,
            recuperabile: rec,
        });
    }

    // duplicati tra cartelle: stesso file in più cartelle di ricerca
    let mut duplicati_cartelle = Vec::new();
    for (file, copies) in &scan.copie_multiple {
        let max = copies.iter().map(|c| c.size).max().unwrap_or(0);
        let mut rec = 0;
        let mut skipped_max = false;
        for cp in copies {
            if cp.size == max && !skipped_max {
                skipped_max = true;
                continue;
            }
            if counted.insert(cp.path.display().to_string().to_lowercase()) {
                rec += cp.size;
            }
        }
        spazio += rec;
        let name = copies[0]
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or(file.clone());
        duplicati_cartelle.push(DupFolders {
            file: name,
            copie: copies
                .iter()
                .map(|c| Copy {
                    percorso: c.path.display().to_string(),
                    dimensione: c.size,
                })
                .collect(),
            recuperabile: rec,
        });
    }

    // non caricabili
    let mut non_caricabili: Vec<Unloadable> = Vec::new();
    for u in &scan.non_caricabili {
        let pid = plugins
            .iter()
            .find(|p| {
                p.stato == "non_caricabile"
                    && p.path
                        .as_deref()
                        .is_some_and(|x| mangle(base_name(x)) == mangle(&u.file))
            })
            .map(|p| p.id);
        non_caricabili.push(Unloadable {
            file: base_name(&u.path).to_string(),
            percorso: Some(u.path.clone()),
            dimensione: Some(u.size),
            fonte: "reaper".into(),
            motivo: "REAPER ha esaminato il file senza trovarci un plugin".into(),
            plugin_id: pid,
            ignorato: ignored.contains(&u.path),
        });
    }
    for p in plugins
        .iter()
        .filter(|p| p.stato == "cattura_fallita" && p.tentativi >= CAPTURE_REPEAT)
    {
        let key = format!("plugin:{}", p.id);
        non_caricabili.push(Unloadable {
            file: format!("{} · {}", p.nome, p.formato),
            percorso: p.path.clone().filter(|_| p.formato != "JSFX"),
            dimensione: p.size,
            fonte: "cattura".into(),
            motivo: format!(
                "cattura fallita {} volte: {}",
                p.tentativi,
                p.motivo.as_deref().unwrap_or("motivo sconosciuto")
            ),
            plugin_id: Some(p.id),
            ignorato: ignored.contains(&key),
        });
    }

    let mancanti = missing
        .into_iter()
        .map(|((tipo, nome, file), (stato, progetti))| Missing {
            tipo,
            nome,
            file,
            stato,
            progetti,
        })
        .collect();
    Ok(Report {
        quando: now,
        duplicati_formati,
        duplicati_cartelle,
        spazio_recuperabile: spazio,
        non_caricabili,
        cartelle: get_list(c, KEY_FOLDERS),
        scansione: pscan,
        progetti,
        usati,
        mancanti,
        mai_usati,
    })
}

/// Controllo completo: indice (cache di REAPER e file su disco), progetti, rapporto salvato nel DB.
pub fn check(
    db: &std::sync::Mutex<Connection>,
    resource_dir: &Path,
    now: i64,
) -> Result<Report, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let res = index::rescan(&mut db.lock().unwrap(), resource_dir)?;
    let folders: Vec<PathBuf> = get_list(&db.lock().unwrap(), KEY_FOLDERS)
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let pscan = {
        let mut c = db.lock().unwrap();
        scan_projects(&mut c, &folders).map_err(e)?
    };
    let c = db.lock().unwrap();
    let rep = report(&c, &res.scan, pscan, now).map_err(e)?;
    index::db::set_setting(&c, KEY_LAST, &now.to_string()).map_err(e)?;
    index::db::set_setting(
        &c,
        KEY_REPORT,
        &serde_json::to_string(&rep).map_err(|e| e.to_string())?,
    )
    .map_err(e)?;
    Ok(rep)
}

/// Rapporto dell'ultimo controllo, se c'è.
pub fn saved(c: &Connection) -> Option<Report> {
    index::db::get_setting(c, KEY_REPORT).and_then(|v| serde_json::from_str(&v).ok())
}

/// Il controllo mensile è dovuto (mai fatto, o l'ultimo ha più di 30 giorni).
pub fn due(c: &Connection, now: i64) -> bool {
    index::db::get_setting(c, KEY_LAST)
        .and_then(|v| v.parse::<i64>().ok())
        .is_none_or(|t| now - t >= MONTH_MS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::db::{migrate, sync};
    use crate::index::ini::{Entry, Format};

    const RPP: &str = r#"<REAPER_PROJECT 0.1 "7.27/win64" 1730000000
  <TRACK {AAA}
    NAME Basso
    <FXCHAIN
      <VST "VST3: Pro-Q 4 (FabFilter)" "FabFilter Pro-Q 4.vst3" 0 "" 934538646{ED57BD725C60467EA64DD2F400758B6F} ""
        bG9yZW0=
      >
      <VST "VST: Fuzz-Stone[Ge] (audiorammer)" "Fuzz-Stone(Ge) (x64).dll" 0 "" 1634104115<5653546166733366757A7A73746F6E65> ""
      >
      <VST "VST3: Krush (Tritik)" Krush.vst3 0 "" 1557971697{565354746B4B726B7275736800000000} ""
      >
      <JS utility/volume ""
      >
      <VST "VST3: Pro-Q 4 (FabFilter)" "FabFilter Pro-Q 4.vst3" 0 "" 934538646{ED57BD725C60467EA64DD2F400758B6F} ""
      >
    >
  >
  <TRACK {BBB}
    <FXCHAIN
      <VST "VST3: Guitar Rig 7 (Native Instruments)" "Guitar Rig 7.vst3" 0 "" 1145777300{5653544E692454677569746172207269} ""
      >
      <CLAP "CLAP: Surge XT (Surge Synth Team)" org.surge-synth-team.surge-xt ""
      >
      <VST "VSTi: Rinominato (Nessuno)" "Rinominato.dll" 0 "" 1<56> ""
      >
      <CONTAINER Container ""
      >
    >
  >
>
"#;

    fn mem() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        migrate(&mut c).unwrap();
        c
    }

    fn e(
        key: &str,
        name: &str,
        vendor: Option<&str>,
        format: Format,
        file: &str,
        path: Option<&str>,
        size: Option<u64>,
    ) -> Entry {
        Entry {
            key: key.into(),
            name: name.into(),
            vendor: vendor.map(Into::into),
            format,
            instrument: false,
            file: file.into(),
            category: None,
            path: path.map(Into::into),
            size,
        }
    }

    fn library(c: &mut Connection) {
        let entries = vec![
            e(
                "VST3: Pro-Q 4 (FabFilter)",
                "Pro-Q 4",
                Some("FabFilter"),
                Format::Vst3,
                "FabFilter_Pro_Q_4.vst3",
                Some(r"C:\VST3\FabFilter Pro-Q 4.vst3"),
                Some(40),
            ),
            e(
                "VST2: Pro-Q 4 (FabFilter)",
                "Pro-Q 4",
                Some("FabFilter"),
                Format::Vst2,
                "FabFilter_Pro_Q_4.dll",
                Some(r"C:\VST\FabFilter Pro-Q 4.dll"),
                Some(30),
            ),
            e(
                "VST2: Fuzz-Stone[Ge] (audiorammer)",
                "Fuzz-Stone[Ge]",
                Some("audiorammer"),
                Format::Vst2,
                "Fuzz_Stone_Ge___x64_.dll",
                Some(r"C:\VST\Fuzz-Stone(Ge) (x64).dll"),
                Some(5),
            ),
            e(
                "VST3: Krush (Tritik)",
                "Krush",
                Some("Tritik"),
                Format::Vst3,
                "Krush.vst3",
                Some(r"C:\VST3\Krush.vst3"),
                Some(7),
            ),
            e(
                "JS: utility/volume",
                "volume",
                None,
                Format::Js,
                "utility/volume",
                None,
                None,
            ),
            e(
                "VST3: Guitar Rig 7 (Native Instruments)",
                "Guitar Rig 7",
                Some("Native Instruments"),
                Format::Vst3,
                "Guitar_Rig_7.vst3",
                Some(r"C:\VST3\Guitar Rig 7.vst3"),
                Some(100),
            ),
        ];
        sync(c, &entries, 1).unwrap();
        // Guitar Rig disinstallato
        sync(c, &entries[..5], 2).unwrap();
    }

    #[test]
    fn parser_rpp() {
        let fx = parse_rpp(RPP);
        assert_eq!(fx.len(), 7, "{fx:#?}");
        let q = FxRef {
            tipo: "VST".into(),
            nome: "VST3: Pro-Q 4 (FabFilter)".into(),
            file: "FabFilter Pro-Q 4.vst3".into(),
        };
        assert_eq!(fx[&q], 2, "due istanze");
        assert!(
            fx.keys()
                .any(|f| f.tipo == "JS" && f.file == "utility/volume")
        );
        assert!(
            fx.keys().any(|f| f.tipo == "VST" && f.file == "Krush.vst3"),
            "file senza virgolette"
        );
        assert!(
            fx.keys()
                .any(|f| f.tipo == "CLAP" && f.file == "org.surge-synth-team.surge-xt")
        );
        assert!(!fx.keys().any(|f| f.nome.contains("Container")));
    }

    #[test]
    fn controlla_progetto() {
        let mut c = mem();
        library(&mut c);
        let r = check_project(&c, RPP).unwrap();
        let by = |n: &str| r.fx.iter().find(|f| f.nome.contains(n)).unwrap();
        assert_eq!(by("Pro-Q 4").esito.stato, "ok");
        assert_eq!(
            by("Pro-Q 4").esito.plugin_nome.as_deref(),
            Some("Pro-Q 4 · VST3"),
            "VST3 per file, non il VST2 omonimo"
        );
        assert_eq!(
            by("Fuzz-Stone").esito.stato,
            "ok",
            "nome del file con parentesi e trattini"
        );
        assert_eq!(by("Krush").esito.stato, "ok");
        assert_eq!(by("utility/volume").esito.stato, "ok");
        assert_eq!(by("Guitar Rig").esito.stato, "mancante");
        assert_eq!(by("Surge").esito.stato, "sconosciuto");
        assert_eq!(by("Rinominato").esito.stato, "sconosciuto");
        assert_eq!(r.mancanti, 3);
        assert!(
            r.fx[..3].iter().all(|f| f.esito.missing()),
            "mancanti per primi"
        );
    }

    #[test]
    fn plugin_rinominato_a_mano() {
        // il file nel progetto non c'è più (rinominato su disco): mancante, anche se il nome è noto
        let mut c = mem();
        library(&mut c);
        let rpp = r#"<VST "VST3: Krush (Tritik)" "Krush vecchio.vst3" 0 "" 1{56} """#;
        let r = check_project(&c, rpp).unwrap();
        assert_eq!(
            r.fx[0].esito.stato, "ok",
            "stesso nome e formato installato: REAPER lo trova"
        );
        let rpp = r#"<VST "VST3: Krush RINOMINATO (Tritik)" "Krush RINOMINATO.vst3" 0 "" 1{56} """#;
        let r = check_project(&c, rpp).unwrap();
        assert_eq!(
            (r.mancanti, r.fx[0].esito.stato.as_str()),
            (1, "sconosciuto")
        );
    }

    #[test]
    fn rapporto_duplicati_progetti() {
        let mut c = mem();
        library(&mut c);
        let d = std::env::temp_dir().join(format!("thak-health-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sotto")).unwrap();
        std::fs::write(d.join("a.rpp"), RPP).unwrap();
        std::fs::write(
            d.join("sotto").join("b.RPP"),
            r#"<VST "VST: Pro-Q 4 (FabFilter)" "FabFilter Pro-Q 4.dll" 0 "" 1<56> """#,
        )
        .unwrap();
        std::fs::write(d.join("a.rpp-bak"), RPP).unwrap();
        set_list(&c, KEY_FOLDERS, &[d.display().to_string()]).unwrap();

        let ps = scan_projects(&mut c, &[d.clone()]).unwrap();
        assert_eq!((ps.trovati, ps.letti), (2, 2), "i .rpp-bak non contano");
        let ps = scan_projects(&mut c, &[d.clone()]).unwrap();
        assert_eq!(ps.letti, 0, "invariati: non si rileggono");

        let scan = ScanReport {
            copie_multiple: vec![(
                "krush.vst3".into(),
                vec![
                    index::files::FileInfo {
                        path: r"C:\VST3\Krush.vst3".into(),
                        size: 7,
                    },
                    index::files::FileInfo {
                        path: r"D:\VST3\Krush.vst3".into(),
                        size: 7,
                    },
                ],
            )],
            ..Default::default()
        };
        let r = report(&c, &scan, ps, 10).unwrap();
        assert_eq!(r.duplicati_formati.len(), 1);
        let g = &r.duplicati_formati[0];
        assert_eq!(
            (g.nome.as_str(), g.recuperabile),
            ("Pro-Q 4", 30),
            "si tiene il VST3, si recupera il VST2"
        );
        assert!(g.voci[0].tenuto && g.voci[0].formato == "VST3");
        assert_eq!(g.voci[1].progetti, 1, "il VST2 è usato da b.RPP");
        assert_eq!(r.duplicati_cartelle[0].recuperabile, 7);
        assert_eq!(r.spazio_recuperabile, 37);
        assert_eq!(r.progetti.len(), 2);
        assert_eq!(r.mancanti.len(), 3, "{:#?}", r.mancanti);
        let gr = r
            .mancanti
            .iter()
            .find(|m| m.nome.contains("Guitar Rig"))
            .unwrap();
        assert_eq!((gr.stato.as_str(), gr.progetti.len()), ("mancante", 1));
        let pq = r
            .usati
            .iter()
            .find(|u| u.nome == "Pro-Q 4" && u.formato == "VST3")
            .unwrap();
        assert_eq!(pq.progetti.len(), 1);
        assert_eq!(r.mai_usati, 0);

        // un progetto cancellato esce dal DB
        std::fs::remove_file(d.join("sotto").join("b.RPP")).unwrap();
        let ps = scan_projects(&mut c, &[d.clone()]).unwrap();
        assert_eq!(ps.tolti, 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn controllo_mensile() {
        let c = mem();
        assert!(due(&c, 1000));
        index::db::set_setting(&c, KEY_LAST, "1000").unwrap();
        assert!(!due(&c, 1000 + MONTH_MS - 1));
        assert!(due(&c, 1000 + MONTH_MS));
    }
}
