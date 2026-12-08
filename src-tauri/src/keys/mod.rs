//! Tasti (descrizione §6.3): combinazioni salvate come codice fisico del tasto, conflitti con
//! REAPER e scorciatoie globali attive solo con REAPER in primo piano.
//!
//! Una combinazione si scrive `Ctrl+Alt+Shift+<codice>`, con i modificatori sempre in
//! quest'ordine e il codice fisico W3C (`KeyQ`, `Digit1`, `Semicolon`, `F5`, `Numpad3`…),
//! indipendente dal layout. Il layout (QWERTY italiano) serve solo a disegnare la tastiera e a
//! tradurre i caratteri delle scorciatoie di REAPER nel tasto che li produce.

pub mod hotkeys;
pub mod win;

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize)]
pub struct Combo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub code: String,
}

impl Combo {
    pub fn new(code: &str) -> Self {
        Combo { ctrl: false, alt: false, shift: false, code: code.to_string() }
    }

    pub fn parse(s: &str) -> Option<Combo> {
        let mut c = Combo::new("");
        let mut rest = s.trim();
        loop {
            if let Some(r) = rest.strip_prefix("Ctrl+") {
                c.ctrl = true;
                rest = r;
            } else if let Some(r) = rest.strip_prefix("Alt+") {
                c.alt = true;
                rest = r;
            } else if let Some(r) = rest.strip_prefix("Shift+") {
                c.shift = true;
                rest = r;
            } else {
                break;
            }
        }
        if !is_assignable(rest) {
            return None;
        }
        c.code = rest.to_string();
        Some(c)
    }

    /// Forma canonica salvata nel DB.
    pub fn to_string(&self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push_str("Ctrl+");
        }
        if self.alt {
            s.push_str("Alt+");
        }
        if self.shift {
            s.push_str("Shift+");
        }
        s.push_str(&self.code);
        s
    }

    /// Ctrl o Alt: la combinazione non scrive testo, quindi resta attiva anche mentre in REAPER
    /// il fuoco è in un campo di testo.
    pub fn is_command(&self) -> bool {
        self.ctrl || self.alt
    }
}

/// Codici fisici assegnabili: codice W3C, scancode PS/2 (set 1), esteso (prefisso E0).
/// Esclusi i modificatori, Bloc Maiusc, Win, Menu e Stamp.
pub const CODES: &[(&str, u16, bool)] = &[
    ("Escape", 0x01, false),
    ("Digit1", 0x02, false), ("Digit2", 0x03, false), ("Digit3", 0x04, false), ("Digit4", 0x05, false),
    ("Digit5", 0x06, false), ("Digit6", 0x07, false), ("Digit7", 0x08, false), ("Digit8", 0x09, false),
    ("Digit9", 0x0A, false), ("Digit0", 0x0B, false),
    ("Minus", 0x0C, false), ("Equal", 0x0D, false), ("Backspace", 0x0E, false), ("Tab", 0x0F, false),
    ("KeyQ", 0x10, false), ("KeyW", 0x11, false), ("KeyE", 0x12, false), ("KeyR", 0x13, false),
    ("KeyT", 0x14, false), ("KeyY", 0x15, false), ("KeyU", 0x16, false), ("KeyI", 0x17, false),
    ("KeyO", 0x18, false), ("KeyP", 0x19, false),
    ("BracketLeft", 0x1A, false), ("BracketRight", 0x1B, false), ("Enter", 0x1C, false),
    ("KeyA", 0x1E, false), ("KeyS", 0x1F, false), ("KeyD", 0x20, false), ("KeyF", 0x21, false),
    ("KeyG", 0x22, false), ("KeyH", 0x23, false), ("KeyJ", 0x24, false), ("KeyK", 0x25, false),
    ("KeyL", 0x26, false),
    ("Semicolon", 0x27, false), ("Quote", 0x28, false), ("Backquote", 0x29, false), ("Backslash", 0x2B, false),
    ("KeyZ", 0x2C, false), ("KeyX", 0x2D, false), ("KeyC", 0x2E, false), ("KeyV", 0x2F, false),
    ("KeyB", 0x30, false), ("KeyN", 0x31, false), ("KeyM", 0x32, false),
    ("Comma", 0x33, false), ("Period", 0x34, false), ("Slash", 0x35, false),
    ("NumpadMultiply", 0x37, false), ("Space", 0x39, false),
    ("F1", 0x3B, false), ("F2", 0x3C, false), ("F3", 0x3D, false), ("F4", 0x3E, false), ("F5", 0x3F, false),
    ("F6", 0x40, false), ("F7", 0x41, false), ("F8", 0x42, false), ("F9", 0x43, false), ("F10", 0x44, false),
    ("Numpad7", 0x47, false), ("Numpad8", 0x48, false), ("Numpad9", 0x49, false), ("NumpadSubtract", 0x4A, false),
    ("Numpad4", 0x4B, false), ("Numpad5", 0x4C, false), ("Numpad6", 0x4D, false), ("NumpadAdd", 0x4E, false),
    ("Numpad1", 0x4F, false), ("Numpad2", 0x50, false), ("Numpad3", 0x51, false), ("Numpad0", 0x52, false),
    ("NumpadDecimal", 0x53, false), ("IntlBackslash", 0x56, false), ("F11", 0x57, false), ("F12", 0x58, false),
    // NumpadEnter manca di proposito: ha lo stesso virtual-key di Enter e RegisterHotKey non li distingue
    ("NumpadDivide", 0x35, true),
    ("Home", 0x47, true), ("ArrowUp", 0x48, true), ("PageUp", 0x49, true), ("ArrowLeft", 0x4B, true),
    ("ArrowRight", 0x4D, true), ("End", 0x4F, true), ("ArrowDown", 0x50, true), ("PageDown", 0x51, true),
    ("Insert", 0x52, true), ("Delete", 0x53, true),
];

pub fn is_assignable(code: &str) -> bool {
    CODES.iter().any(|(c, _, _)| *c == code)
}

/// Tasti che non producono testo: il loro virtual-key è fisso, non dipende dal layout.
/// (codice, virtual-key)
pub const FIXED_VK: &[(&str, u32)] = &[
    ("Escape", 0x1B), ("Backspace", 0x08), ("Tab", 0x09), ("Enter", 0x0D), ("Space", 0x20),
    ("PageUp", 0x21), ("PageDown", 0x22), ("End", 0x23), ("Home", 0x24),
    ("ArrowLeft", 0x25), ("ArrowUp", 0x26), ("ArrowRight", 0x27), ("ArrowDown", 0x28),
    ("Insert", 0x2D), ("Delete", 0x2E),
    ("Numpad0", 0x60), ("Numpad1", 0x61), ("Numpad2", 0x62), ("Numpad3", 0x63), ("Numpad4", 0x64),
    ("Numpad5", 0x65), ("Numpad6", 0x66), ("Numpad7", 0x67), ("Numpad8", 0x68), ("Numpad9", 0x69),
    ("NumpadMultiply", 0x6A), ("NumpadAdd", 0x6B), ("NumpadSubtract", 0x6D), ("NumpadDecimal", 0x6E),
    ("NumpadDivide", 0x6F),
    ("F1", 0x70), ("F2", 0x71), ("F3", 0x72), ("F4", 0x73), ("F5", 0x74), ("F6", 0x75),
    ("F7", 0x76), ("F8", 0x77), ("F9", 0x78), ("F10", 0x79), ("F11", 0x7A), ("F12", 0x7B),
];

pub fn fixed_vk(code: &str) -> Option<u32> {
    FIXED_VK.iter().find(|(c, _)| *c == code).map(|(_, vk)| *vk)
}

pub fn code_of_fixed_vk(vk: u32) -> Option<&'static str> {
    // NumpadEnter condivide VK_RETURN con Enter: si sceglie Enter.
    FIXED_VK.iter().find(|(_, v)| *v == vk).map(|(c, _)| *c)
}

pub fn scancode(code: &str) -> Option<(u16, bool)> {
    CODES.iter().find(|(c, _, _)| *c == code).map(|(_, sc, ext)| (*sc, *ext))
}

pub fn code_of_scancode(sc: u16, ext: bool) -> Option<&'static str> {
    CODES.iter().find(|(_, s, e)| *s == sc && *e == ext).map(|(c, _, _)| *c)
}

/// Traduttore dal layout: dato un carattere, il tasto e i modificatori che lo producono
/// (su Windows `VkKeyScanEx`; nei test una tabella).
pub trait Layout {
    fn char_to_combo(&self, ch: char) -> Option<Combo>;
    fn vk_to_code(&self, vk: u32) -> Option<String>;
}

// ---------------------------------------------------------------- scorciatoie di REAPER

/// Riga `KEY <flag> <tasto> <comando> <sezione>` di `reaper-kb.ini`.
/// Flag come gli ACCEL di Windows: 1 = virtual-key (altrimenti `tasto` è un carattere),
/// 4 = Shift, 8 = Ctrl, 16 = Alt; 255 = rotella e gesti (ignorati). Comando 0 = scorciatoia tolta.
#[derive(Debug, PartialEq)]
pub struct KbKey {
    pub flags: u32,
    pub key: u32,
    pub command: String,
    pub section: i64,
}

pub fn parse_kb_ini(text: &str) -> Vec<KbKey> {
    text.lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            if it.next()? != "KEY" {
                return None;
            }
            Some(KbKey {
                flags: it.next()?.parse().ok()?,
                key: it.next()?.parse().ok()?,
                command: it.next()?.to_string(),
                section: it.next()?.parse().ok()?,
            })
        })
        .collect()
}

pub fn kb_combo(k: &KbKey, layout: &dyn Layout) -> Option<Combo> {
    if k.flags == 255 || k.flags & 32 != 0 {
        return None; // rotella, gesti, tasto Win
    }
    let mut c = if k.flags & 1 != 0 {
        Combo::new(&layout.vk_to_code(k.key)?)
    } else {
        layout.char_to_combo(char::from_u32(k.key)?)?
    };
    c.shift |= k.flags & 4 != 0;
    c.ctrl |= k.flags & 8 != 0;
    c.alt |= k.flags & 16 != 0;
    Some(c)
}

/// Nomi dei tasti come li scrive `GetActionShortcutDesc` (in italiano con il language pack,
/// in inglese senza). "(Tn)" = tastierino numerico.
const NAMED: &[(&str, &str)] = &[
    ("Space", "Space"), ("SPAZIO", "Space"), ("Tab", "Tab"), ("TAB", "Tab"),
    ("INVIO", "Enter"), ("Enter", "Enter"), ("ENTER", "Enter"), ("Return", "Enter"),
    ("ESC", "Escape"), ("Esc", "Escape"), ("Escape", "Escape"),
    ("CANCELLA", "Delete"), ("Delete", "Delete"), ("DELETE", "Delete"), ("Del", "Delete"), ("DEL", "Delete"),
    ("INS", "Insert"), ("Insert", "Insert"), ("INSERT", "Insert"),
    ("HOME", "Home"), ("Home", "Home"), ("FINE", "End"), ("End", "End"), ("END", "End"),
    ("PGSU", "PageUp"), ("Page Up", "PageUp"), ("PageUp", "PageUp"), ("PGUP", "PageUp"),
    ("PGGIÙ", "PageDown"), ("Page Down", "PageDown"), ("PageDown", "PageDown"), ("PGDN", "PageDown"),
    ("BACKSPACE", "Backspace"), ("Backspace", "Backspace"), ("BKSP", "Backspace"),
    ("Freccia SU", "ArrowUp"), ("Freccia GIÙ", "ArrowDown"), ("Freccia SINISTRA", "ArrowLeft"),
    ("Freccia DESTRA", "ArrowRight"), ("Up", "ArrowUp"), ("Down", "ArrowDown"), ("Left", "ArrowLeft"),
    ("Right", "ArrowRight"),
    ("PIÙ (Tn)", "NumpadAdd"), ("MENO (Tn)", "NumpadSubtract"), ("- (Tn)", "NumpadSubtract"),
    ("+ (Tn)", "NumpadAdd"), ("* (Tn)", "NumpadMultiply"), ("/ (Tn)", "NumpadDivide"),
    (". (Tn)", "NumpadDecimal"), (", (Tn)", "NumpadDecimal"), ("INVIO (Tn)", "Enter"),
    ("NumPad +", "NumpadAdd"), ("NumPad -", "NumpadSubtract"), ("NumPad *", "NumpadMultiply"),
    ("NumPad /", "NumpadDivide"), ("NumPad .", "NumpadDecimal"), ("NumPad Enter", "Enter"),
];

/// Da `Ctrl+Shift+Freccia SU`, `Alt+5 (Tn)`, `!`… alla combinazione fisica.
/// `None` per rotella, gesti, tasti multimediali e caratteri che il layout non produce.
pub fn parse_desc(desc: &str, layout: &dyn Layout) -> Option<Combo> {
    let mut rest = desc.trim();
    let (mut ctrl, mut alt, mut shift) = (false, false, false);
    // "+" da solo è un tasto: si tolgono i prefissi solo finché resta qualcosa dopo
    loop {
        let r = if let Some(r) = rest.strip_prefix("Ctrl+") {
            ctrl = true;
            r
        } else if let Some(r) = rest.strip_prefix("Alt+") {
            alt = true;
            r
        } else if let Some(r) = rest.strip_prefix("Shift+") {
            shift = true;
            r
        } else if rest.starts_with("Win+") || rest.starts_with("Cmd+") || rest.starts_with("MediaKbd") {
            return None;
        } else {
            break;
        };
        if r.is_empty() {
            break;
        }
        rest = r;
    }
    let mut c = if let Some((_, code)) = NAMED.iter().find(|(n, _)| *n == rest) {
        Combo::new(code)
    } else if let Some(d) = rest.strip_suffix(" (Tn)").filter(|d| d.len() == 1 && d.as_bytes()[0].is_ascii_digit()) {
        Combo::new(&format!("Numpad{d}"))
    } else if let Some(n) = rest.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()).filter(|n| (1..=12).contains(n)) {
        Combo::new(&format!("F{n}"))
    } else {
        let mut chars = rest.chars();
        let ch = chars.next()?;
        if chars.next().is_some() {
            return None; // Mousewheel, MultiZoom, HorizWheel…
        }
        if ch.is_ascii_alphabetic() {
            // una lettera nella descrizione è il tasto (virtual-key), non il carattere maiuscolo
            Combo::new(&format!("Key{}", ch.to_ascii_uppercase()))
        } else if ch.is_ascii_digit() {
            Combo::new(&format!("Digit{ch}"))
        } else {
            layout.char_to_combo(ch)?
        }
    };
    c.ctrl |= ctrl;
    c.alt |= alt;
    c.shift |= shift;
    Some(c)
}

/// Un'azione di REAPER come la elenca il ponte (`list_actions`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Action {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub named: Option<String>,
    #[serde(default)]
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ActionRef {
    /// ID di comando numerico, oppure `_RS…` per script e azioni personalizzate.
    pub command: String,
    pub name: String,
}

/// Scorciatoie della sezione Main di REAPER, per combinazione.
/// Fonti: le scorciatoie attive lette dal ponte (comprese quelle di default, assenti da
/// `reaper-kb.ini`) e le righe `KEY` di `reaper-kb.ini` (leggibili anche con REAPER chiuso).
pub fn reaper_shortcuts(kb_ini: Option<&str>, actions: &[Action], layout: &dyn Layout) -> BTreeMap<String, Vec<ActionRef>> {
    let mut out: BTreeMap<String, Vec<ActionRef>> = BTreeMap::new();
    let add = |combo: Combo, r: ActionRef, out: &mut BTreeMap<String, Vec<ActionRef>>| {
        let v = out.entry(combo.to_string()).or_default();
        if !v.iter().any(|x| x.command == r.command) {
            v.push(r);
        }
    };
    for a in actions {
        for d in &a.keys {
            if let Some(c) = parse_desc(d, layout) {
                let command = a.named.clone().unwrap_or_else(|| a.id.to_string());
                add(c, ActionRef { command, name: a.name.clone() }, &mut out);
            }
        }
    }
    let name_of = |cmd: &str| {
        actions
            .iter()
            .find(|a| a.id.to_string() == cmd || a.named.as_deref() == Some(cmd))
            .map(|a| a.name.clone())
            .unwrap_or_else(|| format!("azione {cmd}"))
    };
    for k in parse_kb_ini(kb_ini.unwrap_or_default()).iter().filter(|k| k.section == 0) {
        let Some(c) = kb_combo(k, layout) else { continue };
        if k.command == "0" {
            out.remove(&c.to_string()); // scorciatoia di default tolta dall'utente
        } else {
            add(c, ActionRef { command: k.command.clone(), name: name_of(&k.command) }, &mut out);
        }
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Layout QWERTY italiano ridotto ai caratteri che compaiono nelle scorciatoie di default.
    pub struct ItLayout;
    impl Layout for ItLayout {
        fn char_to_combo(&self, ch: char) -> Option<Combo> {
            let (code, shift, altgr) = match ch {
                '\'' => ("Minus", false, false),
                '?' => ("Minus", true, false),
                'ì' => ("Equal", false, false),
                '^' => ("Equal", true, false),
                'è' => ("BracketLeft", false, false),
                '[' => ("BracketLeft", false, true),
                '{' => ("BracketLeft", true, true),
                '+' => ("BracketRight", false, false),
                ']' => ("BracketRight", false, true),
                '}' => ("BracketRight", true, true),
                ',' => ("Comma", false, false),
                '.' => ("Period", false, false),
                '-' => ("Slash", false, false),
                '_' => ("Slash", true, false),
                '<' => ("IntlBackslash", false, false),
                '>' => ("IntlBackslash", true, false),
                '!' => ("Digit1", true, false),
                '"' => ("Digit2", true, false),
                '=' => ("Digit0", true, false),
                '@' => ("Semicolon", false, true),
                _ => return None,
            };
            Some(Combo { ctrl: altgr, alt: altgr, shift, code: code.into() })
        }
        fn vk_to_code(&self, vk: u32) -> Option<String> {
            if let Some(c) = code_of_fixed_vk(vk) {
                return Some(c.into());
            }
            match vk {
                0x30..=0x39 => Some(format!("Digit{}", vk - 0x30)),
                0x41..=0x5A => Some(format!("Key{}", char::from_u32(vk).unwrap())),
                0xBB => Some("BracketRight".into()), // VK_OEM_PLUS sull'italiano
                _ => None,
            }
        }
    }

    fn p(d: &str) -> Option<String> {
        parse_desc(d, &ItLayout).map(|c| c.to_string())
    }

    #[test]
    fn combinazione_canonica() {
        let c = Combo::parse("Shift+Ctrl+KeyQ").unwrap();
        assert_eq!(c.to_string(), "Ctrl+Shift+KeyQ");
        assert!(Combo::parse("Ctrl+ShiftLeft").is_none(), "i modificatori da soli non si assegnano");
        assert!(Combo::parse("CapsLock").is_none());
        assert_eq!(Combo::parse("NumpadAdd").unwrap().to_string(), "NumpadAdd");
    }

    #[test]
    fn descrizioni_di_reaper() {
        assert_eq!(p("Ctrl+Shift+T").as_deref(), Some("Ctrl+Shift+KeyT"));
        assert_eq!(p("Space").as_deref(), Some("Space"));
        assert_eq!(p("Alt+Freccia GIÙ").as_deref(), Some("Alt+ArrowDown"));
        assert_eq!(p("Ctrl+Alt+PGGIÙ").as_deref(), Some("Ctrl+Alt+PageDown"));
        assert_eq!(p("CANCELLA").as_deref(), Some("Delete"));
        assert_eq!(p("INVIO").as_deref(), Some("Enter"));
        assert_eq!(p("4 (Tn)").as_deref(), Some("Numpad4"));
        assert_eq!(p("Ctrl+PIÙ (Tn)").as_deref(), Some("Ctrl+NumpadAdd"));
        assert_eq!(p("- (Tn)").as_deref(), Some("NumpadSubtract"));
        assert_eq!(p("Shift+F9").as_deref(), Some("Shift+F9"));
        assert_eq!(p("Ctrl+ì").as_deref(), Some("Ctrl+Equal"));
        assert_eq!(p("+").as_deref(), Some("BracketRight"));
        assert_eq!(p("!").as_deref(), Some("Shift+Digit1"));
        assert_eq!(p("{").as_deref(), Some("Ctrl+Alt+Shift+BracketLeft"));
        assert_eq!(p("Mousewheel"), None);
        assert_eq!(p("Ctrl+MultiZoom"), None);
        assert_eq!(p("MediaKbd+Play"), None);
        assert_eq!(p("~"), None, "carattere che il layout italiano non produce");
    }

    #[test]
    fn righe_di_reaper_kb_ini() {
        let ini = "SCR 4 0 RS1 \"Custom: x.lua\" x.lua\nKEY 5 191 40151 0\nKEY 1 187 40173 0\nKEY 0 34 0 0\nKEY 9 84 _RSabc 0\nKEY 1 84 40001 32060\nKEY 255 120 1 0\n";
        let k = parse_kb_ini(ini);
        assert_eq!(k.len(), 6);
        assert_eq!(k[0], KbKey { flags: 5, key: 191, command: "40151".into(), section: 0 });
        assert_eq!(kb_combo(&k[1], &ItLayout).unwrap().to_string(), "BracketRight");
        assert_eq!(kb_combo(&k[2], &ItLayout).unwrap().to_string(), "Shift+Digit2");
        assert_eq!(kb_combo(&k[3], &ItLayout).unwrap().to_string(), "Ctrl+KeyT");
        assert_eq!(kb_combo(&k[5], &ItLayout), None, "flag 255 = rotella");
    }

    #[test]
    fn unione_delle_fonti() {
        let actions = vec![
            Action { id: 40001, name: "Track: Insert new track".into(), named: None, keys: vec!["Ctrl+T".into()] },
            Action { id: 1013, name: "Transport: Record".into(), named: None, keys: vec!["Ctrl+R".into(), "Mousewheel".into()] },
            Action { id: 55825, name: "Script: bridge.lua".into(), named: Some("_RSabc".into()), keys: vec![] },
        ];
        // l'utente ha tolto Ctrl+R e messo il ponte su Ctrl+Shift+B
        let ini = "KEY 9 82 0 0\nKEY 13 66 _RSabc 0\nKEY 1 66 40001 32060\n";
        let s = reaper_shortcuts(Some(ini), &actions, &ItLayout);
        assert_eq!(s["Ctrl+KeyT"], vec![ActionRef { command: "40001".into(), name: "Track: Insert new track".into() }]);
        assert!(!s.contains_key("Ctrl+KeyR"), "riga KEY con comando 0 = scorciatoia tolta");
        assert_eq!(s["Ctrl+Shift+KeyB"][0].name, "Script: bridge.lua");
        assert_eq!(s.len(), 2, "le sezioni diverse da Main si ignorano");
        // senza REAPER collegato restano le righe di reaper-kb.ini, con l'ID al posto del nome
        let off = reaper_shortcuts(Some(ini), &[], &ItLayout);
        assert_eq!(off["Ctrl+Shift+KeyB"][0].name, "azione _RSabc");
    }
}
