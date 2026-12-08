//! Mappature dei tasti (tabella `mappatura`, sorgente `tasto`): una combinazione punta a un
//! plugin (`ref` = id) o a un'azione di REAPER (`ref` = ID di comando o `_RS…`, `nome` = nome).

use rusqlite::{Connection, OptionalExtension, params};

type R<T> = rusqlite::Result<T>;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Mapping {
    /// Combinazione in forma canonica (`Ctrl+Shift+KeyQ`).
    pub codice: String,
    /// `plugin` o `azione` (preset e varianti arrivano con l'iterazione 5).
    pub tipo: String,
    #[serde(rename = "ref")]
    pub ref_: String,
    pub nome: Option<String>,
    /// Destinazione del caricamento: `None` = traccia selezionata, `take` = item selezionato.
    #[serde(default)]
    pub contesto: Option<String>,
}

pub fn list(c: &Connection) -> R<Vec<Mapping>> {
    list_in(c, "tasto")
}

/// Assegna la combinazione: se era già usata, la nuova assegnazione sostituisce la vecchia.
pub fn set(c: &Connection, m: &Mapping) -> R<()> {
    set_in(c, "tasto", m)
}

pub fn delete(c: &Connection, codice: &str) -> R<()> {
    delete_in(c, "tasto", codice)
}

/// Come sopra, per una sorgente data: `tasto` o `midi` (iterazione 10, codici `nota:1:60`…).
pub fn list_in(c: &Connection, sorgente: &str) -> R<Vec<Mapping>> {
    c.prepare("SELECT codice, tipo, ref, nome, contesto FROM mappatura WHERE sorgente = ?1 ORDER BY codice")?
        .query_map([sorgente], row)?
        .collect()
}

pub fn get_in(c: &Connection, sorgente: &str, codice: &str) -> R<Option<Mapping>> {
    c.query_row("SELECT codice, tipo, ref, nome, contesto FROM mappatura WHERE sorgente = ?1 AND codice = ?2", [sorgente, codice], row)
        .optional()
}

pub fn set_in(c: &Connection, sorgente: &str, m: &Mapping) -> R<()> {
    c.execute(
        "INSERT INTO mappatura (sorgente, codice, tipo, ref, nome, contesto) VALUES (?6, ?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(sorgente, codice) DO UPDATE SET tipo = excluded.tipo, ref = excluded.ref, nome = excluded.nome,
             contesto = excluded.contesto",
        params![m.codice, m.tipo, m.ref_, m.nome, m.contesto, sorgente],
    )?;
    Ok(())
}

pub fn delete_in(c: &Connection, sorgente: &str, codice: &str) -> R<()> {
    c.execute("DELETE FROM mappatura WHERE sorgente = ?1 AND codice = ?2", [sorgente, codice])?;
    Ok(())
}

fn row(r: &rusqlite::Row) -> R<Mapping> {
    Ok(Mapping { codice: r.get(0)?, tipo: r.get(1)?, ref_: r.get(2)?, nome: r.get(3)?, contesto: r.get(4)? })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(codice: &str, tipo: &str, r: &str) -> Mapping {
        Mapping { codice: codice.into(), tipo: tipo.into(), ref_: r.into(), nome: None, contesto: None }
    }

    #[test]
    fn assegna_sostituisce_e_toglie() {
        let mut c = Connection::open_in_memory().unwrap();
        crate::index::db::migrate(&mut c).unwrap();
        set(&c, &m("KeyQ", "plugin", "1")).unwrap();
        set(&c, &Mapping { nome: Some("Transport: Play/stop".into()), ..m("Shift+KeyQ", "azione", "40044") }).unwrap();
        set(&c, &m("KeyQ", "plugin", "2")).unwrap(); // stessa combinazione: sostituisce
        let l = list(&c).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(get_in(&c, "tasto", "KeyQ").unwrap().unwrap().ref_, "2");
        assert_eq!(get_in(&c, "tasto", "Shift+KeyQ").unwrap().unwrap().nome.as_deref(), Some("Transport: Play/stop"));
        delete(&c, "KeyQ").unwrap();
        assert!(get_in(&c, "tasto", "KeyQ").unwrap().is_none());
        assert_eq!(list(&c).unwrap().len(), 1);
    }
}
