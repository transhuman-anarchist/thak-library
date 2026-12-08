//! Analisi offline di una base da riga di comando (prova della fase 5), come `show_analizza`.
//! Uso: cargo run --example analisi -- <file> [da] [durata] [sens cassa] [sens rullante] [sens charleston]
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let Some(file) = a.first() else {
        eprintln!("uso: analisi <file> [da] [durata] [sens...]");
        std::process::exit(2);
    };
    let num = |i: usize, d: f64| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let t0 = std::time::Instant::now();
    match thak_library_lib::show::analisi::file(std::path::Path::new(file), num(1, 0.0), num(2, 0.0), &[num(3, 50.0), num(4, 50.0), num(5, 50.0)]) {
        Ok(r) => {
            eprintln!("{:.2} s di audio in {} ms", r.durata, t0.elapsed().as_millis());
            println!("{}", serde_json::to_string(&r).unwrap());
        }
        Err(e) => {
            println!("{}", serde_json::json!({ "errore": e }));
            std::process::exit(1);
        }
    }
}
