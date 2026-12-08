//! Hotspot del PC (19/11/2026): il telefono si collega a una rete creata dal PC, senza router e
//! senza internet, e da lì apre il telecomando.
//!
//! È l'**hotspot mobile di Windows** (`NetworkOperatorTetheringManager`), con il nome e la password
//! impostati in Windows (Impostazioni › Rete e Internet › Hotspot mobile): l'app non li cambia, li
//! mostra e ne fa un QR. Windows lo lega a una connessione "da condividere", ma non pretende che
//! abbia internet: provato il 19/11 partendo dal profilo del cavo Ethernet scollegato, l'hotspot
//! parte, il PC prende `192.168.137.1` e la Condivisione connessione Internet dà gli indirizzi ai
//! telefoni. Quindi: prima la connessione a internet (a casa il telefono naviga anche), poi ogni
//! altro profilo noto.
//!
//! (Scartato il Wi‑Fi Direct "legacy": crea la rete, ma senza DHCP l'interfaccia resta su 169.254.x
//! e i telefoni non prendono un indirizzo.)
//!
//! L'indirizzo `192.168.137.1` non cambia mai ed entra nel certificato del telecomando.

use serde::Serialize;

pub const IP: &str = "192.168.137.1";
/// Impostazione: "1" = l'app accende l'hotspot all'avvio e lo riaccende se Windows lo spegne.
pub const KEY_AUTO: &str = "hotspot_auto";
/// Ogni quanto il custode controlla l'hotspot.
const OGNI: std::time::Duration = std::time::Duration::from_secs(30);

/// L'utente l'ha spento dal pulsante: il custode non lo riaccende finché non lo riaccende lui.
static SPENTO_A_MANO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn spento_a_mano(si: bool) {
    SPENTO_A_MANO.store(si, std::sync::atomic::Ordering::Relaxed);
}

/// Custode dell'hotspot (thread per tutta la vita dell'app): con l'opzione attiva lo accende appena
/// può (all'avvio di Windows il Wi‑Fi può non essere ancora pronto: si riprova) e lo riaccende se
/// Windows lo spegne, per esempio con "Risparmio energia" dopo minuti senza telefoni collegati.
#[cfg(windows)]
pub fn custode(auto: impl Fn() -> bool + Send + 'static) {
    std::thread::spawn(move || loop {
        if auto() && !SPENTO_A_MANO.load(std::sync::atomic::Ordering::Relaxed) && !stato().attivo {
            if let Err(e) = accendi() {
                eprintln!("hotspot automatico: {e}");
            }
        }
        std::thread::sleep(OGNI);
    });
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Stato {
    pub attivo: bool,
    pub ssid: Option<String>,
    pub password: Option<String>,
    /// Telefoni collegati all'hotspot.
    pub client: Option<u32>,
}

/// Testo del QR per entrare in una rete Wi‑Fi (formato riconosciuto da Android e iPhone).
pub fn qr_wifi(ssid: &str, password: &str) -> String {
    let e = |s: &str| s.chars().flat_map(|c| if "\\;,:\"".contains(c) { vec!['\\', c] } else { vec![c] }).collect::<String>();
    format!("WIFI:T:WPA;S:{};P:{};;", e(ssid), e(password))
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::Networking::Connectivity::{ConnectionProfile, NetworkInformation};
    use windows::Networking::NetworkOperators::{NetworkOperatorTetheringManager, TetheringCapability, TetheringOperationStatus, TetheringOperationalState};

    fn e(x: windows::core::Error) -> String {
        x.message().to_string()
    }

    /// Gestore dell'hotspot: prima la connessione a internet, poi ogni profilo che Windows accetta
    /// di condividere anche se scollegato (fuori casa non c'è internet).
    fn gestore() -> Result<NetworkOperatorTetheringManager, String> {
        let mut profili: Vec<ConnectionProfile> = Vec::new();
        if let Ok(p) = NetworkInformation::GetInternetConnectionProfile() {
            profili.push(p);
        }
        if let Ok(tutti) = NetworkInformation::GetConnectionProfiles() {
            profili.extend(tutti);
        }
        let mut ultimo = "nessuna connessione su cui appoggiare l'hotspot".to_string();
        for p in profili {
            match NetworkOperatorTetheringManager::GetTetheringCapabilityFromConnectionProfile(&p) {
                Ok(TetheringCapability::Enabled) => match NetworkOperatorTetheringManager::CreateFromConnectionProfile(&p) {
                    Ok(m) => return Ok(m),
                    Err(x) => ultimo = e(x),
                },
                Ok(c) => ultimo = format!("hotspot non disponibile ({c:?})"),
                Err(x) => ultimo = e(x),
            }
        }
        Err(ultimo)
    }

    fn acceso(m: &NetworkOperatorTetheringManager) -> bool {
        m.TetheringOperationalState().map(|s| s == TetheringOperationalState::On).unwrap_or(false)
    }

    /// Stato attuale, anche se l'hotspot l'ha acceso Windows (Impostazioni) o un avvio precedente.
    pub fn stato() -> Stato {
        let Ok(m) = gestore() else { return Stato::default() };
        let cfg = m.GetCurrentAccessPointConfiguration().ok();
        Stato {
            attivo: acceso(&m),
            ssid: cfg.as_ref().and_then(|c| c.Ssid().ok()).map(|s| s.to_string()),
            password: cfg.as_ref().and_then(|c| c.Passphrase().ok()).map(|s| s.to_string()),
            client: m.ClientCount().ok(),
        }
    }

    /// Bloccante (qualche secondo): si chiama fuori dal thread dell'interfaccia.
    pub fn accendi() -> Result<Stato, String> {
        let m = gestore()?;
        if !acceso(&m) {
            let r = m.StartTetheringAsync().and_then(|a| a.join()).map_err(e)?;
            let st = r.Status().map_err(e)?;
            if st != TetheringOperationStatus::Success {
                let msg = r.AdditionalErrorMessage().map(|s| s.to_string()).unwrap_or_default();
                return Err(match st {
                    TetheringOperationStatus::WiFiDeviceOff => "il Wi‑Fi del PC è spento: accendilo".to_string(),
                    _ => format!("Windows non ha acceso l'hotspot ({st:?}) {msg}").trim().to_string(),
                });
            }
        }
        Ok(stato())
    }

    pub fn spegni() -> Result<Stato, String> {
        let m = gestore()?;
        if acceso(&m) {
            m.StopTetheringAsync().and_then(|a| a.join()).map_err(e)?;
        }
        Ok(stato())
    }
}

#[cfg(windows)]
pub use win::{accendi, spegni, stato};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_della_rete() {
        assert_eq!(qr_wifi("Thak", "abc"), "WIFI:T:WPA;S:Thak;P:abc;;");
        assert_eq!(qr_wifi("a;b", "c:d\\"), "WIFI:T:WPA;S:a\\;b;P:c\\:d\\\\;;");
    }
}
