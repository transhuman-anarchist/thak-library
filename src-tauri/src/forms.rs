//! Le forme rapide (design §6, iterazione 7): Sidecar, Mini e Anello. Sono finestre dell'app
//! create nascoste all'avvio (`tauri.conf.json`), con lo stesso frontend e `?form=<nome>`.
//!
//! - **Sidecar**: sempre in primo piano, agganciata al bordo destro dello schermo sotto il
//!   cursore, alta quanto l'area di lavoro. Si apre senza togliere il fuoco a REAPER e resta
//!   aperta. Il suo tasto la apre e la chiude.
//! - **Mini**: sotto il cursore, prende il fuoco per la ricerca; caricare o Esc la chiudono e il
//!   fuoco torna alla finestra di prima (REAPER).
//! - **Anello**: si apre centrato sul cursore (dall'iterazione 12 senza tenere premuto il tasto):
//!   clic, Invio o 1–8 caricano, Esc chiude. Prende il fuoco, così frecce ed Esc arrivano all'Anello e non a REAPER
//!   (dove la freccia giù cambierebbe la traccia selezionata).

use rusqlite::{Connection, params};

pub const SLOTS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Form {
    Sidecar,
    Mini,
    Anello,
    /// La finestra piena (iterazione 12): il tasto la porta in primo piano, o torna a REAPER.
    Finestra,
}

impl Form {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "sidecar" => Some(Form::Sidecar),
            "mini" => Some(Form::Mini),
            "anello" => Some(Form::Anello),
            "finestra" => Some(Form::Finestra),
            _ => None,
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            Form::Sidecar => "sidecar",
            Form::Mini => "mini",
            Form::Anello => "anello",
            Form::Finestra => "main",
        }
    }
}

/// Una voce dell'Anello (o della Mini): plugin o preset di tono.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Voce {
    pub tipo: String,
    pub id: i64,
    pub nome: String,
    pub immagine: Option<String>,
    pub generica: bool,
}

fn voce(c: &Connection, tipo: &str, id: i64) -> Option<Voce> {
    let sql = if tipo == "plugin" {
        "SELECT nome, immagine_path, immagine_generica FROM plugin WHERE id = ?1 AND stato != 'mancante'"
    } else {
        // copertina del preset: quella scelta, altrimenti nessuna (il frontend mostra il nome)
        "SELECT t.nome, p.immagine_path, COALESCE(p.immagine_generica, 0)
         FROM preset_tono t LEFT JOIN plugin p ON p.id = t.copertina_plugin_id WHERE t.id = ?1"
    };
    c.query_row(sql, [id], |r| {
        Ok(Voce { tipo: tipo.into(), id, nome: r.get(0)?, immagine: r.get(1)?, generica: r.get(2)? })
    })
    .ok()
}

/// Le 8 posizioni dell'Anello (0 = in alto, poi in senso orario). Finché l'utente non ne
/// configura nessuna, si riempie con i primi 8 preferiti (descrizione §6.8): plugin, poi preset.
pub fn ring(c: &Connection) -> rusqlite::Result<Vec<Option<Voce>>> {
    let mut out: Vec<Option<Voce>> = vec![None; SLOTS];
    let mut set: Vec<(usize, String, i64)> = vec![];
    {
        let mut st = c.prepare("SELECT posizione, tipo, ref_id FROM anello ORDER BY posizione")?;
        for r in st.query_map([], |r| Ok((r.get::<_, i64>(0)? as usize, r.get(1)?, r.get(2)?)))? {
            set.push(r?);
        }
    }
    if set.is_empty() {
        let mut fav: Vec<(String, i64)> = vec![];
        let mut st = c.prepare(
            "SELECT 'plugin', id FROM plugin WHERE preferito = 1 AND stato != 'mancante'
             UNION ALL SELECT 'preset', id FROM preset_tono WHERE preferito = 1",
        )?;
        for r in st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))? {
            fav.push(r?);
        }
        set = fav.into_iter().take(SLOTS).enumerate().map(|(i, (t, id))| (i, t, id)).collect();
    }
    for (pos, tipo, id) in set {
        if pos < SLOTS {
            out[pos] = voce(c, &tipo, id);
        }
    }
    Ok(out)
}

/// Mette una voce in una posizione. La prima configurazione copia i preferiti mostrati finora,
/// così le altre posizioni non si svuotano all'improvviso.
pub fn ring_set(c: &Connection, pos: usize, tipo: &str, id: i64) -> rusqlite::Result<()> {
    if pos >= SLOTS || !matches!(tipo, "plugin" | "preset") {
        return Err(rusqlite::Error::InvalidParameterName(format!("posizione {pos} o tipo {tipo} non validi")));
    }
    materialize(c)?;
    c.execute("DELETE FROM anello WHERE tipo = ?1 AND ref_id = ?2", params![tipo, id])?; // una voce, un posto
    c.execute(
        "INSERT INTO anello (posizione, tipo, ref_id) VALUES (?1, ?2, ?3)
         ON CONFLICT(posizione) DO UPDATE SET tipo = excluded.tipo, ref_id = excluded.ref_id",
        params![pos as i64, tipo, id],
    )?;
    Ok(())
}

pub fn ring_clear(c: &Connection, pos: usize) -> rusqlite::Result<()> {
    materialize(c)?;
    c.execute("DELETE FROM anello WHERE posizione = ?1", [pos as i64])?;
    Ok(())
}

/// Torna ai preferiti: nessuna posizione fissata, l'Anello mostra i primi 8 preferiti.
pub fn ring_reset(c: &Connection) -> rusqlite::Result<()> {
    c.execute("DELETE FROM anello", [])?;
    Ok(())
}

fn materialize(c: &Connection) -> rusqlite::Result<()> {
    let n: i64 = c.query_row("SELECT COUNT(*) FROM anello", [], |r| r.get(0))?;
    if n == 0 {
        for (i, v) in ring(c)?.into_iter().enumerate() {
            if let Some(v) = v {
                c.execute("INSERT INTO anello (posizione, tipo, ref_id) VALUES (?1, ?2, ?3)", params![i as i64, v.tipo, v.id])?;
            }
        }
    }
    Ok(())
}

/// Ultimi `n` caricamenti distinti (plugin e preset; una variante conta come il suo preset),
/// dal più recente: le voci numerate della Mini.
pub fn recent(c: &Connection, n: i64) -> rusqlite::Result<Vec<Voce>> {
    let mut st = c.prepare(
        "SELECT tipo, rid, MAX(quando) AS q FROM (
            SELECT CASE WHEN tipo = 'plugin' THEN 'plugin' ELSE 'preset' END AS tipo,
                   CASE WHEN tipo = 'variante' THEN (SELECT preset_id FROM variante WHERE id = ref_id) ELSE ref_id END AS rid,
                   quando FROM caricamento)
         WHERE rid IS NOT NULL GROUP BY tipo, rid ORDER BY q DESC",
    )?;
    let rows: Vec<(String, i64)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    Ok(rows.into_iter().filter_map(|(t, id)| voce(c, &t, id)).take(n as usize).collect())
}

/// Settore puntato dal cursore: 0 in alto, in senso orario; `None` vicino al centro.
pub fn sector(dx: f64, dy: f64, dead: f64) -> Option<usize> {
    if (dx * dx + dy * dy).sqrt() < dead {
        return None;
    }
    // angolo da nord in senso orario (y dello schermo cresce verso il basso)
    let a = dx.atan2(-dy).to_degrees().rem_euclid(360.0);
    Some(((a + 22.5) / 45.0) as usize % SLOTS)
}

// ---------------------------------------------------------------- Win32

#[cfg(windows)]
pub mod win {
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetForegroundWindow, HWND_BOTTOM, HWND_TOPMOST, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SetForegroundWindow, SetWindowPos, ShowWindow,
    };

    pub fn cursor() -> (i32, i32) {
        let mut p = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut p) };
        (p.x, p.y)
    }

    pub fn foreground() -> isize {
        unsafe { GetForegroundWindow() as isize }
    }

    /// Rimette in primo piano la finestra di prima (lecito: la finestra in primo piano è nostra).
    pub fn restore(h: isize) {
        if h != 0 {
            unsafe { SetForegroundWindow(h as HWND) };
        }
    }

    /// Mostra una nostra finestra senza attivarla, sempre in cima (Sidecar).
    pub fn show_no_activate(h: isize) {
        unsafe {
            ShowWindow(h as HWND, SW_SHOWNOACTIVATE);
            SetWindowPos(h as HWND, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    /// Mostra una nostra finestra dietro alle altre, senza attivarla (avvio da REAPER).
    pub fn show_behind(h: isize) {
        unsafe {
            ShowWindow(h as HWND, SW_SHOWNOACTIVATE);
            SetWindowPos(h as HWND, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    pub fn hide(h: isize) {
        unsafe { ShowWindow(h as HWND, SW_HIDE) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settori_in_senso_orario_da_nord() {
        assert_eq!(sector(0.0, -100.0, 20.0), Some(0)); // su
        assert_eq!(sector(70.0, -70.0, 20.0), Some(1)); // su a destra
        assert_eq!(sector(100.0, 0.0, 20.0), Some(2)); // destra
        assert_eq!(sector(0.0, 100.0, 20.0), Some(4)); // giù
        assert_eq!(sector(-100.0, 0.0, 20.0), Some(6)); // sinistra
        assert_eq!(sector(-70.0, -70.0, 20.0), Some(7));
        assert_eq!(sector(-10.0, -95.0, 20.0), Some(0), "vicino al nord da sinistra");
        assert_eq!(sector(5.0, 5.0, 20.0), None, "zona morta al centro");
    }

    fn db() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        crate::index::db::migrate(&mut c).unwrap();
        for i in 0..10 {
            c.execute(
                "INSERT INTO plugin (chiave_reaper, nome, formato, preferito, aggiunto_il, visto_il) VALUES (?1, ?1, 'VST3', ?2, 0, 0)",
                params![format!("P{i}"), (i % 2 == 0) as i64],
            )
            .unwrap();
        }
        c.execute("INSERT INTO preset_tono (nome, preferito, creato_il) VALUES ('Crunch', 1, 0)", []).unwrap();
        c
    }

    #[test]
    fn anello_dai_preferiti_poi_configurato() {
        let c = db();
        let names = |c: &Connection| ring(c).unwrap().into_iter().map(|v| v.map(|v| v.nome)).collect::<Vec<_>>();
        // 5 plugin preferiti (P0, P2, …, P8) e un preset
        assert_eq!(
            names(&c),
            [Some("P0"), Some("P2"), Some("P4"), Some("P6"), Some("P8"), Some("Crunch"), None, None].map(|o| o.map(String::from))
        );
        ring_set(&c, 6, "plugin", 2).unwrap(); // P1 in posizione 6
        let n = names(&c);
        assert_eq!(n[0].as_deref(), Some("P0"), "la prima configurazione conserva i preferiti mostrati");
        assert_eq!(n[6].as_deref(), Some("P1"));
        ring_set(&c, 0, "plugin", 2).unwrap(); // stessa voce spostata: lascia il posto 6
        let n = names(&c);
        assert_eq!((n[0].as_deref(), n[6].as_deref()), (Some("P1"), None));
        ring_clear(&c, 0).unwrap();
        assert_eq!(names(&c)[0], None);
        ring_reset(&c).unwrap();
        assert_eq!(names(&c)[5].as_deref(), Some("Crunch"), "di nuovo dai preferiti");
        assert!(ring_set(&c, 8, "plugin", 1).is_err());
    }
}
