//! Parser delle cache dei plugin di REAPER (sola lettura). Formati documentati in
//! THAK-LIBRARY_iterazioni.md, iterazione 1.

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Format {
    Vst2,
    Vst3,
    Clap,
    Js,
}

impl Format {
    pub fn as_str(self) -> &'static str {
        match self {
            Format::Vst2 => "VST2",
            Format::Vst3 => "VST3",
            Format::Clap => "CLAP",
            Format::Js => "JSFX",
        }
    }
    /// Prefisso accettato da `TrackFX_AddByName` che forza il formato (iterazione 0).
    fn key_prefix(self) -> &'static str {
        match self {
            Format::Vst2 => "VST2",
            Format::Vst3 => "VST3",
            Format::Clap => "CLAP",
            Format::Js => "JS",
        }
    }
}

/// Un plugin come risulta dalle cache di REAPER.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Entry {
    /// Chiave per `TrackFX_AddByName`, es. `VST3: Pro-Q 4 (FabFilter)`.
    pub key: String,
    /// Nome senza marca, es. `Pro-Q 4`.
    pub name: String,
    pub vendor: Option<String>,
    pub format: Format,
    pub instrument: bool,
    /// File del plugin (VST) o percorso relativo a Effects (JSFX); per CLAP il file .clap.
    pub file: String,
    /// Categorie da `reaper-fxtags.ini` (solo VST), separate da `|`.
    pub category: Option<String>,
    /// Percorso completo e dimensione su disco (solo VST, risolti da `files`).
    pub path: Option<String>,
    pub size: Option<u64>,
}

/// Separa `Nome (Marca) (32 out)` in nome e marca. Il suffisso dei canali `(N out)` si scarta.
pub fn split_name_vendor(full: &str) -> (String, Option<String>) {
    let mut s = full.trim();
    if let Some(i) = s.rfind(" (") {
        let tail = &s[i + 2..];
        if tail.ends_with(" out)") && tail[..tail.len() - 5].chars().all(|c| c.is_ascii_digit()) {
            s = &s[..i];
        }
    }
    if s.ends_with(')') {
        // parentesi bilanciate dalla fine: la marca può contenere parentesi solo in casi rari
        let mut depth = 0;
        for (i, c) in s.char_indices().rev() {
            match c {
                ')' => depth += 1,
                '(' => {
                    depth -= 1;
                    if depth == 0 {
                        let name = s[..i].trim_end();
                        if !name.is_empty() {
                            return (name.to_string(), Some(s[i + 1..s.len() - 1].to_string()));
                        }
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    (s.to_string(), None)
}

fn sections(text: &str) -> HashMap<String, Vec<(&str, &str)>> {
    let mut out: HashMap<String, Vec<(&str, &str)>> = HashMap::new();
    let mut cur = String::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            cur = s.to_string();
            out.entry(cur.clone()).or_default();
        } else if let Some((k, v)) = line.split_once('=') {
            out.entry(cur.clone()).or_default().push((k, v));
        }
    }
    out
}

/// Esito del parsing: plugin validi più righe scartate, con il motivo.
#[derive(Debug, Default)]
pub struct Parsed {
    pub entries: Vec<Entry>,
    pub skipped: Vec<(String, &'static str)>,
}

/// `reaper-vstplugins64.ini`, sezione `[vstcache]`:
/// `file=<data hex>,<uid>[{guid VST3}],<Nome (Marca)>[!!!VSTi]`.
/// Le righe con la sola data sono file che REAPER ha esaminato ma che non espongono un plugin.
pub fn parse_vst(text: &str) -> Parsed {
    let mut p = Parsed::default();
    let secs = sections(text);
    for (file, val) in secs.get("vstcache").map(Vec::as_slice).unwrap_or(&[]) {
        let parts: Vec<&str> = val.splitn(3, ',').collect();
        if parts.len() < 3 || parts[2].trim().is_empty() {
            p.skipped.push((file.to_string(), "nessun plugin nel file"));
            continue;
        }
        let lower = file.to_ascii_lowercase();
        let format = if lower.ends_with(".vst3") {
            Format::Vst3
        } else if lower.ends_with(".dll") {
            Format::Vst2
        } else {
            p.skipped.push((file.to_string(), "estensione sconosciuta"));
            continue;
        };
        let (full, instrument) = match parts[2].strip_suffix("!!!VSTi") {
            Some(f) => (f, true),
            None => (parts[2], false),
        };
        let (name, vendor) = split_name_vendor(full);
        p.entries.push(Entry {
            key: format!("{}: {}", format.key_prefix(), full.trim()),
            name,
            vendor,
            format,
            instrument,
            file: file.to_string(),
            category: None,
            path: None,
            size: None,
        });
    }
    p
}

/// `reaper-clapplugins64.ini`: una sezione per file `.clap`, con `_=<data>` e una riga per
/// plugin `<id>=<flag>|<Nome (Marca)>`; flag 1 = strumento.
/// NB: formato non ancora visto su un file reale dell'utente (nessun CLAP installato).
pub fn parse_clap(text: &str) -> Parsed {
    let mut p = Parsed::default();
    let mut secs: Vec<_> = sections(text).into_iter().collect();
    secs.sort_by(|a, b| a.0.cmp(&b.0));
    for (file, rows) in secs {
        for (id, val) in rows {
            if id == "_" {
                continue;
            }
            let Some((flags, full)) = val.split_once('|') else {
                p.skipped.push((format!("{file}:{id}"), "riga CLAP senza nome"));
                continue;
            };
            let (name, vendor) = split_name_vendor(full);
            p.entries.push(Entry {
                key: format!("CLAP: {}", full.trim()),
                name,
                vendor,
                format: Format::Clap,
                instrument: flags.trim().parse::<u32>().map(|f| f & 1 == 1).unwrap_or(false),
                file: file.clone(),
                category: None,
                path: None,
                size: None,
            });
        }
    }
    p
}

/// Legge un token: tra virgolette (può contenere spazi) oppure fino al prossimo spazio.
pub(crate) fn token(s: &str) -> Option<(&str, &str)> {
    let s = s.trim_start();
    if let Some(rest) = s.strip_prefix('"') {
        let end = rest.find('"')?;
        Some((&rest[..end], &rest[end + 1..]))
    } else if s.is_empty() {
        None
    } else {
        let end = s.find(' ').unwrap_or(s.len());
        Some((&s[..end], &s[end..]))
    }
}

/// `reaper-jsfx.ini`: righe `NAME <percorso> "JS: <nome>"` (le righe `REV` e `TAGS` sono
/// indici inversi e parole chiave, non plugin). La chiave usa il percorso, univoco.
pub fn parse_jsfx(text: &str) -> Parsed {
    let mut p = Parsed::default();
    for line in text.lines() {
        let Some(rest) = line.trim_end_matches('\r').strip_prefix("NAME ") else { continue };
        let Some((path, rest)) = token(rest) else {
            p.skipped.push((line.to_string(), "riga NAME illeggibile"));
            continue;
        };
        let display = token(rest).map(|(d, _)| d).unwrap_or(path);
        let full = display.strip_prefix("JS: ").unwrap_or(display);
        // Nei JSFX le parentesi finali descrivono quasi sempre una variante, es. "3x3 EQ (1-Pole
        // Crossover)": si riconosce come marca solo "(Cockos)", gli effetti di serie.
        let (name, vendor) = match full.strip_suffix(" (Cockos)") {
            Some(n) => (n.to_string(), Some("Cockos".to_string())),
            None => (full.to_string(), None),
        };
        p.entries.push(Entry {
            key: format!("JS: {path}"),
            name,
            vendor,
            format: Format::Js,
            instrument: false,
            file: path.to_string(),
            category: None,
            path: None,
            size: None,
        });
    }
    p
}

/// Se due file VST espongono lo stesso nome (es. `soloc.dll` e `poulin_soloc_head_v2_11_sse.dll`),
/// la chiave per nome è ambigua: per quelle voci si usa il nome del file, che
/// `TrackFX_AddByName` accetta (verificato con `reaeq.dll` in iterazione 0).
pub fn disambiguate(entries: &mut [Entry]) {
    let mut count: HashMap<String, usize> = HashMap::new();
    for e in entries.iter() {
        *count.entry(e.key.clone()).or_default() += 1;
    }
    for e in entries.iter_mut() {
        if count[&e.key] > 1 && matches!(e.format, Format::Vst2 | Format::Vst3) {
            // nome reale del file se risolto su disco: quello della cache ha `_` al posto di spazi e trattini
            e.key = e
                .path
                .as_deref()
                .and_then(|p| std::path::Path::new(p).file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| e.file.clone());
        }
    }
}

/// `reaper-fxtags.ini`: sezioni `[developer]` (`file=Marca`) e `[category]`
/// (`file=Cat1|Cat2`), indicizzate per nome del file del plugin (solo VST2/VST3).
#[derive(Debug, Default)]
pub struct FxTags {
    pub developer: HashMap<String, String>,
    pub category: HashMap<String, String>,
}

pub fn parse_fxtags(text: &str) -> FxTags {
    let secs = sections(text);
    let map = |name: &str| -> HashMap<String, String> {
        secs.get(name)
            .map(|rows| rows.iter().map(|(k, v)| (k.to_ascii_lowercase(), v.to_string())).collect())
            .unwrap_or_default()
    };
    FxTags { developer: map("developer"), category: map("category") }
}

/// Applica marca e categoria di REAPER agli FX VST. La marca della cache ha la precedenza
/// se presente (è quella che compare nella chiave); quella di fxtags la integra.
pub fn apply_tags(entries: &mut [Entry], tags: &FxTags) {
    for e in entries.iter_mut().filter(|e| matches!(e.format, Format::Vst2 | Format::Vst3)) {
        let f = e.file.to_ascii_lowercase();
        if e.vendor.is_none() {
            e.vendor = tags.developer.get(&f).cloned();
        }
        e.category = tags.category.get(&f).cloned();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nome_e_marca() {
        assert_eq!(split_name_vendor("Pro-Q 4 (FabFilter)"), ("Pro-Q 4".into(), Some("FabFilter".into())));
        assert_eq!(
            split_name_vendor("EZdrummer 3 (Toontrack) (32 out)"),
            ("EZdrummer 3".into(), Some("Toontrack".into()))
        );
        assert_eq!(
            split_name_vendor("Poulin_LeCab2 (x86) (LePou Plugins)"),
            ("Poulin_LeCab2 (x86)".into(), Some("LePou Plugins".into()))
        );
        assert_eq!(split_name_vendor("Saturation"), ("Saturation".into(), None));
    }

    #[test]
    fn vst_righe_sintetiche() {
        let ini = "[vstcache]\r\n\
            reaeq.dll=001D3C524954DD01,1919247729,ReaEQ (Cockos)\r\n\
            Foo_dsp.dll=03FA6D546029DC01\r\n\
            One.vst3=0097F12153C5DB01,504970876{9240FC4010CD45A0B7DACECADDC2E97A,One (FabFilter)!!!VSTi\r\n\
            [xvst3_compat]\r\n\
            5653=751A - x.vst3/IPluginCompatibility\r\n";
        let p = parse_vst(ini);
        assert_eq!(p.entries.len(), 2);
        assert_eq!(p.entries[0].key, "VST2: ReaEQ (Cockos)");
        assert_eq!(p.entries[1].key, "VST3: One (FabFilter)");
        assert!(p.entries[1].instrument);
        assert_eq!(p.skipped, vec![("Foo_dsp.dll".to_string(), "nessun plugin nel file")]);
    }

    #[test]
    fn jsfx_percorsi_con_spazi() {
        let ini = "VERSION 1\nNAME utility/chanmix2 \"JS: Stereo Channel Volume/Pan/Polarity Control\"\n\
            NAME \"IX/MIDI_Tool II\" \"JS: MIDI Tool v2\"\n\
            NAME analysis/gfxscope \"JS: Oscilloscope Meter (Cockos)\"\n\
            NAME sstillwell/3x3_6dbSlope \"JS: 3x3 EQ (1-Pole Crossover)\"\n\
            REV \"3-Band EQ\" loser/3BandEQ\nTAGS analysis/gfxscope \"analysis scope meter\"\n";
        let p = parse_jsfx(ini);
        let keys: Vec<_> = p.entries.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, ["JS: utility/chanmix2", "JS: IX/MIDI_Tool II", "JS: analysis/gfxscope", "JS: sstillwell/3x3_6dbSlope"]);
        assert_eq!((p.entries[3].name.as_str(), p.entries[3].vendor.as_deref()), ("3x3 EQ (1-Pole Crossover)", None));
        assert_eq!(p.entries[2].name, "Oscilloscope Meter");
        assert_eq!(p.entries[2].vendor.as_deref(), Some("Cockos"));
    }

    #[test]
    fn clap_formato_atteso() {
        let ini = "[Surge XT.clap]\n_=00AABBCC\norg.surge-synth-team.surge-xt=1|Surge XT (Surge Synth Team)\n\
            org.surge-synth-team.surge-xt-fx=0|Surge XT Effects (Surge Synth Team)\n";
        let p = parse_clap(ini);
        assert_eq!(p.entries.len(), 2);
        assert_eq!(p.entries[0].key, "CLAP: Surge XT (Surge Synth Team)");
        assert!(p.entries[0].instrument);
        assert!(!p.entries[1].instrument);
    }

    #[test]
    fn fxtags_marca_e_categoria() {
        let tags = parse_fxtags("[developer]\nReaEQ.dll=Cockos\n[category]\nreaeq.dll=EQ\nx.vst3=Distortion|Dynamics\n");
        let mut e = parse_vst("[vstcache]\nreaeq.dll=0,1,ReaEQ\n").entries;
        apply_tags(&mut e, &tags);
        assert_eq!(e[0].vendor.as_deref(), Some("Cockos"));
        assert_eq!(e[0].category.as_deref(), Some("EQ"));
    }

    // File reali dell'utente, copiati in fixtures/ il 2026-11-12.
    const VST: &str = include_str!("../../fixtures/reaper-vstplugins64.ini");
    const JS: &str = include_str!("../../fixtures/reaper-jsfx.ini");
    const TAGS: &str = include_str!("../../fixtures/reaper-fxtags.ini");

    #[test]
    fn file_reali() {
        let vst = parse_vst(VST);
        let js = parse_jsfx(JS);
        let mut all = vst.entries.clone();
        all.extend(js.entries.clone());
        apply_tags(&mut all, &parse_fxtags(TAGS));
        disambiguate(&mut all);
        assert!(all.iter().any(|e| e.key == "soloc.dll"));
        assert!(all.iter().any(|e| e.key == "poulin_soloc_head_v2_11_sse.dll"));

        let count = |f: Format| all.iter().filter(|e| e.format == f).count();
        println!(
            "VST2 {} · VST3 {} · JSFX {} · scartati VST {}",
            count(Format::Vst2),
            count(Format::Vst3),
            count(Format::Js),
            vst.skipped.len()
        );
        assert_eq!(js.entries.len(), 224);
        assert!(all.iter().any(|e| e.key == "VST3: Pro-Q 4 (FabFilter)" && e.vendor.as_deref() == Some("FabFilter")));
        assert!(all.iter().any(|e| e.key == "VST2: ReaEQ (Cockos)" && e.category.as_deref() == Some("EQ")));
        assert!(all.iter().any(|e| e.key == "JS: utility/chanmix2"));
        let mut keys: Vec<_> = all.iter().map(|e| &e.key).collect();
        keys.sort();
        let n = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), n, "le chiavi devono essere univoche");
    }
}
