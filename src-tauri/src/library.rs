//! Libreria dell'utente sopra l'indice: preferiti, tag manuali, deck (descrizione §4, §6.8).

use rusqlite::{Connection, OptionalExtension, params};

#[derive(Debug, serde::Serialize)]
pub struct Plugin {
    pub id: i64,
    pub chiave: String,
    pub nome: String,
    pub marca: Option<String>,
    pub formato: String,
    pub strumento: bool,
    pub categoria: Option<String>,
    pub stato: String,
    pub immagine: Option<String>,
    /// Immagine scelta dall'utente (trascinata sulla carta).
    pub immagine_manuale: bool,
    /// GUI generica di Windows (cursori grigi): la carta la mostra scura sotto il nome.
    pub immagine_generica: bool,
    /// Perché l'ultima cattura è fallita.
    pub motivo: Option<String>,
    pub preferito: bool,
    pub tag: Vec<i64>,
}

#[derive(Debug, serde::Serialize, PartialEq)]
pub struct Tag {
    pub id: i64,
    pub nome: String,
}

#[derive(Debug, serde::Serialize, PartialEq)]
pub struct Deck {
    pub id: i64,
    pub nome: String,
    pub fissato: bool,
    /// Id dei plugin del deck, in ordine.
    pub plugin: Vec<i64>,
}

#[derive(Debug, serde::Serialize)]
pub struct Library {
    pub plugin: Vec<Plugin>,
    pub tag: Vec<Tag>,
    pub deck: Vec<Deck>,
}

type R<T> = rusqlite::Result<T>;

/// Tutto ciò che serve al frontend in una sola lettura: il filtraggio avviene lato frontend.
pub fn load(c: &Connection) -> R<Library> {
    let mut tags_of: std::collections::HashMap<i64, Vec<i64>> = Default::default();
    {
        let mut st = c.prepare("SELECT plugin_id, tag_id FROM plugin_tag ORDER BY tag_id")?;
        for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
            let (p, t) = row?;
            tags_of.entry(p).or_default().push(t);
        }
    }
    let mut st = c.prepare(
        "SELECT id, chiave_reaper, nome, marca, formato, strumento, categoria_reaper, stato,
                immagine_path, preferito, immagine_manuale, cattura_motivo, immagine_generica FROM plugin",
    )?;
    let plugin = st
        .query_map([], |r| {
            let id: i64 = r.get(0)?;
            Ok(Plugin {
                id,
                chiave: r.get(1)?,
                nome: r.get(2)?,
                marca: r.get(3)?,
                formato: r.get(4)?,
                strumento: r.get(5)?,
                categoria: r.get(6)?,
                stato: r.get(7)?,
                immagine: r.get(8)?,
                preferito: r.get(9)?,
                immagine_manuale: r.get(10)?,
                motivo: r.get(11)?,
                immagine_generica: r.get(12)?,
                tag: Vec::new(),
            })
        })?
        .collect::<R<Vec<_>>>()?
        .into_iter()
        .map(|mut p| {
            p.tag = tags_of.remove(&p.id).unwrap_or_default();
            p
        })
        .collect();

    let tag = c
        .prepare("SELECT id, nome FROM tag ORDER BY nome COLLATE NOCASE")?
        .query_map([], |r| Ok(Tag { id: r.get(0)?, nome: r.get(1)? }))?
        .collect::<R<Vec<_>>>()?;

    let mut deck = c
        .prepare("SELECT id, nome, fissato FROM deck ORDER BY fissato DESC, ordine, id")?
        .query_map([], |r| Ok(Deck { id: r.get(0)?, nome: r.get(1)?, fissato: r.get(2)?, plugin: vec![] }))?
        .collect::<R<Vec<_>>>()?;
    let mut items = c.prepare(
        "SELECT ref_id FROM deck_voce WHERE deck_id = ?1 AND tipo = 'plugin' ORDER BY ordine, rowid",
    )?;
    for d in &mut deck {
        d.plugin = items.query_map([d.id], |r| r.get(0))?.collect::<R<Vec<i64>>>()?;
    }
    Ok(Library { plugin, tag, deck })
}

pub fn set_favorite(c: &Connection, plugin_id: i64, on: bool) -> R<()> {
    c.execute("UPDATE plugin SET preferito = ?2 WHERE id = ?1", params![plugin_id, on])?;
    Ok(())
}

// ------------------------------------------------------------------ tag

/// Crea il tag (o restituisce quello esistente con lo stesso nome, senza distinguere maiuscole).
pub fn tag_create(c: &Connection, nome: &str) -> R<i64> {
    let nome = nome.trim();
    if let Some(id) = c
        .query_row("SELECT id FROM tag WHERE nome = ?1 COLLATE NOCASE", [nome], |r| r.get(0))
        .optional()?
    {
        return Ok(id);
    }
    c.execute("INSERT INTO tag (nome) VALUES (?1)", [nome])?;
    Ok(c.last_insert_rowid())
}

pub fn tag_delete(c: &Connection, id: i64) -> R<()> {
    c.execute("DELETE FROM tag WHERE id = ?1", [id])?;
    Ok(())
}

pub fn tag_assign(c: &Connection, plugin_id: i64, tag_id: i64, on: bool) -> R<()> {
    if on {
        c.execute("INSERT OR IGNORE INTO plugin_tag (plugin_id, tag_id) VALUES (?1, ?2)", [plugin_id, tag_id])?;
    } else {
        c.execute("DELETE FROM plugin_tag WHERE plugin_id = ?1 AND tag_id = ?2", [plugin_id, tag_id])?;
    }
    Ok(())
}

// ------------------------------------------------------------------ deck

pub fn deck_create(c: &Connection, nome: &str) -> R<i64> {
    c.execute(
        "INSERT INTO deck (nome, ordine) VALUES (?1, (SELECT COALESCE(MAX(ordine), -1) + 1 FROM deck))",
        [nome.trim()],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn deck_rename(c: &Connection, id: i64, nome: &str) -> R<()> {
    c.execute("UPDATE deck SET nome = ?2 WHERE id = ?1", params![id, nome.trim()])?;
    Ok(())
}

pub fn deck_set_pinned(c: &Connection, id: i64, on: bool) -> R<()> {
    c.execute("UPDATE deck SET fissato = ?2 WHERE id = ?1", params![id, on])?;
    Ok(())
}

pub fn deck_delete(c: &Connection, id: i64) -> R<()> {
    c.execute("DELETE FROM deck WHERE id = ?1", [id])?;
    Ok(())
}

/// Nuovo ordine dei deck: `ids` nell'ordine voluto (dal trascinamento nella barra laterale).
pub fn deck_reorder(c: &mut Connection, ids: &[i64]) -> R<()> {
    let tx = c.transaction()?;
    for (i, id) in ids.iter().enumerate() {
        tx.execute("UPDATE deck SET ordine = ?2 WHERE id = ?1", params![id, i as i64])?;
    }
    tx.commit()
}

/// Aggiunge un plugin in coda al deck; se c'è già non fa nulla.
pub fn deck_add(c: &Connection, deck_id: i64, plugin_id: i64) -> R<()> {
    c.execute(
        "INSERT INTO deck_voce (deck_id, tipo, ref_id, ordine)
         SELECT ?1, 'plugin', ?2, (SELECT COALESCE(MAX(ordine), -1) + 1 FROM deck_voce WHERE deck_id = ?1)
         WHERE NOT EXISTS (SELECT 1 FROM deck_voce WHERE deck_id = ?1 AND tipo = 'plugin' AND ref_id = ?2)",
        [deck_id, plugin_id],
    )?;
    Ok(())
}

pub fn deck_remove(c: &Connection, deck_id: i64, plugin_id: i64) -> R<()> {
    c.execute(
        "DELETE FROM deck_voce WHERE deck_id = ?1 AND tipo = 'plugin' AND ref_id = ?2",
        [deck_id, plugin_id],
    )?;
    Ok(())
}

// ------------------------------------------------------------------ caricamenti

/// Dati del plugin che servono per caricarlo.
pub struct LoadInfo {
    pub chiave: String,
    pub nome: String,
    pub strumento: bool,
    pub stato: String,
}

pub fn load_info(c: &Connection, plugin_id: i64) -> R<Option<LoadInfo>> {
    c.query_row(
        "SELECT chiave_reaper, nome, strumento, stato FROM plugin WHERE id = ?1",
        [plugin_id],
        |r| Ok(LoadInfo { chiave: r.get(0)?, nome: r.get(1)?, strumento: r.get(2)?, stato: r.get(3)? }),
    )
    .optional()
}

/// Registra un caricamento riuscito (base per gli ultimi caricamenti della Mini).
pub fn record_load(c: &Connection, tipo: &str, ref_id: i64, track: &str, fx: &str, quando: i64) -> R<()> {
    c.execute(
        "INSERT INTO caricamento (tipo, ref_id, traccia_guid, fx_guid, quando) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![tipo, ref_id, track, fx, quando],
    )?;
    Ok(())
}

#[derive(Debug, serde::Serialize, PartialEq)]
pub struct Recent {
    pub tipo: String,
    pub ref_id: i64,
    pub quando: i64,
}

/// Ultimi caricamenti, dal più recente.
pub fn recent_loads(c: &Connection, n: i64) -> R<Vec<Recent>> {
    c.prepare("SELECT tipo, ref_id, quando FROM caricamento ORDER BY quando DESC, id DESC LIMIT ?1")?
        .query_map([n], |r| Ok(Recent { tipo: r.get(0)?, ref_id: r.get(1)?, quando: r.get(2)? }))?
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{db, ini};

    fn setup() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        c.pragma_update(None, "foreign_keys", true).unwrap();
        db::migrate(&mut c).unwrap();
        let e = |k: &str| ini::Entry {
            key: k.into(), name: k.into(), vendor: None, format: ini::Format::Vst3, instrument: false,
            file: "x".into(), category: None, path: None, size: None,
        };
        db::sync(&mut c, &[e("A"), e("B"), e("C")], 1).unwrap();
        c
    }
    fn id(c: &Connection, k: &str) -> i64 {
        c.query_row("SELECT id FROM plugin WHERE chiave_reaper = ?1", [k], |r| r.get(0)).unwrap()
    }

    #[test]
    fn caricamenti_registrati() {
        let c = setup();
        let a = id(&c, "A");
        let info = load_info(&c, a).unwrap().unwrap();
        assert_eq!((info.chiave.as_str(), info.stato.as_str()), ("A", "ok"));
        assert!(load_info(&c, 9999).unwrap().is_none());
        record_load(&c, "plugin", a, "{T1}", "{F1}", 10).unwrap();
        record_load(&c, "plugin", id(&c, "B"), "{T2}", "{F2}", 20).unwrap();
        let r = recent_loads(&c, 9).unwrap();
        assert_eq!(r.iter().map(|x| x.quando).collect::<Vec<_>>(), [20, 10]);
    }

    #[test]
    fn preferiti() {
        let c = setup();
        set_favorite(&c, id(&c, "B"), true).unwrap();
        let lib = load(&c).unwrap();
        let fav: Vec<_> = lib.plugin.iter().filter(|p| p.preferito).map(|p| p.chiave.as_str()).collect();
        assert_eq!(fav, ["B"]);
    }

    #[test]
    fn tag_assegnati_e_rimossi() {
        let c = setup();
        let t = tag_create(&c, "Basso").unwrap();
        assert_eq!(tag_create(&c, " basso ").unwrap(), t, "stesso nome = stesso tag");
        tag_assign(&c, id(&c, "A"), t, true).unwrap();
        tag_assign(&c, id(&c, "A"), t, true).unwrap();
        let lib = load(&c).unwrap();
        assert_eq!(lib.plugin.iter().find(|p| p.chiave == "A").unwrap().tag, vec![t]);
        tag_delete(&c, t).unwrap();
        assert!(load(&c).unwrap().plugin.iter().all(|p| p.tag.is_empty()), "cancellazione a cascata");
    }

    #[test]
    fn deck_completo() {
        let mut c = setup();
        let d1 = deck_create(&c, "Mix").unwrap();
        let d2 = deck_create(&c, "Live").unwrap();
        deck_add(&c, d1, id(&c, "C")).unwrap();
        deck_add(&c, d1, id(&c, "A")).unwrap();
        deck_add(&c, d1, id(&c, "C")).unwrap();
        deck_rename(&c, d2, "Dal vivo").unwrap();
        deck_reorder(&mut c, &[d2, d1]).unwrap();
        let lib = load(&c).unwrap();
        assert_eq!(lib.deck.iter().map(|d| d.nome.as_str()).collect::<Vec<_>>(), ["Dal vivo", "Mix"]);
        assert_eq!(lib.deck[1].plugin, vec![id(&c, "C"), id(&c, "A")], "ordine di inserimento, senza doppi");

        deck_set_pinned(&c, d1, true).unwrap();
        assert_eq!(load(&c).unwrap().deck[0].nome, "Mix", "i fissati vengono prima");

        deck_remove(&c, d1, id(&c, "C")).unwrap();
        deck_delete(&c, d2).unwrap();
        let lib = load(&c).unwrap();
        assert_eq!(lib.deck.len(), 1);
        assert_eq!(lib.deck[0].plugin, vec![id(&c, "A")]);
    }
}
