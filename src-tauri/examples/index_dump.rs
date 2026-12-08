//! Stampa in JSON l'indice letto dalle cache di REAPER (per tools/compare-index.mjs).
//! Uso: cargo run --example index_dump [cartella_risorse]
fn main() {
    let dir = std::env::args()
        .nth(1)
        .map(std::path::PathBuf::from)
        .or_else(thak_library_lib::index::default_resource_dir)
        .expect("cartella risorse di REAPER non trovata");
    let (entries, report) = thak_library_lib::index::scan(&dir);
    println!("{}", serde_json::json!({ "entries": entries, "report": report }));
}
