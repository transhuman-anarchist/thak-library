//! Controllo di salute su una copia del DB dell'app (il DB vero non si tocca), con le cartelle
//! dei progetti date. Stampa il rapporto in JSON.
//! Uso: cargo run --example health_dump -- <copia del DB> <cartella progetti>...
fn main() {
    use thak_library_lib::{health, index};
    let mut args = std::env::args().skip(1);
    let db = args.next().expect("percorso della copia del DB");
    let folders: Vec<String> = args.collect();
    let dir = index::default_resource_dir().expect("cartella risorse di REAPER non trovata");
    let conn = index::db::open(std::path::Path::new(&db)).expect("DB");
    health::set_list(&conn, health::KEY_FOLDERS, &folders).unwrap();
    let m = std::sync::Mutex::new(conn);
    let t = std::time::Instant::now();
    let rep = health::check(&m, &dir, 0).expect("controllo");
    eprintln!("controllo in {} ms", t.elapsed().as_millis());
    println!("{}", serde_json::to_string_pretty(&rep).unwrap());
}
