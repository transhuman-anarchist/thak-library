//! Elenca le porte MIDI in ingresso viste da Windows e, con `ascolta`, stampa i messaggi per 15 s.
//! Uso: cargo run --example midi_ports [ascolta]
fn main() {
    let m = midir::MidiInput::new("thak-library-prova").expect("MIDI non disponibile");
    let ports = m.ports();
    println!("{} porte in ingresso", ports.len());
    for p in &ports {
        println!("- {}", m.port_name(p).unwrap_or_default());
    }
    if std::env::args().nth(1).as_deref() == Some("ascolta") {
        let mut conns = Vec::new();
        for p in &ports {
            let name = m.port_name(p).unwrap_or_default();
            let mi = midir::MidiInput::new("thak-library-prova").unwrap();
            let n2 = name.clone();
            match mi.connect(p, "ascolto", move |_, msg, _| println!("{n2}: {msg:02X?}"), ()) {
                Ok(c) => conns.push(c),
                Err(e) => println!("{name}: non apribile ({e})"),
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(15));
    }
}
