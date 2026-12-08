//! Stampa gli ultimi caricamenti registrati nel DB dell'app (verifica dell'iterazione 3).
fn main() {
    let db = std::path::Path::new(&std::env::var("APPDATA").unwrap()).join("app.thak.library").join("thak-library.db");
    let c = rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let mut st = c
        .prepare("SELECT c.quando, c.tipo, p.nome, c.traccia_guid, c.fx_guid FROM caricamento c LEFT JOIN plugin p ON p.id = c.ref_id ORDER BY c.id DESC LIMIT 9")
        .unwrap();
    let rows = st
        .query_map([], |r| Ok(format!("{} {} {:?} {} {}", r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?)))
        .unwrap();
    for r in rows {
        println!("{}", r.unwrap());
    }
}
