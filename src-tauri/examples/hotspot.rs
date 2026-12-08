//! Prova dell'hotspot del PC (src/hotspot.rs). Uso: cargo run --example hotspot -- [stato|accendi|spegni]
//! La password non si stampa: è quella dell'hotspot mobile di Windows.
use thak_library_lib::hotspot;

fn main() {
    let r = match std::env::args().nth(1).as_deref() {
        Some("accendi") => hotspot::accendi(),
        Some("spegni") => hotspot::spegni(),
        _ => Ok(hotspot::stato()),
    };
    match r {
        Ok(s) => println!("attivo {} · rete {:?} · password {} · telefoni {:?}", s.attivo, s.ssid, if s.password.is_some() { "impostata" } else { "assente" }, s.client),
        Err(e) => println!("errore: {e}"),
    }
    println!("{} presente: {}", hotspot::IP, std::net::UdpSocket::bind((hotspot::IP, 0)).is_ok());
}
