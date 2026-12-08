//! Database SQLite dell'app (descrizione §6.9), con migrazioni numerate su `user_version`.

use super::ini::Entry;
use rusqlite::{Connection, params};
use std::collections::HashSet;

/// Migrazioni in ordine: la i-esima porta `user_version` da i a i+1. Non si modificano mai
/// quelle già rilasciate, se ne aggiungono di nuove in coda.
const MIGRATIONS: &[&str] = &[
    // 1 — schema iniziale (descrizione §6.9). Aggiunta rispetto alla specifica: `strumento`,
    // necessario all'iterazione 3 (traccia nuova con il nome del plugin per gli strumenti).
    r#"
    CREATE TABLE plugin (
        id INTEGER PRIMARY KEY,
        chiave_reaper TEXT NOT NULL UNIQUE,
        nome TEXT NOT NULL,
        marca TEXT,
        formato TEXT NOT NULL CHECK (formato IN ('VST2','VST3','CLAP','JSFX')),
        strumento INTEGER NOT NULL DEFAULT 0,
        categoria_reaper TEXT,
        percorso_file TEXT,
        dimensione_byte INTEGER,
        stato TEXT NOT NULL DEFAULT 'ok'
            CHECK (stato IN ('ok','mancante','cattura_fallita','non_caricabile')),
        immagine_path TEXT,
        preferito INTEGER NOT NULL DEFAULT 0,
        aggiunto_il INTEGER NOT NULL,
        visto_il INTEGER NOT NULL
    );
    CREATE TABLE tag (id INTEGER PRIMARY KEY, nome TEXT NOT NULL UNIQUE);
    CREATE TABLE plugin_tag (
        plugin_id INTEGER NOT NULL REFERENCES plugin(id) ON DELETE CASCADE,
        tag_id INTEGER NOT NULL REFERENCES tag(id) ON DELETE CASCADE,
        PRIMARY KEY (plugin_id, tag_id)
    );
    CREATE TABLE deck (id INTEGER PRIMARY KEY, nome TEXT NOT NULL, ordine INTEGER NOT NULL DEFAULT 0,
        fissato INTEGER NOT NULL DEFAULT 0);
    CREATE TABLE deck_voce (
        deck_id INTEGER NOT NULL REFERENCES deck(id) ON DELETE CASCADE,
        tipo TEXT NOT NULL CHECK (tipo IN ('plugin','preset')),
        ref_id INTEGER NOT NULL,
        ordine INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE preset_tono (id INTEGER PRIMARY KEY, nome TEXT NOT NULL, strumento TEXT, note TEXT,
        copertina_plugin_id INTEGER REFERENCES plugin(id), preferito INTEGER NOT NULL DEFAULT 0,
        creato_il INTEGER NOT NULL);
    CREATE TABLE variante (id INTEGER PRIMARY KEY,
        preset_id INTEGER NOT NULL REFERENCES preset_tono(id) ON DELETE CASCADE,
        nome TEXT NOT NULL, rfxchain_path TEXT NOT NULL, ordine INTEGER NOT NULL DEFAULT 0);
    CREATE TABLE mappatura (id INTEGER PRIMARY KEY,
        sorgente TEXT NOT NULL CHECK (sorgente IN ('tasto','midi')), codice TEXT NOT NULL,
        tipo TEXT NOT NULL CHECK (tipo IN ('plugin','preset','variante','azione')), ref TEXT NOT NULL,
        contesto TEXT);
    CREATE TABLE caricamento (id INTEGER PRIMARY KEY, tipo TEXT NOT NULL, ref_id INTEGER,
        traccia_guid TEXT, fx_guid TEXT, quando INTEGER NOT NULL);
    CREATE TABLE progetto (id INTEGER PRIMARY KEY, percorso TEXT NOT NULL UNIQUE, modificato_il INTEGER);
    CREATE TABLE progetto_plugin (
        progetto_id INTEGER NOT NULL REFERENCES progetto(id) ON DELETE CASCADE,
        plugin_id INTEGER NOT NULL REFERENCES plugin(id) ON DELETE CASCADE,
        PRIMARY KEY (progetto_id, plugin_id)
    );
    CREATE TABLE impostazione (chiave TEXT PRIMARY KEY, valore TEXT);
    "#,
    // 2 — iterazione 4: una combinazione punta a una sola cosa; `nome` conserva il nome
    // dell'azione di REAPER, per mostrarlo anche con REAPER chiuso.
    r#"
    CREATE UNIQUE INDEX mappatura_sorgente_codice ON mappatura(sorgente, codice);
    ALTER TABLE mappatura ADD COLUMN nome TEXT;
    "#,
    // 3 — iterazione 5: tag manuali anche sui preset di tono (stessa tabella `tag` dei plugin).
    r#"
    CREATE TABLE preset_tag (
        preset_id INTEGER NOT NULL REFERENCES preset_tono(id) ON DELETE CASCADE,
        tag_id INTEGER NOT NULL REFERENCES tag(id) ON DELETE CASCADE,
        PRIMARY KEY (preset_id, tag_id)
    );
    "#,
    // 4 — iterazione 6: perché la cattura è fallita, quante volte (salute della libreria, §6.6),
    // e se l'immagine l'ha scelta l'utente (la cattura non la sovrascrive).
    r#"
    ALTER TABLE plugin ADD COLUMN cattura_motivo TEXT;
    ALTER TABLE plugin ADD COLUMN cattura_tentativi INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE plugin ADD COLUMN immagine_manuale INTEGER NOT NULL DEFAULT 0;
    "#,
    // 5 — iterazione 6: la GUI catturata è quella generica di Windows (cursori grigi dei plugin
    // di REAPER e dei JSFX senza grafica): la carta la mostra scura, sotto il nome.
    r#"
    ALTER TABLE plugin ADD COLUMN immagine_generica INTEGER NOT NULL DEFAULT 0;
    "#,
    // 6 — iterazione 7: un tasto può aprire una forma (Sidecar, Mini, Anello). Il CHECK di
    // `mappatura.tipo` non si modifica in SQLite: si ricrea la tabella. Più le 8 voci dell'Anello.
    r#"
    CREATE TABLE mappatura_nuova (id INTEGER PRIMARY KEY,
        sorgente TEXT NOT NULL CHECK (sorgente IN ('tasto','midi')), codice TEXT NOT NULL,
        tipo TEXT NOT NULL CHECK (tipo IN ('plugin','preset','variante','azione','forma')), ref TEXT NOT NULL,
        contesto TEXT, nome TEXT);
    INSERT INTO mappatura_nuova (id, sorgente, codice, tipo, ref, contesto, nome)
        SELECT id, sorgente, codice, tipo, ref, contesto, nome FROM mappatura;
    DROP TABLE mappatura;
    ALTER TABLE mappatura_nuova RENAME TO mappatura;
    CREATE UNIQUE INDEX mappatura_sorgente_codice ON mappatura(sorgente, codice);
    CREATE TABLE anello (
        posizione INTEGER PRIMARY KEY CHECK (posizione BETWEEN 0 AND 7),
        tipo TEXT NOT NULL CHECK (tipo IN ('plugin','preset')),
        ref_id INTEGER NOT NULL
    );
    "#,
    // 7 — iterazione 8: gli FX di ogni progetto come li scrive REAPER, anche quelli non presenti
    // nell'indice (i mancanti). Il riconoscimento verso `plugin` si fa alla lettura, così segue
    // l'indice senza rileggere i progetti; `progetto_plugin` della §6.9 resta inutilizzata.
    r#"
    CREATE TABLE progetto_fx (
        progetto_id INTEGER NOT NULL REFERENCES progetto(id) ON DELETE CASCADE,
        tipo TEXT NOT NULL,
        nome TEXT NOT NULL,
        file TEXT NOT NULL,
        istanze INTEGER NOT NULL DEFAULT 1,
        PRIMARY KEY (progetto_id, tipo, nome, file)
    );
    "#,
    // 8 — iterazione 9: varianti di un plugin singolo (stesso plugin, preset diverso) e tasti che
    // le caricano. `mappatura.contesto` = `take` per caricare sull'item selezionato (take FX).
    r#"
    CREATE TABLE plugin_variante (
        id INTEGER PRIMARY KEY,
        plugin_id INTEGER NOT NULL REFERENCES plugin(id) ON DELETE CASCADE,
        nome TEXT NOT NULL,
        preset TEXT NOT NULL,
        fonte TEXT NOT NULL DEFAULT 'manuale',
        ordine INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE mappatura_nuova (id INTEGER PRIMARY KEY,
        sorgente TEXT NOT NULL CHECK (sorgente IN ('tasto','midi')), codice TEXT NOT NULL,
        tipo TEXT NOT NULL CHECK (tipo IN ('plugin','preset','variante','azione','forma','variante_plugin')),
        ref TEXT NOT NULL, contesto TEXT, nome TEXT);
    INSERT INTO mappatura_nuova (id, sorgente, codice, tipo, ref, contesto, nome)
        SELECT id, sorgente, codice, tipo, ref, contesto, nome FROM mappatura;
    DROP TABLE mappatura;
    ALTER TABLE mappatura_nuova RENAME TO mappatura;
    CREATE UNIQUE INDEX mappatura_sorgente_codice ON mappatura(sorgente, codice);
    "#,
    // 9 — iterazione 10: dispositivi abbinati al telecomando, con il loro token persistente.
    r#"
    CREATE TABLE dispositivo (
        id INTEGER PRIMARY KEY,
        token TEXT NOT NULL UNIQUE,
        nome TEXT NOT NULL,
        creato_il INTEGER NOT NULL,
        visto_il INTEGER
    );
    "#,
    // 10 — iterazione 11: banco della modalità live (posizioni 1–16, controllate nel codice:
    // lo scambio di due posizioni passa per valori negativi). `midi` = nota o CC della posizione.
    r#"
    CREATE TABLE live_voce (
        pos INTEGER PRIMARY KEY,
        preset_id INTEGER NOT NULL REFERENCES preset_tono(id) ON DELETE CASCADE,
        variante_id INTEGER REFERENCES variante(id) ON DELETE SET NULL,
        midi TEXT UNIQUE
    );
    "#,
];

pub fn open(path: &std::path::Path) -> rusqlite::Result<Connection> {
    let mut conn = Connection::open(path)?;
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    migrate(&mut conn)?;
    Ok(conn)
}

pub fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let current: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

#[derive(Debug, Default, PartialEq, serde::Serialize)]
pub struct SyncReport {
    pub aggiunti: usize,
    pub tornati: usize,
    pub spariti: usize,
    pub totale_ok: usize,
}

/// Allinea la tabella `plugin` all'indice appena letto. I plugin spariti non si cancellano:
/// diventano `mancante`, così tag, note e immagine restano (descrizione §6.1).
pub fn sync(conn: &mut Connection, entries: &[Entry], now: i64) -> rusqlite::Result<SyncReport> {
    let tx = conn.transaction()?;
    let mut rep = SyncReport::default();
    let mut seen = HashSet::new();
    {
        let mut get = tx.prepare("SELECT id, stato FROM plugin WHERE chiave_reaper = ?1")?;
        let mut ins = tx.prepare(
            "INSERT INTO plugin (chiave_reaper, nome, marca, formato, strumento, categoria_reaper,
                percorso_file, dimensione_byte, stato, aggiunto_il, visto_il) VALUES (?1,?2,?3,?4,?5,?6,?7,?9,'ok',?8,?8)",
        )?;
        let mut upd = tx.prepare(
            "UPDATE plugin SET nome=?2, marca=?3, formato=?4, strumento=?5, categoria_reaper=?6,
                percorso_file=?7, dimensione_byte=?9, visto_il=?8,
                stato = CASE WHEN stato IN ('mancante','non_caricabile') THEN 'ok' ELSE stato END
             WHERE id = ?1",
        )?;
        for e in entries {
            if !seen.insert(e.key.as_str()) {
                continue; // chiave doppia nella cache: conta una volta sola
            }
            let row: Option<(i64, String)> =
                get.query_row([&e.key], |r| Ok((r.get(0)?, r.get(1)?))).ok();
            let fmt = e.format.as_str();
            let path = e.path.as_deref().unwrap_or(&e.file);
            let size = e.size.map(|s| s as i64);
            match row {
                None => {
                    ins.execute(params![e.key, e.name, e.vendor, fmt, e.instrument, e.category, path, now, size])?;
                    rep.aggiunti += 1;
                }
                Some((id, stato)) => {
                    upd.execute(params![id, e.name, e.vendor, fmt, e.instrument, e.category, path, now, size])?;
                    if stato == "mancante" || stato == "non_caricabile" {
                        rep.tornati += 1;
                    }
                }
            }
        }
    }
    rep.spariti = tx.execute(
        "UPDATE plugin SET stato = 'mancante' WHERE visto_il < ?1 AND stato NOT IN ('mancante','non_caricabile')",
        [now],
    )?;
    // un non caricabile che non c'è più nella cache torna mancante; `mark_unloadable` lo rimette
    // non caricabile se il file è ancora tra quelli che REAPER non riesce a caricare
    tx.execute("UPDATE plugin SET stato = 'mancante' WHERE visto_il < ?1 AND stato = 'non_caricabile'", [now])?;
    rep.totale_ok = tx.query_row("SELECT COUNT(*) FROM plugin WHERE stato NOT IN ('mancante','non_caricabile')", [], |r| r.get::<_, i64>(0))? as usize;
    tx.commit()?;
    Ok(rep)
}

/// I plugin del DB spariti dall'indice il cui file è tra quelli che REAPER ha esaminato senza
/// trovarci un plugin diventano `non_caricabile` (prima erano nella cache con un nome: per es.
/// una licenza scaduta). `files` sono i nomi come nella cache.
pub fn mark_unloadable(conn: &mut Connection, files: &[&str]) -> rusqlite::Result<usize> {
    use super::files::mangle;
    let bad: HashSet<String> = files.iter().map(|f| mangle(f)).collect();
    let tx = conn.transaction()?;
    let mut n = 0;
    {
        let mut st = tx.prepare("SELECT id, percorso_file FROM plugin WHERE stato = 'mancante' AND formato IN ('VST2','VST3')")?;
        let rows: Vec<(i64, Option<String>)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        for (id, path) in rows {
            let Some(path) = path else { continue };
            let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(path);
            if bad.contains(&mangle(&name)) {
                n += tx.execute("UPDATE plugin SET stato = 'non_caricabile' WHERE id = ?1", [id])?;
            }
        }
    }
    tx.commit()?;
    Ok(n)
}

#[derive(Debug, serde::Serialize)]
pub struct PluginRow {
    pub id: i64,
    pub chiave: String,
    pub nome: String,
    pub marca: Option<String>,
    pub formato: String,
    pub strumento: bool,
    pub categoria: Option<String>,
    pub stato: String,
}

pub fn list(conn: &Connection) -> rusqlite::Result<Vec<PluginRow>> {
    let mut st = conn.prepare(
        "SELECT id, chiave_reaper, nome, marca, formato, strumento, categoria_reaper, stato
         FROM plugin ORDER BY nome COLLATE NOCASE, formato",
    )?;
    let rows = st.query_map([], |r| {
        Ok(PluginRow {
            id: r.get(0)?,
            chiave: r.get(1)?,
            nome: r.get(2)?,
            marca: r.get(3)?,
            formato: r.get(4)?,
            strumento: r.get(5)?,
            categoria: r.get(6)?,
            stato: r.get(7)?,
        })
    })?;
    rows.collect()
}

pub fn get_setting(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT valore FROM impostazione WHERE chiave = ?1", [key], |r| r.get(0)).ok()
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO impostazione (chiave, valore) VALUES (?1, ?2)
         ON CONFLICT(chiave) DO UPDATE SET valore = excluded.valore",
        [key, value],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::ini::Format;

    fn mem() -> Connection {
        let mut c = Connection::open_in_memory().unwrap();
        migrate(&mut c).unwrap();
        c
    }

    fn entry(key: &str) -> Entry {
        Entry {
            key: key.into(),
            name: key.into(),
            vendor: None,
            format: Format::Vst3,
            instrument: false,
            file: "x.vst3".into(),
            category: None,
            path: None,
            size: None,
        }
    }

    #[test]
    fn migrazioni_idempotenti() {
        let mut c = mem();
        migrate(&mut c).unwrap();
        let v: i64 = c.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(v as usize, MIGRATIONS.len());
    }

    #[test]
    fn spariti_diventano_mancanti_e_tornano() {
        let mut c = mem();
        let r = sync(&mut c, &[entry("A"), entry("B")], 1).unwrap();
        assert_eq!(r, SyncReport { aggiunti: 2, tornati: 0, spariti: 0, totale_ok: 2 });

        c.execute("UPDATE plugin SET preferito = 1 WHERE chiave_reaper = 'B'", []).unwrap();
        let r = sync(&mut c, &[entry("A")], 2).unwrap();
        assert_eq!(r, SyncReport { aggiunti: 0, tornati: 0, spariti: 1, totale_ok: 1 });
        let (stato, pref): (String, bool) = c
            .query_row("SELECT stato, preferito FROM plugin WHERE chiave_reaper='B'", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!((stato.as_str(), pref), ("mancante", true), "resta nel DB con i suoi dati");

        let r = sync(&mut c, &[entry("A"), entry("B")], 3).unwrap();
        assert_eq!(r, SyncReport { aggiunti: 0, tornati: 1, spariti: 0, totale_ok: 2 });
    }

    #[test]
    fn stato_cattura_fallita_non_si_perde() {
        let mut c = mem();
        sync(&mut c, &[entry("A")], 1).unwrap();
        c.execute("UPDATE plugin SET stato = 'cattura_fallita'", []).unwrap();
        sync(&mut c, &[entry("A")], 2).unwrap();
        let s: String = c.query_row("SELECT stato FROM plugin", [], |r| r.get(0)).unwrap();
        assert_eq!(s, "cattura_fallita");
    }

    #[test]
    fn non_caricabile_da_reaper_e_ritorno() {
        let mut c = mem();
        let mut e = entry("VST3: GK (Audified)");
        e.path = Some(r"C:\VST3\Audified\GK Amplification 3 Pro.vst3".into());
        sync(&mut c, &[e.clone(), entry("B")], 1).unwrap();
        // REAPER non riesce più a caricarlo: nella cache resta la sola data
        sync(&mut c, &[entry("B")], 2).unwrap();
        assert_eq!(mark_unloadable(&mut c, &["GK_Amplification_3_Pro.vst3"]).unwrap(), 1);
        let stato = |c: &Connection| c.query_row("SELECT stato FROM plugin WHERE chiave_reaper LIKE 'VST3: GK%'", [], |r| r.get::<_, String>(0)).unwrap();
        assert_eq!(stato(&c), "non_caricabile");
        // alla scansione successiva resta non caricabile e non conta come "sparito" di nuovo
        let r = sync(&mut c, &[entry("B")], 3).unwrap();
        assert_eq!(r.spariti, 0);
        mark_unloadable(&mut c, &["GK_Amplification_3_Pro.vst3"]).unwrap();
        assert_eq!(stato(&c), "non_caricabile");
        // torna caricabile
        let r = sync(&mut c, &[e, entry("B")], 4).unwrap();
        assert_eq!((r.tornati, stato(&c).as_str()), (1, "ok"));
    }

    #[test]
    fn impostazioni() {
        let c = mem();
        assert_eq!(get_setting(&c, "x"), None);
        set_setting(&c, "x", "1").unwrap();
        set_setting(&c, "x", "2").unwrap();
        assert_eq!(get_setting(&c, "x").as_deref(), Some("2"));
    }
}
