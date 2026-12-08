//! Watcher sui file `.ini` di REAPER: a ogni modifica (con un breve antirimbalzo) chiama `on_change`.

use notify::{RecursiveMode, Watcher};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

const DEBOUNCE: Duration = Duration::from_millis(500);

/// Osserva la cartella risorse (non ricorsivo) e reagisce solo ai file in `super::SOURCES`.
/// Il watcher resta attivo finché il valore restituito non viene distrutto.
pub fn start(
    dir: &Path,
    on_change: impl Fn() + Send + 'static,
) -> notify::Result<notify::RecommendedWatcher> {
    let (tx, rx) = mpsc::channel::<()>();
    let mut w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(ev) = res else { return };
        let relevant = ev.paths.iter().any(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| super::SOURCES.iter().any(|s| s.eq_ignore_ascii_case(n)))
        });
        if relevant {
            let _ = tx.send(());
        }
    })?;
    w.watch(dir, RecursiveMode::NonRecursive)?;

    std::thread::spawn(move || {
        // finisce quando il watcher viene distrutto e il canale si chiude
        while rx.recv().is_ok() {
            while rx.recv_timeout(DEBOUNCE).is_ok() {}
            on_change();
        }
    });
    Ok(w)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

    #[test]
    fn reagisce_solo_ai_file_di_reaper() {
        let d = std::env::temp_dir().join(format!("thak-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let h = hits.clone();
        let _w = start(&d, move || { h.fetch_add(1, Ordering::SeqCst); }).unwrap();

        std::fs::write(d.join("altro.txt"), "x").unwrap();
        std::thread::sleep(Duration::from_millis(900));
        assert_eq!(hits.load(Ordering::SeqCst), 0, "file estranei ignorati");

        for i in 0..3 {
            std::fs::write(d.join("reaper-jsfx.ini"), format!("VERSION {i}")).unwrap();
        }
        std::thread::sleep(Duration::from_millis(1200));
        assert_eq!(hits.load(Ordering::SeqCst), 1, "più scritture ravvicinate = una riscansione");
    }
}
