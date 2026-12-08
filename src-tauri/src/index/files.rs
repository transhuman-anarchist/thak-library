//! Risoluzione dei file dei plugin VST su disco. La cache di REAPER contiene anche file
//! disinstallati (REAPER li nasconde dal browser FX): un plugin c'è solo se il file esiste.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Come REAPER scrive i nomi dei file nella cache: i caratteri non alfanumerici diventano `_`
/// (es. `FabFilter Pro-Q 4.vst3` → `FabFilter_Pro_Q_4.vst3`). Si confronta in minuscolo.
pub fn mangle(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '_' })
        .collect()
}

/// Espande `%VAR%` con le variabili d'ambiente (come fa REAPER in `vstpath64`).
pub fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        match after.find('%') {
            Some(b) => {
                let var = &after[..b];
                match std::env::var(var) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => {
                        out.push('%');
                        out.push_str(var);
                        out.push('%');
                    }
                }
                rest = &after[b + 1..];
            }
            None => {
                out.push_str(&rest[a..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Percorsi VST di default di REAPER per Windows a 64 bit, se `vstpath64` manca.
const DEFAULT_VSTPATH: &str =
    r"%PROGRAMFILES(X86)%\Steinberg\VstPlugins;%PROGRAMFILES%\Steinberg\VstPlugins;%COMMONPROGRAMFILES%\VST3";

/// Valore di `vstpath64` nella sezione `[REAPER]` di `reaper.ini` (sola lettura).
pub fn vstpath64(reaper_ini: &str) -> Option<String> {
    let mut in_reaper = false;
    for line in reaper_ini.lines() {
        let line = line.trim_end_matches('\r');
        if line.starts_with('[') {
            in_reaper = line.eq_ignore_ascii_case("[reaper]");
        } else if in_reaper {
            if let Some(v) = line.strip_prefix("vstpath64=") {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// Cartella d'installazione di REAPER dal registro (`HKLM\SOFTWARE\REAPER`, valore predefinito).
#[cfg(windows)]
pub fn reaper_install_dir() -> Option<PathBuf> {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\REAPER").ok()?;
    let v: String = key.get_value("").ok()?;
    Some(PathBuf::from(v))
}
#[cfg(not(windows))]
pub fn reaper_install_dir() -> Option<PathBuf> {
    None
}

/// Cartelle in cui cercare i VST: `vstpath64`, i plugin di serie di REAPER e quelli delle
/// installazioni portable (`<risorse>\Plugins\FX`).
pub fn search_dirs(resource_dir: &Path) -> Vec<PathBuf> {
    let ini = std::fs::read(resource_dir.join("reaper.ini"))
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let raw = vstpath64(&ini).unwrap_or_else(|| DEFAULT_VSTPATH.to_string());
    let mut dirs: Vec<PathBuf> = raw
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| PathBuf::from(expand_env(s)))
        .collect();
    if let Some(d) = reaper_install_dir() {
        dirs.push(d.join("Plugins").join("FX"));
    }
    dirs.push(resource_dir.join("Plugins").join("FX"));
    dirs.retain(|d| d.is_dir());
    dirs.dedup();
    dirs
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct FileInfo {
    pub path: PathBuf,
    pub size: u64,
}

fn dir_size(d: &Path) -> u64 {
    std::fs::read_dir(d)
        .map(|it| {
            it.flatten()
                .map(|e| match e.file_type() {
                    Ok(t) if t.is_dir() => dir_size(&e.path()),
                    _ => e.metadata().map(|m| m.len()).unwrap_or(0),
                })
                .sum()
        })
        .unwrap_or(0)
}

/// Mappa nome-di-cache → file, per tutti i `.dll` e `.vst3` sotto le cartelle date.
/// I bundle `.vst3` (cartelle) contano come un file solo, con la dimensione totale.
/// Se lo stesso nome compare in più cartelle vale la prima copia trovata (vedi `index_files_all`).
pub fn index_files(dirs: &[PathBuf]) -> HashMap<String, FileInfo> {
    index_files_all(dirs).into_iter().map(|(k, mut v)| (k, v.swap_remove(0))).collect()
}

/// Come `index_files`, ma con tutte le copie di ogni nome, nell'ordine delle cartelle
/// (salute della libreria: lo stesso plugin in più cartelle). Un percorso conta una volta sola,
/// anche se due cartelle di ricerca sono annidate.
pub fn index_files_all(dirs: &[PathBuf]) -> HashMap<String, Vec<FileInfo>> {
    fn walk(d: &Path, depth: u32, out: &mut HashMap<String, Vec<FileInfo>>) {
        if depth > 12 {
            return;
        }
        let Ok(it) = std::fs::read_dir(d) else { return };
        for e in it.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let lower = name.to_lowercase();
            let is_plugin = lower.ends_with(".dll") || lower.ends_with(".vst3");
            let Ok(t) = e.file_type() else { continue };
            if is_plugin {
                let path = e.path();
                let copies = out.entry(mangle(&name)).or_default();
                if copies.iter().any(|c| c.path == path) {
                    continue;
                }
                let size = if t.is_dir() { dir_size(&path) } else { e.metadata().map(|m| m.len()).unwrap_or(0) };
                copies.push(FileInfo { path, size });
            } else if t.is_dir() {
                walk(&e.path(), depth + 1, out);
            }
        }
    }
    let mut out = HashMap::new();
    for d in dirs {
        walk(d, 0, &mut out);
    }
    out
}

/// Il file sta dentro un bundle LV2 (`*.lv2`): le DLL `_dsp`/`_ui` di Dragonfly e simili.
/// REAPER le esamina come VST e non ci trova un plugin, ma non sono plugin rotti.
pub fn inside_lv2(path: &Path) -> bool {
    path.ancestors().skip(1).any(|a| a.extension().is_some_and(|e| e.eq_ignore_ascii_case("lv2")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nomi_come_nella_cache() {
        assert_eq!(mangle("FabFilter Pro-Q 4.vst3"), mangle("FabFilter_Pro_Q_4.vst3"));
        assert_eq!(mangle("Fuzz-Stone(Ge) (x64).dll"), "fuzz_stone_ge___x64_.dll");
        assert_eq!(mangle("reaeq.dll"), "reaeq.dll");
    }

    #[test]
    fn espansione_variabili() {
        unsafe { std::env::set_var("THAK_TEST_VAR", r"C:\X") };
        assert_eq!(expand_env(r"%THAK_TEST_VAR%\VST3;%NON_ESISTE_XYZ%\a"), r"C:\X\VST3;%NON_ESISTE_XYZ%\a");
    }

    #[test]
    fn vstpath_da_reaper_ini() {
        let ini = "[audioconfig]\nvstpath64=NO\n[REAPER]\nfoo=1\nvstpath64=%PROGRAMFILES%\\VST;D:\\x\n";
        assert_eq!(vstpath64(ini).as_deref(), Some("%PROGRAMFILES%\\VST;D:\\x"));
        assert_eq!(vstpath64("[REAPER]\n"), None);
    }

    #[test]
    fn bundle_vst3_e_dll() {
        let d = std::env::temp_dir().join(format!("thak-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let bundle = d.join("Vendor").join("My Synth.vst3").join("Contents").join("x86_64-win");
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::write(bundle.join("My Synth.vst3"), [0u8; 10]).unwrap();
        std::fs::write(d.join("Le-Amp (x64).dll"), [0u8; 5]).unwrap();
        let m = index_files(&[d.clone()]);
        assert_eq!(m.len(), 2, "il bundle conta una volta: {:?}", m.keys());
        assert_eq!(m["my_synth.vst3"].size, 10);
        assert!(m["my_synth.vst3"].path.ends_with("My Synth.vst3"));
        assert_eq!(m["le_amp__x64_.dll"].size, 5);

        // stessa DLL in una seconda cartella (anche annidata nella prima): due copie, non tre
        let other = d.join("Altro");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("Le Amp (x64).dll"), [0u8; 7]).unwrap();
        let all = index_files_all(&[d.clone(), other.clone()]);
        let copies = &all["le_amp__x64_.dll"];
        assert_eq!(copies.len(), 2, "{copies:?}");
        assert_eq!(copies.iter().map(|c| c.size).sum::<u64>(), 12);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn dll_dei_bundle_lv2() {
        assert!(inside_lv2(Path::new(r"C:\VST3\DragonflyHallReverb.lv2\DragonflyHallReverb_dsp.dll")));
        assert!(!inside_lv2(Path::new(r"C:\VST3\iZotope\iZInsightPro.dll")));
    }
}
