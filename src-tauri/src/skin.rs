//! Skin Thak installata dall'app (03/12/2026: "chi lo installa vede esattamente le stesse cose che
//! vedo io"). Fa quello che in sviluppo fanno `skin/tools/install.py` e `skin/tools/accesso.py`:
//! - `install`: temi in `ColorThemes`, script in `Scripts\thak-skin`, icona della barra in
//!   `Data\toolbar_icons`, font per l'utente di Windows, blocco THAK-SKIN in `__startup.lua`
//!   (registra le azioni, accende il motore, sceglie il tema la prima volta). REAPER può essere aperto.
//! - `access`: tasti (Alt+Maiusc+…), voce "Thak Skin…" nel menu Extensions e pulsante in fondo alla
//!   barra principale. Solo a REAPER chiuso (riscrive reaper-kb.ini e reaper-menu.ini quando esce) e
//!   solo dopo che REAPER ha registrato gli script (righe SCR, scritte al primo avvio con la skin).
//!
//! I file arrivano dalle risorse dell'app (`skin/`, vedi tauri.conf.json): `dist/` generata da
//! `skin/tools/build_theme.py` e `fonts.py`, `scripts/` dal repository.

use std::path::{Path, PathBuf};

const BEGIN: &str = "-- THAK-SKIN BEGIN";
const END: &str = "-- THAK-SKIN END";
/// Impostazione nel DB: "1" = tasti, menu e pulsante già aggiunti.
pub const KEY_ACCESS_DONE: &str = "skin_accesso_v1";

/// Tasti: script, etichetta, flag e tasto virtuale come nelle righe KEY di reaper-kb.ini (21 = Alt+Maiusc).
const KEYS: [(&str, &str, u32, u32); 6] = [
    ("Thak Skin - menu.lua", "Alt+Shift+T", 21, 84),
    ("Thak Skin - colore dal nome.lua", "Alt+Shift+C", 21, 67),
    ("Thak Skin - rinomina.lua", "Alt+Shift+R", 21, 82),
    ("Thak Skin - nuova traccia isolata.lua", "Alt+Shift+N", 21, 78),
    ("Thak Skin - nuova traccia nella cartella.lua", "Alt+Shift+D", 21, 68),
    ("Thak Skin - nuova cartella.lua", "Alt+Shift+F", 21, 70),
];

/// Barra principale di REAPER 7.82 com'è di fabbrica. Finché l'utente non la personalizza REAPER non
/// la scrive in reaper-menu.ini (sta dentro reaper.exe): per aggiungere il pulsante Thak senza perdere
/// gli altri si scrive questa, più il pulsante.
const DEFAULT_TOOLBAR: &str = "item_0=40023 New project...
item_1=40025 Open project...
item_2=40026 Save project
item_3=40021 Project settings...
item_4=40029 Undo
item_5=40030 Redo
item_6=40364 Enable metronome
item_7=42616 Marquee selection
item_8=-1
item_9=40041 Enable auto-crossfade
item_10=1156 Enable item and track media/razor edit grouping
item_11=1162 Toggle ripple editing
item_12=40070 Move envelope points with media items
item_13=40145 Show arrange view grid
item_14=1157 Enable snapping
item_15=1135 Enable locking
item_16=42618 Razor editing
tbf_7=1
tbf_11=1
tbf_16=1
";

pub fn scripts_dir(res: &Path) -> PathBuf {
    res.join("Scripts").join("thak-skin")
}

fn io(p: &Path, e: impl std::fmt::Display) -> String {
    format!("{}: {e}", p.display())
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d).map_err(|e| io(d, e))?;
    }
    std::fs::copy(from, to).map(|_| ()).map_err(|e| io(to, e))
}

/// File (non cartelle) di `dir` con l'estensione data.
fn files(dir: &Path, ext: &str) -> Result<Vec<PathBuf>, String> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| io(dir, e))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case(ext)))
        .collect();
    v.sort();
    Ok(v)
}

/// Il blocco THAK-SKIN di `__startup.lua` per la cartella degli script (stesso testo di install.py).
fn block(dir: &Path) -> String {
    format!(
        "{BEGIN}\n\
-- Avvia la skin Thak (azioni e colori automatici). Per disattivarla, cancella questo\n\
-- blocco (dalla riga BEGIN alla riga END); il resto del file non va toccato.\n\
THAK_SKIN_DIR = [[{}\\]]\n\
do\n\
local ok, err = pcall(dofile, THAK_SKIN_DIR .. \"thak_skin_startup.lua\")\n\
if not ok then reaper.ShowConsoleMsg(\"Thak Skin: avvio non riuscito: \" .. tostring(err) .. \"\\n\") end\n\
end\n\
{END}\n",
        dir.display()
    )
}

/// Il testo con il blocco THAK-SKIN al posto di quello vecchio (o in fondo); `None` lo toglie.
fn with_block(text: &str, block: Option<&str>) -> String {
    let span = text.find(BEGIN).and_then(|s| {
        let e = s + text[s..].find(END)? + END.len();
        Some((s, e + text[e..].len() - text[e..].trim_start_matches(['\r', '\n']).len()))
    });
    match (span, block) {
        (Some((s, e)), b) => format!("{}{}{}", &text[..s], b.unwrap_or(""), &text[e..]),
        (None, None) => text.to_string(),
        (None, Some(b)) if text.is_empty() => b.to_string(),
        (None, Some(b)) => format!("{text}{}{b}", if text.ends_with('\n') { "" } else { "\n" }),
    }
}

fn write_startup(res: &Path, block: Option<&str>) -> Result<bool, String> {
    let sp = res.join("Scripts").join("__startup.lua");
    let old = match std::fs::read_to_string(&sp) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(io(&sp, e)),
    };
    let new = with_block(&old, block);
    if new == old {
        return Ok(false);
    }
    let tmp = sp.with_extension("thak-tmp");
    std::fs::write(&tmp, &new).map_err(|e| io(&tmp, e))?;
    std::fs::rename(&tmp, &sp).map_err(|e| io(&sp, e))?;
    Ok(true)
}

/// Font per l'utente corrente (nessun permesso di amministratore): file in
/// `%LOCALAPPDATA%\Microsoft\Windows\Fonts` e voce nel registro. `nomi.txt` (da fonts.py): file\tnome.
#[cfg(windows)]
fn install_fonts(src: &Path) -> Result<usize, String> {
    let dst = PathBuf::from(std::env::var("LOCALAPPDATA").map_err(|e| e.to_string())?).join(r"Microsoft\Windows\Fonts");
    let names = std::fs::read_to_string(src.join("nomi.txt")).map_err(|e| io(&src.join("nomi.txt"), e))?;
    let hk = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let (key, _) = hk.create_subkey(r"Software\Microsoft\Windows NT\CurrentVersion\Fonts").map_err(|e| e.to_string())?;
    let mut n = 0;
    for (file, name) in names.lines().filter_map(|l| l.split_once('\t')) {
        let to = dst.join(file);
        // un font già installato e in uso non si sovrascrive: resta quello
        if !to.exists() {
            copy(&src.join(file), &to)?;
        }
        key.set_value(format!("{name} (TrueType)"), &to.display().to_string()).map_err(|e| e.to_string())?;
        n += 1;
    }
    Ok(n)
}

#[cfg(not(windows))]
fn install_fonts(_: &Path) -> Result<usize, String> {
    Ok(0)
}

/// Installa la skin dalla cartella `src` (le risorse `skin/` dell'app) nella cartella risorse `res`.
pub fn install(res: &Path, src: &Path) -> Result<Vec<String>, String> {
    let dist = src.join("dist");
    let mut done = vec![];
    let themes = files(&dist, "ReaperThemeZip")?;
    if themes.is_empty() {
        return Err(format!("nessun tema in {}", dist.display()));
    }
    for t in &themes {
        copy(t, &res.join("ColorThemes").join(t.file_name().unwrap()))?;
    }
    done.push(format!("{} temi", themes.len()));
    for sub in ["", "150", "200"] {
        let f = dist.join("toolbar_icons").join(sub).join("thak_skin.png");
        if f.exists() {
            copy(&f, &res.join("Data").join("toolbar_icons").join(sub).join("thak_skin.png"))?;
        }
    }
    let dir = scripts_dir(res);
    let scripts = files(&src.join("scripts"), "lua")?;
    for s in &scripts {
        copy(s, &dir.join(s.file_name().unwrap()))?;
    }
    done.push(format!("{} script", scripts.len()));
    done.push(format!("{} font", install_fonts(&dist.join("fonts"))?));
    if write_startup(res, Some(&block(&dir)))? {
        done.push("avvio in __startup.lua".into());
    }
    Ok(done)
}

/// Toglie l'avvio della skin e i suoi script (disinstallazione). Temi, font e tasti restano.
pub fn cleanup(res: &Path) -> Vec<String> {
    let mut done = vec![];
    match write_startup(res, None) {
        Ok(true) => done.push("blocco THAK-SKIN tolto da __startup.lua".into()),
        Ok(false) => {}
        Err(e) => done.push(format!("ERRORE {e}")),
    }
    let d = scripts_dir(res);
    if d.exists() {
        done.push(match std::fs::remove_dir_all(&d) {
            Ok(()) => format!("cancellata {}", d.display()),
            Err(e) => format!("ERRORE {}", io(&d, e)),
        });
    }
    done
}

// ------------------------------------------------------------------ tasti, menu, barra

/// ID delle azioni registrate da REAPER (`SCR … RS<id> "…" "…/<file>"`), per nome del file.
fn script_ids(kb: &str) -> std::collections::HashMap<String, String> {
    kb.lines()
        .filter(|l| l.starts_with("SCR "))
        .filter_map(|l| {
            let id = l.split_whitespace().nth(3).filter(|w| w.starts_with("RS"))?;
            let path = l.trim_end().strip_suffix('"')?;
            let file = path.rsplit(['/', '\\', '"']).next()?;
            Some((file.to_string(), id.to_string()))
        })
        .collect()
}

/// Le righe KEY mancanti in reaper-kb.ini (un tasto già usato da altro non si tocca).
fn add_keys(kb: &str, ids: &std::collections::HashMap<String, String>) -> String {
    let mut out = kb.trim_end_matches(['\r', '\n']).to_string();
    let nl = if kb.contains("\r\n") { "\r\n" } else { "\n" };
    for (file, label, flag, vk) in KEYS {
        let Some(id) = ids.get(file) else { continue };
        let busy = kb.lines().any(|l| l.starts_with(&format!("KEY {flag} {vk} ")));
        if !busy {
            out.push_str(&format!("{nl}KEY {flag} {vk} _{id} 0\t\t # Main : {label} : Script: {file}"));
        }
    }
    out.push_str(nl);
    out
}

/// Righe di una sezione `[nome]` di un ini: (inizio delle righe, fine), o `None`.
fn section(text: &str, name: &str) -> Option<(usize, usize)> {
    let head = format!("[{name}]");
    let mut pos = 0;
    for l in text.split_inclusive('\n') {
        pos += l.len();
        if l.trim_end() == head {
            let rest = &text[pos..];
            let end = rest.split_inclusive('\n').take_while(|l| !l.starts_with('[')).map(str::len).sum::<usize>();
            return Some((pos, pos + end));
        }
    }
    None
}

/// Aggiunge `item_<n>=<riga>` in fondo alla sezione (creandola, con `base` dentro, se manca).
fn add_item(menu: &str, name: &str, base: &str, item: &str, icon: Option<&str>) -> String {
    let nl = if menu.contains("\r\n") { "\r\n" } else { "\n" };
    let (menu, (s, e)) = match section(menu, name) {
        Some(r) => (menu.to_string(), r),
        None => {
            let mut m = menu.trim_end_matches(['\r', '\n']).to_string();
            if !m.is_empty() {
                m.push_str(nl);
                m.push_str(nl);
            }
            m.push_str(&format!("[{name}]{nl}{}", base.replace('\n', nl)));
            let r = section(&m, name).unwrap();
            (m, r)
        }
    };
    let body = &menu[s..e];
    if body.lines().any(|l| l.split_once('=').is_some_and(|(k, v)| k.starts_with("item_") && v.starts_with(item.split(' ').next().unwrap()))) {
        return menu;
    }
    let n = body.lines().filter(|l| l.starts_with("item_")).count();
    let mut add = format!("item_{n}={item}{nl}");
    if let Some(i) = icon {
        add.push_str(&format!("icon_{n}={i}{nl}"));
    }
    let body = body.trim_end_matches(['\r', '\n']);
    let sep = if body.is_empty() { "" } else { nl };
    let tail = &menu[e..];
    let gap = if tail.is_empty() { "" } else { nl };
    format!("{}{body}{sep}{add}{gap}{tail}", &menu[..s])
}

fn read_ini(p: &Path) -> Result<String, String> {
    match std::fs::read_to_string(p) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(io(p, e)),
    }
}

/// Scrive con una copia di sicurezza accanto (`.thak-skin.backup`, solo la prima volta).
fn write_ini(p: &Path, old: &str, new: &str) -> Result<(), String> {
    if new == old {
        return Ok(());
    }
    let backup = p.with_file_name(format!("{}.thak-skin.backup", p.file_name().unwrap().to_string_lossy()));
    if p.exists() && !backup.exists() {
        std::fs::copy(p, &backup).map_err(|e| io(&backup, e))?;
    }
    std::fs::write(p, new).map_err(|e| io(p, e))
}

/// Tasti, voce di menu e pulsante. `Ok(false)`: gli script non sono ancora registrati (aprire REAPER
/// una volta). Va chiamata solo a REAPER chiuso.
pub fn access(res: &Path) -> Result<bool, String> {
    let kb_path = res.join("reaper-kb.ini");
    let kb = read_ini(&kb_path)?;
    let ids = script_ids(&kb);
    let Some(menu_id) = ids.get("Thak Skin - menu.lua") else { return Ok(false) };
    write_ini(&kb_path, &kb, &add_keys(&kb, &ids))?;
    let menu_path = res.join("reaper-menu.ini");
    let menu = read_ini(&menu_path)?;
    let new = add_item(&menu, "Main extensions", "", &format!("_{menu_id} Thak Skin…"), None);
    let new = add_item(&new, "Main toolbar", DEFAULT_TOOLBAR, &format!("_{menu_id} Thak Skin"), Some("thak_skin.png"));
    write_ini(&menu_path, &menu, &new)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KB: &str = "SCR 4 0 RSabc \"Custom: Thak Skin - menu.lua\" \"thak-skin/Thak Skin - menu.lua\"\n\
SCR 4 0 RSdef \"Custom: Thak Skin - rinomina.lua\" \"thak-skin/Thak Skin - rinomina.lua\"\n\
KEY 21 82 40001 0\t\t # Main : Alt+Shift+R : altro\n";

    #[test]
    fn tasti_solo_se_liberi() {
        let ids = script_ids(KB);
        assert_eq!(ids["Thak Skin - menu.lua"], "RSabc");
        let out = add_keys(KB, &ids);
        assert!(out.contains("KEY 21 84 _RSabc 0"), "Alt+Maiusc+T aggiunto");
        assert!(!out.contains("_RSdef"), "Alt+Maiusc+R occupato da altro: non si tocca");
        assert_eq!(add_keys(&out, &ids), out, "la seconda volta non cambia nulla");
    }

    #[test]
    fn pulsante_in_fondo_alla_barra() {
        // barra mai personalizzata: si scrive quella di fabbrica più il pulsante
        let menu = "[Main extensions]\nitem_0=_RSx Altro\n";
        let out = add_item(menu, "Main toolbar", DEFAULT_TOOLBAR, "_RSabc Thak Skin", Some("thak_skin.png"));
        assert!(out.contains("item_16=42618 Razor editing\n"));
        assert!(out.contains("item_17=_RSabc Thak Skin\nicon_17=thak_skin.png\n"));
        assert!(out.starts_with(menu), "le altre sezioni restano");
        assert_eq!(add_item(&out, "Main toolbar", DEFAULT_TOOLBAR, "_RSabc Thak Skin", None), out);
        // barra già personalizzata, con una sezione dopo e CRLF
        let menu = "[Main toolbar]\r\nitem_0=40023 New\r\n\r\n[Altro]\r\nx=1\r\n";
        let out = add_item(menu, "Main toolbar", DEFAULT_TOOLBAR, "_RSabc Thak Skin", Some("thak_skin.png"));
        assert_eq!(out, "[Main toolbar]\r\nitem_0=40023 New\r\nitem_1=_RSabc Thak Skin\r\nicon_1=thak_skin.png\r\n\r\n[Altro]\r\nx=1\r\n");
    }

    #[test]
    fn blocco_di_avvio() {
        let b = block(Path::new(r"C:\R\Scripts\thak-skin"));
        assert!(b.contains(r"THAK_SKIN_DIR = [[C:\R\Scripts\thak-skin\]]"));
        let t = with_block("-- mio\n", Some(&b));
        assert!(t.starts_with("-- mio\n-- THAK-SKIN BEGIN"));
        assert_eq!(with_block(&t, Some(&b)), t);
        assert_eq!(with_block(&t, None), "-- mio\n");
    }
}
