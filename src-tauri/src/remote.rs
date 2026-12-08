//! Telecomando sulla LAN (descrizione §6.7, iterazione 10). Spento di default. All'accensione
//! genera un codice di 6 cifre; un browser della stessa rete si abbina una volta con il codice
//! (o con il QR, che lo contiene) e riceve un token che resta salvato nel DB (`dispositivo`).
//! Nessun servizio esterno: la pagina, le fonti e le immagini sono servite dall'app.
//!
//! API (tutte tranne `/`, `/fonts/*` e `/api/pair` vogliono il token, in `Authorization:
//! Bearer <token>` o nel parametro `t` per le immagini):
//! - `POST /api/pair {code, nome}` → `{token}`
//! - `GET /api/status` → stato di REAPER
//! - `GET /api/library` → preferiti, deck, preset di tono, plugin
//! - `GET /api/img/{id}` → copertina WebP del plugin
//! - `POST /api/load {tipo, id, track_guid?}` → carica sulla traccia selezionata o su quella data
//! - `GET /api/project?rev=…` → tracce ed effetti del progetto aperto (`{unchanged}` se `rev` è quella attuale)
//! - `POST /api/select {track_guid}` → seleziona la traccia in REAPER
//! - `POST /api/fx {track_guid, fx_guid, action}` → finestra, bypass, preset, togli (comando `fx_action`)
//! - `POST /api/chain {track_guid, close?}` → apre (o chiude) la catena FX della traccia
//! - `GET /api/voce` → `{pc}`: c'è il riconoscimento vocale sul PC
//! - `GET /voce/ws?t=…` → WebSocket: audio del telefono in, testo riconosciuto out (`voce.rs`)
//!
//! Controllo vocale (16/11/2026): la stessa pagina è servita anche in **HTTPS sulla porta + 1**,
//! con un certificato autofirmato generato una volta e salvato nel DB, perché il browser concede
//! il microfono solo a una pagina sicura. Il riconoscimento gira nel telefono (vosk-browser, WASM,
//! senza internet): `GET /voce/vosk.js` è il motore, `GET /voce/modello.tar.gz` il modello italiano,
//! `GET /voce/parole.txt` il suo vocabolario, da cui la pagina costruisce la grammatica dei comandi
//! (`tools/modello-voce.mjs`). Sono pubblici: niente di personale, e il worker non manda il token.
//!
//! App sul telefono (16/11/2026): il telecomando è una PWA installabile (`/manifest.webmanifest`,
//! `/sw.js`, `/icone/*`). Perché il telefono si fidi dell'HTTPS, l'app crea una **autorità di
//! certificazione locale** (resta nel DB) e firma con quella il certificato del telecomando; il
//! telefono installa una volta `/certificato.crt` (l'autorità, in DER) e da lì niente avvisi.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

pub const DEFAULT_PORT: u16 = 7531;
pub const KEY_ON: &str = "telecomando_attivo";
pub const KEY_PORT: &str = "telecomando_porta";
const KEY_TLS: &str = "telecomando_tls";
/// Tentativi di codice sbagliati prima di cambiare codice.
const MAX_FAILS: u32 = 5;

/// Ciò che il server chiede all'app (implementato in `lib.rs`).
pub struct Api {
    pub library: Box<dyn Fn() -> Result<Value, String> + Send + Sync>,
    pub status: Box<dyn Fn() -> Value + Send + Sync>,
    pub image: Box<dyn Fn(i64) -> Option<std::path::PathBuf> + Send + Sync>,
    /// Bloccante: si chiama fuori dal runtime asincrono.
    /// Il terzo argomento è la traccia (GUID); nessuna = la selezionata.
    pub load: Box<dyn Fn(&str, i64, Option<&str>) -> Result<Value, String> + Send + Sync>,
    /// Istantanea del progetto (comando `get_project` del ponte), con la revisione già ricevuta. Bloccante.
    pub project: Box<dyn Fn(Option<String>) -> Result<Value, String> + Send + Sync>,
    /// Seleziona una traccia per GUID (comando `select_track`). Bloccante.
    pub select: Box<dyn Fn(&str) -> Result<Value, String> + Send + Sync>,
    /// Azione su un effetto: traccia, effetto (GUID) e azione del ponte. Bloccante.
    pub fx: Box<dyn Fn(&str, &str, &str) -> Result<Value, String> + Send + Sync>,
    /// Catena FX di una traccia: apri (o chiudi, `true`). Bloccante.
    pub chain: Box<dyn Fn(&str, bool) -> Result<Value, String> + Send + Sync>,
    /// Muto e solo: traccia (GUID; vuota con `unmute_all`/`unsolo_all`) e azione del ponte. Bloccante.
    pub track: Box<dyn Fn(&str, &str) -> Result<Value, String> + Send + Sync>,
    /// Banco live: posizioni occupate e stato (posizione attiva, in corso, errore).
    pub live: Box<dyn Fn() -> Result<Value, String> + Send + Sync>,
    /// Richiamo dal banco live: una posizione (`Some(pos)`) o un passo (+1 / -1). Esito a parole.
    pub live_go: Box<dyn Fn(Option<i64>, i64) -> Result<Value, String> + Send + Sync>,
    /// Percorso di un file vocale (`modello-it.tar.gz`, `parole.txt`), se presente.
    pub voice_file: Box<dyn Fn(&str) -> Option<std::path::PathBuf> + Send + Sync>,
}

struct Shared {
    db: Arc<Mutex<Connection>>,
    api: Api,
    code: Mutex<(String, u32)>,
    /// Whisper sul PC, caricato alla prima connessione vocale e tenuto finché il server è acceso.
    motore: Mutex<Option<Arc<crate::voce::Motore>>>,
}

/// Server acceso: per spegnerlo si lascia cadere (o si chiama `stop`).
pub struct Running {
    pub port: u16,
    /// Porta HTTPS (`port + 1`): quella del QR, l'unica dove il microfono funziona.
    pub https_port: u16,
    pub url: String,
    shared: Arc<Shared>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    tls: Option<axum_server::Handle>,
}

impl Running {
    pub fn code(&self) -> String {
        self.shared.code.lock().unwrap().0.clone()
    }
    pub fn stop(mut self) {
        self.shutdown();
    }
    fn shutdown(&mut self) {
        if let Some(s) = self.stop.take() {
            let _ = s.send(());
        }
        if let Some(h) = self.tls.take() {
            h.shutdown();
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Nome dell'autorità, in ASCII: le impostazioni dei telefoni lo mostrano così com'è.
const CA_NOME: &str = "Thak Library - autorita locale";
/// Validità del certificato del telecomando: Apple rifiuta i certificati TLS oltre 825 giorni.
const LEAF_GIORNI: i64 = 800;

fn params_ca(nome: &str) -> Result<rcgen::CertificateParams, String> {
    let mut p = rcgen::CertificateParams::new(Vec::<String>::new()).map_err(|e| e.to_string())?;
    p.distinguished_name.push(rcgen::DnType::CommonName, nome);
    p.distinguished_name.push(rcgen::DnType::OrganizationName, "Thak Library");
    p.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Constrained(0));
    p.key_usages = vec![rcgen::KeyUsagePurpose::KeyCertSign, rcgen::KeyUsagePurpose::CrlSign, rcgen::KeyUsagePurpose::DigitalSignature];
    let now = time::OffsetDateTime::now_utc();
    p.not_before = now - time::Duration::days(1);
    p.not_after = now + time::Duration::days(3650);
    Ok(p)
}

/// Certificato (catena PEM: telecomando + autorità) e chiave per l'HTTPS. L'autorità si crea una
/// volta e resta nel DB: il telefono la installa una sola volta. Il certificato del telecomando si
/// rifà quando cambia l'indirizzo sulla LAN o quando sta per scadere, sempre firmato dalla stessa.
fn tls_pem(db: &Mutex<Connection>, host: &str) -> Result<(String, String), String> {
    let c = db.lock().unwrap();
    let old = crate::index::db::get_setting(&c, KEY_TLS).and_then(|v| serde_json::from_str::<Value>(&v).ok()).unwrap_or(Value::Null);
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let valido = old["ca_nome"].is_string() && old["scade"].as_i64().is_some_and(|t| t - now > 30 * 86400);
    // il certificato vale per l'indirizzo sulla LAN e per quello dell'hotspot del PC (che non cambia)
    let chiave = format!("{host}|{}", crate::hotspot::IP);
    if valido && old["host"].as_str() == Some(chiave.as_str()) {
        if let (Some(cert), Some(key)) = (old["cert"].as_str(), old["key"].as_str()) {
            return Ok((cert.to_string(), key.to_string()));
        }
    }
    let e = |e: rcgen::Error| format!("certificato: {e}");
    // autorità: quella salvata, altrimenti una nuova. Per firmare si ricostruisce con lo stesso nome e
    // la stessa chiave: per il telefono è la stessa autorità che ha installato
    let (ca_key, ca_pem, ca_nome) = match (old["ca_key"].as_str(), old["ca_cert"].as_str(), old["ca_nome"].as_str()) {
        (Some(k), Some(c), Some(n)) => (rcgen::KeyPair::from_pem(k).map_err(e)?, c.to_string(), n.to_string()),
        _ => {
            let k = rcgen::KeyPair::generate().map_err(e)?;
            let c = params_ca(CA_NOME)?.self_signed(&k).map_err(e)?.pem();
            (k, c, CA_NOME.to_string())
        }
    };
    let ca = params_ca(&ca_nome)?.self_signed(&ca_key).map_err(e)?;
    let mut p = rcgen::CertificateParams::new(vec![host.to_string(), crate::hotspot::IP.to_string(), "localhost".to_string()]).map_err(e)?;
    p.distinguished_name.push(rcgen::DnType::CommonName, "Thak Library · telecomando");
    p.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    p.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature, rcgen::KeyUsagePurpose::KeyEncipherment];
    let t = time::OffsetDateTime::now_utc();
    p.not_before = t - time::Duration::days(1);
    p.not_after = t + time::Duration::days(LEAF_GIORNI);
    let scade = p.not_after.unix_timestamp();
    let leaf_key = rcgen::KeyPair::generate().map_err(e)?;
    let leaf = p.signed_by(&leaf_key, &ca, &ca_key).map_err(e)?;
    let (cert, key) = (format!("{}{}", leaf.pem(), ca_pem), leaf_key.serialize_pem());
    let v = json!({ "host": chiave, "cert": cert, "key": key, "scade": scade, "ca_key": ca_key.serialize_pem(), "ca_cert": ca_pem, "ca_nome": ca_nome });
    crate::index::db::set_setting(&c, KEY_TLS, &v.to_string()).map_err(|e| e.to_string())?;
    Ok((cert, key))
}

/// Certificato dell'autorità locale in DER, da installare sul telefono (`None` prima del primo avvio).
fn ca_der(db: &Mutex<Connection>) -> Option<Vec<u8>> {
    let c = db.lock().unwrap();
    let v = crate::index::db::get_setting(&c, KEY_TLS).and_then(|v| serde_json::from_str::<Value>(&v).ok())?;
    pem::parse(v["ca_cert"].as_str()?).ok().map(|p| p.contents().to_vec())
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("generatore casuale del sistema non disponibile");
    b
}

pub fn new_code() -> String {
    let n = u32::from_le_bytes(random_bytes::<4>()) % 1_000_000;
    format!("{n:06}")
}

pub fn new_token() -> String {
    random_bytes::<24>().iter().map(|b| format!("{b:02x}")).collect()
}

/// Indirizzo IPv4 di questa macchina sulla LAN. Un socket UDP "connesso" sceglie l'interfaccia
/// senza spedire nulla (UDP non ha handshake): nessun traffico esce dalla macchina.
pub fn lan_ip() -> Option<std::net::Ipv4Addr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("10.254.254.254:9").ok()?;
    match s.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

/// QR in SVG (moduli scuri su fondo osso: i lettori dei telefoni vogliono il contrasto classico).
pub fn qr_svg(text: &str) -> String {
    use qrcode::render::svg;
    qrcode::QrCode::new(text.as_bytes())
        .map(|q| q.render::<svg::Color>().min_dimensions(220, 220).dark_color(svg::Color("#07080A")).light_color(svg::Color("#E6E1D6")).build())
        .unwrap_or_default()
}

// ---------------------------------------------------------------- dispositivi (DB)

#[derive(Debug, Clone, serde::Serialize)]
pub struct Device {
    pub id: i64,
    pub nome: String,
    pub creato_il: i64,
    pub visto_il: Option<i64>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn devices(c: &Connection) -> rusqlite::Result<Vec<Device>> {
    c.prepare("SELECT id, nome, creato_il, visto_il FROM dispositivo ORDER BY creato_il")?
        .query_map([], |r| Ok(Device { id: r.get(0)?, nome: r.get(1)?, creato_il: r.get(2)?, visto_il: r.get(3)? }))?
        .collect()
}

pub fn revoke(c: &Connection, id: i64) -> rusqlite::Result<()> {
    c.execute("DELETE FROM dispositivo WHERE id = ?1", [id]).map(|_| ())
}

fn add_device(c: &Connection, nome: &str) -> rusqlite::Result<String> {
    let token = new_token();
    c.execute("INSERT INTO dispositivo (token, nome, creato_il) VALUES (?1, ?2, ?3)", params![token, nome, now_ms()])?;
    Ok(token)
}

/// Il token è valido: aggiorna `visto_il`.
fn check_token(c: &Connection, token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    let id: Option<i64> = c.query_row("SELECT id FROM dispositivo WHERE token = ?1", [token], |r| r.get(0)).optional().ok().flatten();
    if let Some(id) = id {
        let _ = c.execute("UPDATE dispositivo SET visto_il = ?2 WHERE id = ?1", params![id, now_ms()]);
        true
    } else {
        false
    }
}

// ---------------------------------------------------------------- HTTP

const PAGE: &str = include_str!("remote/index.html");
const FONT_TITLE: &[u8] = include_bytes!("../../node_modules/@fontsource/big-shoulders-display/files/big-shoulders-display-latin-700-normal.woff2");
const FONT_TEXT: &[u8] = include_bytes!("../../node_modules/@fontsource/texturina/files/texturina-latin-400-normal.woff2");
const FONT_TEXT_500: &[u8] = include_bytes!("../../node_modules/@fontsource/texturina/files/texturina-latin-500-normal.woff2");
const FONT_GOTICO: &[u8] = include_bytes!("../../node_modules/@fontsource/grenze-gotisch/files/grenze-gotisch-latin-800-normal.woff2");
const FONT_NOME: &[u8] = include_bytes!("../../node_modules/@fontsource/new-rocker/files/new-rocker-latin-400-normal.woff2");
const FONT_DATA: &[u8] = include_bytes!("../../node_modules/@fontsource/big-shoulders-text/files/big-shoulders-text-latin-600-normal.woff2");
/// Motore di riconoscimento vocale (vosk-browser 0.0.8, Apache 2.0): Kaldi in WASM, in un worker.
const VOSK_JS: &[u8] = include_bytes!("../../node_modules/vosk-browser/dist/vosk.js");
const ICON_192: &[u8] = include_bytes!("../icons/pwa-192.png");
const ICON_512: &[u8] = include_bytes!("../icons/pwa-512.png");
const ICON_MASK: &[u8] = include_bytes!("../icons/pwa-maskable-512.png");
const ICON_APPLE: &[u8] = include_bytes!("../icons/pwa-apple-180.png");
const MANIFEST: &str = r##"{
  "name": "Thak Library · Telecomando",
  "short_name": "Thak",
  "description": "Telecomando di Thak Library: carica plugin e preset in REAPER dal telefono, anche a voce.",
  "lang": "it",
  "start_url": "/",
  "scope": "/",
  "display": "standalone",
  "orientation": "portrait",
  "background_color": "#080506",
  "theme_color": "#080506",
  "icons": [
    { "src": "/icone/192.png", "sizes": "192x192", "type": "image/png" },
    { "src": "/icone/512.png", "sizes": "512x512", "type": "image/png" },
    { "src": "/icone/maskable-512.png", "sizes": "512x512", "type": "image/png", "purpose": "maskable" }
  ]
}"##;
/// Service worker: rende l'app installabile e, se il PC non risponde, mostra cosa fare invece
/// della pagina d'errore del browser. Niente cache: senza il PC il telecomando non serve.
const SW_JS: &str = r#"self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));
const OFFLINE = '<!doctype html><html lang="it"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Thak</title>' +
  '<body style="margin:0;min-height:100vh;display:grid;place-content:center;gap:12px;padding:24px;background:#080506;color:#F0E6DC;font:15px/1.5 Georgia,serif;text-align:center">' +
  '<b style="font-size:18px">Thak Library non risponde</b><span style="color:#AB958C">Accendi il PC e apri Thak Library; il telefono deve essere nella rete dell’hotspot del PC.</span>' +
  '<button onclick="location.reload()" style="margin-top:8px;height:44px;border:0;background:linear-gradient(180deg,#ff3b4d,#d0102a 42%,#8c0818 58%,#5a0510);color:#fff6f0;font:700 15px system-ui;letter-spacing:.08em;text-transform:uppercase">Riprova</button></body></html>';
self.addEventListener("fetch", (e) => {
  if (e.request.mode !== "navigate") return;
  e.respondWith(fetch(e.request).catch(() => new Response(OFFLINE, { headers: { "Content-Type": "text/html; charset=utf-8" } })));
});
"#;

type S = State<Arc<Shared>>;

fn err(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(json!({ "ok": false, "error": msg.into() }))).into_response()
}

fn token_of(h: &HeaderMap, q: Option<&str>) -> String {
    h.get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::to_string)
        .or_else(|| q.map(str::to_string))
        .unwrap_or_default()
}

fn authorized(s: &Shared, h: &HeaderMap, q: Option<&str>) -> bool {
    check_token(&s.db.lock().unwrap(), &token_of(h, q))
}

async fn page() -> impl IntoResponse {
    ([(header::CACHE_CONTROL, "no-cache")], Html(PAGE))
}

async fn font(Path(name): Path<String>) -> Response {
    let data = match name.as_str() {
        "title.woff2" => FONT_TITLE,
        "text.woff2" => FONT_TEXT,
        "text-500.woff2" => FONT_TEXT_500,
        "data.woff2" => FONT_DATA,
        "gotico.woff2" => FONT_GOTICO,
        "nome.woff2" => FONT_NOME,
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    ([(header::CONTENT_TYPE, "font/woff2"), (header::CACHE_CONTROL, "max-age=86400")], data).into_response()
}

async fn manifest() -> Response {
    ([(header::CONTENT_TYPE, "application/manifest+json"), (header::CACHE_CONTROL, "no-cache")], MANIFEST).into_response()
}

async fn sw() -> Response {
    ([(header::CONTENT_TYPE, "text/javascript"), (header::CACHE_CONTROL, "no-cache")], SW_JS).into_response()
}

async fn icona(Path(name): Path<String>) -> Response {
    let data = match name.as_str() {
        "192.png" => ICON_192,
        "512.png" => ICON_512,
        "maskable-512.png" => ICON_MASK,
        "apple-180.png" => ICON_APPLE,
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "max-age=86400")], data).into_response()
}

async fn certificato(State(s): S) -> Response {
    match ca_der(&s.db) {
        Some(der) => (
            [
                (header::CONTENT_TYPE, "application/x-x509-ca-cert"),
                (header::CONTENT_DISPOSITION, "attachment; filename=\"thak-library-ca.crt\""),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            der,
        )
            .into_response(),
        None => err(StatusCode::NOT_FOUND, "certificato non ancora creato"),
    }
}

async fn voce_js() -> Response {
    ([(header::CONTENT_TYPE, "text/javascript"), (header::CACHE_CONTROL, "max-age=86400")], VOSK_JS).into_response()
}

async fn voce_file(s: Arc<Shared>, nome: &'static str, tipo: &'static str) -> Response {
    let data = tokio::task::spawn_blocking(move || (s.api.voice_file)(nome).and_then(|p| std::fs::read(p).ok())).await.ok().flatten();
    match data {
        Some(b) => ([(header::CONTENT_TYPE, tipo), (header::CACHE_CONTROL, "max-age=604800")], b).into_response(),
        None => err(StatusCode::NOT_FOUND, "file vocale assente: node tools/modello-voce.mjs"),
    }
}

async fn voce_modello(State(s): S) -> Response {
    voce_file(s, "modello-it.tar.gz", "application/gzip").await
}

async fn voce_parole(State(s): S) -> Response {
    voce_file(s, "parole.txt", "text/plain; charset=utf-8").await
}

#[derive(serde::Deserialize)]
struct PairReq {
    code: String,
    nome: Option<String>,
}

async fn pair(State(s): S, Json(r): Json<PairReq>) -> Response {
    let ok = {
        let mut code = s.code.lock().unwrap();
        if r.code.trim() == code.0 {
            code.1 = 0;
            true
        } else {
            code.1 += 1;
            if code.1 >= MAX_FAILS {
                // troppi tentativi: codice nuovo, da rileggere nell'app
                *code = (new_code(), 0);
            }
            false
        }
    };
    if !ok {
        return err(StatusCode::FORBIDDEN, "codice sbagliato: leggilo nella finestra TELECOMANDO dell'app");
    }
    let nome = r.nome.unwrap_or_default().trim().chars().take(60).collect::<String>();
    let nome = if nome.is_empty() { "dispositivo".to_string() } else { nome };
    match add_device(&s.db.lock().unwrap(), &nome) {
        Ok(token) => Json(json!({ "ok": true, "token": token })).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(serde::Deserialize)]
struct TokenQ {
    t: Option<String>,
}

async fn status(State(s): S, h: HeaderMap) -> Response {
    if !authorized(&s, &h, None) {
        return err(StatusCode::UNAUTHORIZED, "dispositivo non abbinato");
    }
    Json((s.api.status)()).into_response()
}

async fn library(State(s): S, h: HeaderMap) -> Response {
    if !authorized(&s, &h, None) {
        return err(StatusCode::UNAUTHORIZED, "dispositivo non abbinato");
    }
    match (s.api.library)() {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

async fn image(State(s): S, h: HeaderMap, Path(id): Path<i64>, Query(q): Query<TokenQ>) -> Response {
    if !authorized(&s, &h, q.t.as_deref()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match (s.api.image)(id).and_then(|p| std::fs::read(p).ok()) {
        Some(b) => ([(header::CONTENT_TYPE, "image/webp"), (header::CACHE_CONTROL, "max-age=3600")], b).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(serde::Deserialize)]
struct LoadReq {
    tipo: String,
    id: i64,
    track_guid: Option<String>,
}

async fn load(State(s): S, h: HeaderMap, Json(r): Json<LoadReq>) -> Response {
    if !authorized(&s, &h, None) {
        return err(StatusCode::UNAUTHORIZED, "dispositivo non abbinato");
    }
    let s2 = s.clone();
    let res = tokio::task::spawn_blocking(move || (s2.api.load)(&r.tipo, r.id, r.track_guid.as_deref())).await;
    match res {
        Ok(Ok(v)) => Json(json!({ "ok": true, "data": v })).into_response(),
        Ok(Err(e)) => err(StatusCode::BAD_GATEWAY, e),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(serde::Deserialize)]
struct ProjectQ {
    rev: Option<String>,
}

/// Esito di una chiamata bloccante al ponte, come risposta HTTP.
async fn blocking(f: impl FnOnce() -> Result<Value, String> + Send + 'static) -> Response {
    match tokio::task::spawn_blocking(f).await {
        Ok(Ok(v)) => Json(json!({ "ok": true, "data": v })).into_response(),
        Ok(Err(e)) => err(StatusCode::BAD_GATEWAY, e),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn project(State(s): S, h: HeaderMap, Query(q): Query<ProjectQ>) -> Response {
    if !authorized(&s, &h, None) {
        return err(StatusCode::UNAUTHORIZED, "dispositivo non abbinato");
    }
    blocking(move || (s.api.project)(q.rev)).await
}

#[derive(serde::Deserialize)]
struct SelectReq {
    track_guid: String,
}

async fn select(State(s): S, h: HeaderMap, Json(r): Json<SelectReq>) -> Response {
    if !authorized(&s, &h, None) {
        return err(StatusCode::UNAUTHORIZED, "dispositivo non abbinato");
    }
    blocking(move || (s.api.select)(&r.track_guid)).await
}

#[derive(serde::Deserialize)]
struct FxReq {
    track_guid: String,
    fx_guid: String,
    action: String,
}

/// Azioni ammesse dal telefono: le stesse del ponte, niente di più.
const FX_ACTIONS: &[&str] = &["open", "close", "toggle", "bypass", "enable", "toggle_bypass", "preset_next", "preset_prev", "remove"];

async fn fx(State(s): S, h: HeaderMap, Json(r): Json<FxReq>) -> Response {
    if !authorized(&s, &h, None) {
        return err(StatusCode::UNAUTHORIZED, "dispositivo non abbinato");
    }
    if !FX_ACTIONS.contains(&r.action.as_str()) {
        return err(StatusCode::BAD_REQUEST, format!("azione sconosciuta: {}", r.action));
    }
    blocking(move || (s.api.fx)(&r.track_guid, &r.fx_guid, &r.action)).await
}

#[derive(serde::Deserialize)]
struct ChainReq {
    track_guid: String,
    #[serde(default)]
    close: bool,
}

async fn chain(State(s): S, h: HeaderMap, Json(r): Json<ChainReq>) -> Response {
    if !authorized(&s, &h, None) {
        return err(StatusCode::UNAUTHORIZED, "dispositivo non abbinato");
    }
    blocking(move || (s.api.chain)(&r.track_guid, r.close)).await
}

#[derive(serde::Deserialize)]
struct TrackReq {
    #[serde(default)]
    track_guid: String,
    action: String,
}

/// Muto e solo: le stesse azioni del ponte, niente di più.
const TRACK_ACTIONS: &[&str] = &["mute", "unmute", "toggle_mute", "solo", "unsolo", "toggle_solo", "unmute_all", "unsolo_all"];

async fn track(State(s): S, h: HeaderMap, Json(r): Json<TrackReq>) -> Response {
    if !authorized(&s, &h, None) {
        return err(StatusCode::UNAUTHORIZED, "dispositivo non abbinato");
    }
    if !TRACK_ACTIONS.contains(&r.action.as_str()) {
        return err(StatusCode::BAD_REQUEST, format!("azione sconosciuta: {}", r.action));
    }
    blocking(move || (s.api.track)(&r.track_guid, &r.action)).await
}

// ---------------------------------------------------------------- banco live

async fn live(State(s): S, h: HeaderMap) -> Response {
    if !authorized(&s, &h, None) {
        return err(StatusCode::UNAUTHORIZED, "dispositivo non abbinato");
    }
    blocking(move || (s.api.live)()).await
}

#[derive(serde::Deserialize)]
struct LiveReq {
    pos: Option<i64>,
    #[serde(default)]
    passo: i64,
}

async fn live_go(State(s): S, h: HeaderMap, Json(r): Json<LiveReq>) -> Response {
    if !authorized(&s, &h, None) {
        return err(StatusCode::UNAUTHORIZED, "dispositivo non abbinato");
    }
    if r.pos.is_none() && r.passo != 1 && r.passo != -1 {
        return err(StatusCode::BAD_REQUEST, "serve una posizione o un passo (+1 o -1)");
    }
    blocking(move || (s.api.live_go)(r.pos, r.passo)).await
}

// ---------------------------------------------------------------- voce sul PC (Whisper)

/// File dei modelli sul PC: Whisper e il rilevatore di voce.
fn modelli_pc(s: &Shared) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    Some(((s.api.voice_file)("whisper.bin")?, (s.api.voice_file)("vad.bin")?))
}

fn motore(s: &Shared) -> Result<Arc<crate::voce::Motore>, String> {
    let mut m = s.motore.lock().unwrap();
    if let Some(m) = m.as_ref() {
        return Ok(m.clone());
    }
    let (w, v) = modelli_pc(s).ok_or("modelli vocali assenti: node tools/modello-whisper.mjs")?;
    let nuovo = Arc::new(crate::voce::Motore::carica(&w, &v)?);
    *m = Some(nuovo.clone());
    Ok(nuovo)
}

/// `{pc}`: il riconoscimento sul PC è disponibile (altrimenti il telefono usa Vosk).
async fn voce_info(State(s): S, h: HeaderMap) -> Response {
    if !authorized(&s, &h, None) {
        return err(StatusCode::UNAUTHORIZED, "dispositivo non abbinato");
    }
    Json(json!({ "pc": modelli_pc(&s).is_some() })).into_response()
}

/// WebSocket dell'audio: il telefono manda PCM a 16 bit, 16 kHz, mono; riceve JSON `pronto`,
/// `parziale`/`finale` `{testo}`, `errore`. Il token va nel parametro `t` (il browser non può
/// mettere intestazioni su un WebSocket).
async fn voce_ws(State(s): S, h: HeaderMap, Query(q): Query<TokenQ>, ws: axum::extract::ws::WebSocketUpgrade) -> Response {
    if !authorized(&s, &h, q.t.as_deref()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    ws.on_upgrade(move |sock| voce_sessione(s, sock))
}

async fn voce_sessione(s: Arc<Shared>, mut sock: axum::extract::ws::WebSocket) {
    use axum::extract::ws::Message;
    let invia = |v: Value| Message::Text(v.to_string().into());
    let s2 = s.clone();
    let m = match tokio::task::spawn_blocking(move || motore(&s2)).await {
        Ok(Ok(m)) => m,
        Ok(Err(e)) => {
            let _ = sock.send(invia(json!({ "tipo": "errore", "errore": e }))).await;
            return;
        }
        Err(e) => {
            let _ = sock.send(invia(json!({ "tipo": "errore", "errore": e.to_string() }))).await;
            return;
        }
    };
    let s3 = s.clone();
    let prompt = tokio::task::spawn_blocking(move || (s3.api.library)().map(|l| crate::voce::prompt(&l)).unwrap_or_default()).await.unwrap_or_default();
    if sock.send(invia(json!({ "tipo": "pronto" }))).await.is_err() {
        return;
    }
    let (in_tx, in_rx) = std::sync::mpsc::channel::<Vec<f32>>();
    let (out_tx, mut out_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    std::thread::spawn(move || crate::voce::lavora(m, prompt, in_rx, out_tx));
    loop {
        tokio::select! {
            msg = sock.recv() => match msg {
                Some(Ok(Message::Binary(b))) => { if in_tx.send(crate::voce::da_i16(&b)).is_err() { break; } }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                _ => {}
            },
            out = out_rx.recv() => match out {
                Some(t) => { if sock.send(Message::Text(t.into())).await.is_err() { break; } }
                None => break,
            },
        }
    }
    // chiudere `in_tx` ferma il thread della sessione
}

fn router(shared: Arc<Shared>) -> Router {
    Router::new()
        .route("/", get(page))
        .route("/fonts/{name}", get(font))
        .route("/voce/vosk.js", get(voce_js))
        .route("/manifest.webmanifest", get(manifest))
        .route("/sw.js", get(sw))
        .route("/icone/{name}", get(icona))
        .route("/certificato.crt", get(certificato))
        .route("/voce/modello.tar.gz", get(voce_modello))
        .route("/voce/parole.txt", get(voce_parole))
        .route("/api/pair", post(pair))
        .route("/api/status", get(status))
        .route("/api/library", get(library))
        .route("/api/img/{id}", get(image))
        .route("/api/load", post(load))
        .route("/api/project", get(project))
        .route("/api/select", post(select))
        .route("/api/fx", post(fx))
        .route("/api/chain", post(chain))
        .route("/api/track", post(track))
        .route("/api/live", get(live).post(live_go))
        .route("/api/voce", get(voce_info))
        .route("/voce/ws", get(voce_ws))
        .with_state(shared)
}

/// Accende il server su tutte le interfacce: HTTP alla porta data, HTTPS alla successiva. Gli
/// errori di bind (porta occupata) tornano subito. Va chiamata dentro il runtime di Tauri.
pub fn start(port: u16, db: Arc<Mutex<Connection>>, api: Api) -> Result<Running, String> {
    let https_port = port.checked_add(1).ok_or("porta troppo alta")?;
    let std_l = std::net::TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("porta {port} non disponibile: {e}"))?;
    std_l.set_nonblocking(true).map_err(|e| e.to_string())?;
    let tls_l = std::net::TcpListener::bind(("0.0.0.0", https_port)).map_err(|e| format!("porta {https_port} (HTTPS) non disponibile: {e}"))?;
    tls_l.set_nonblocking(true).map_err(|e| e.to_string())?;
    let host = lan_ip().map(|ip| ip.to_string()).unwrap_or_else(|| "127.0.0.1".into());
    let (cert, key) = tls_pem(&db, &host)?;
    let shared = Arc::new(Shared { db, api, code: Mutex::new((new_code(), 0)), motore: Mutex::new(None) });
    let app = router(shared.clone());
    let tls_app = app.clone();
    let tls = axum_server::Handle::new();
    let tls2 = tls.clone();
    tauri::async_runtime::spawn(async move {
        let _ = rustls::crypto::ring::default_provider().install_default();
        match axum_server::tls_rustls::RustlsConfig::from_pem(cert.into_bytes(), key.into_bytes()).await {
            Ok(cfg) => {
                let _ = axum_server::from_tcp_rustls(tls_l, cfg).handle(tls2).serve(tls_app.into_make_service()).await;
            }
            Err(e) => eprintln!("telecomando HTTPS: {e}"),
        }
    });
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    tauri::async_runtime::spawn(async move {
        match tokio::net::TcpListener::from_std(std_l) {
            Ok(l) => {
                let _ = axum::serve(l, app).with_graceful_shutdown(async { let _ = rx.await; }).await;
            }
            Err(e) => eprintln!("telecomando: {e}"),
        }
    });
    Ok(Running { port, https_port, url: format!("https://{host}:{https_port}/"), shared, stop: Some(tx), tls: Some(tls) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    fn http(port: u16, req: &str) -> (u16, String) {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut raw = Vec::new();
        s.read_to_end(&mut raw).unwrap();
        let out = String::from_utf8_lossy(&raw).into_owned(); // icone e certificato sono binari
        let code = out.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        let body = out.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
        (code, body)
    }

    fn post(port: u16, path: &str, body: &str, token: Option<&str>) -> (u16, String) {
        let auth = token.map(|t| format!("Authorization: Bearer {t}\r\n")).unwrap_or_default();
        http(port, &format!("POST {path} HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\n{auth}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()))
    }

    fn get_(port: u16, path: &str, token: Option<&str>) -> (u16, String) {
        let auth = token.map(|t| format!("Authorization: Bearer {t}\r\n")).unwrap_or_default();
        http(port, &format!("GET {path} HTTP/1.1\r\nHost: x\r\n{auth}Connection: close\r\n\r\n"))
    }

    #[test]
    fn abbinamento_token_e_caricamento() {
        let mut c = Connection::open_in_memory().unwrap();
        crate::index::db::migrate(&mut c).unwrap();
        let db = Arc::new(Mutex::new(c));
        let loads = Arc::new(Mutex::new(Vec::<(String, i64, Option<String>)>::new()));
        let fxs = Arc::new(Mutex::new(Vec::<String>::new()));
        let f2 = fxs.clone();
        let l2 = loads.clone();
        let api = Api {
            library: Box::new(|| Ok(json!({ "plugin": [{ "id": 1, "nome": "ReaEQ" }] }))),
            status: Box::new(|| json!({ "reaper": true })),
            image: Box::new(|_| None),
            load: Box::new(move |t, id, tr| {
                l2.lock().unwrap().push((t.to_string(), id, tr.map(String::from)));
                Ok(json!({ "track_name": "Basso" }))
            }),
            project: Box::new(|rev| {
                Ok(if rev.as_deref() == Some("7") { json!({ "unchanged": true, "rev": "7" }) } else { json!({ "rev": "7", "tracks": [{ "n": 1, "name": "Basso" }] }) })
            }),
            select: Box::new(|g| if g == "{T1}" { Ok(json!({ "track_name": "Basso" })) } else { Err(format!("traccia non trovata: {g}")) }),
            fx: Box::new(move |t, f, a| {
                f2.lock().unwrap().push(format!("{t} {f} {a}"));
                Ok(json!({ "enabled": false }))
            }),
            chain: Box::new(|t, close| Ok(json!({ "track": t, "close": close }))),
            track: Box::new(|t, a| Ok(json!({ "track": t, "action": a, "mute": a == "mute" }))),
            live: Box::new(|| Ok(json!({ "voci": [{ "pos": 1, "nome": "Pulito" }], "stato": { "attivo": null } }))),
            live_go: Box::new(|pos, passo| Ok(json!({ "esito": format!("{pos:?} {passo}") }))),
            voice_file: Box::new(|_| None),
        };
        let port = 47531;
        let rt = tokio::runtime::Runtime::new().unwrap();
        let _g = rt.enter();
        tauri::async_runtime::set(rt.handle().clone());
        let run = start(port, db.clone(), api).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));

        let (code, body) = get_(port, "/", None);
        assert_eq!(code, 200);
        assert!(body.contains("THAK"), "la pagina si serve senza token");
        assert_eq!(get_(port, "/voce/vosk.js", None).0, 200, "motore vocale pubblico");
        assert_eq!(get_(port, "/voce/modello.tar.gz", None).0, 404, "modello assente: 404 con la spiegazione");
        assert_eq!(get_(port, "/voce/parole.txt", None).0, 404);
        assert!(run.url.starts_with("https://") && run.url.ends_with(&format!(":{}/", port + 1)));
        assert!(std::net::TcpStream::connect(("127.0.0.1", port + 1)).is_ok(), "HTTPS in ascolto sulla porta + 1");
        // il certificato resta nel DB: stesso indirizzo, stesso certificato
        let a = tls_pem(&db, "10.0.0.9").unwrap();
        assert_eq!(tls_pem(&db, "10.0.0.9").unwrap(), a);
        let ca = ca_der(&db).unwrap();
        assert_ne!(tls_pem(&db, "10.0.0.8").unwrap().0, a.0, "indirizzo nuovo, certificato nuovo");
        assert_eq!(ca_der(&db).unwrap(), ca, "l'autorità non cambia: il telefono la installa una volta");
        assert_eq!(a.0.matches("BEGIN CERTIFICATE").count(), 2, "catena: telecomando + autorità");
        // app installabile: manifest, service worker, icone e certificato sono pubblici
        let (code, body) = get_(port, "/manifest.webmanifest", None);
        assert!(code == 200 && body.contains("\"display\": \"standalone\""));
        assert_eq!(get_(port, "/sw.js", None).0, 200);
        assert_eq!(get_(port, "/icone/512.png", None).0, 200);
        assert_eq!(get_(port, "/icone/x.png", None).0, 404);
        let (code, body) = get_(port, "/certificato.crt", None);
        assert!(code == 200 && !body.is_empty(), "{code}");
        assert_eq!(get_(port, "/api/library", None).0, 401, "senza token no");
        assert_eq!(get_(port, "/api/library", Some("falso")).0, 401);
        assert_eq!(post(port, "/api/pair", r#"{"code":"000000x"}"#, None).0, 403);

        let (code, body) = post(port, "/api/pair", &format!(r#"{{"code":"{}","nome":"telefono"}}"#, run.code()), None);
        assert_eq!(code, 200, "{body}");
        let token = serde_json::from_str::<Value>(&body).unwrap()["token"].as_str().unwrap().to_string();
        assert_eq!(token.len(), 48);

        let (code, body) = get_(port, "/api/library", Some(&token));
        assert_eq!((code, body.contains("ReaEQ")), (200, true));
        let (code, body) = post(port, "/api/load", r#"{"tipo":"plugin","id":1}"#, Some(&token));
        assert_eq!(code, 200, "{body}");
        let (code, body) = post(port, "/api/load", r#"{"tipo":"preset","id":2,"track_guid":"{T1}"}"#, Some(&token));
        assert_eq!(code, 200, "{body}");
        assert_eq!(loads.lock().unwrap().as_slice(), &[("plugin".to_string(), 1, None), ("preset".to_string(), 2, Some("{T1}".to_string()))]);
        // effetti: le azioni del ponte passano così come sono, le altre si rifiutano prima del ponte
        let (code, body) = post(port, "/api/fx", r#"{"track_guid":"{T1}","fx_guid":"{F1}","action":"toggle_bypass"}"#, Some(&token));
        assert!(code == 200 && body.contains("enabled"), "{body}");
        assert_eq!(post(port, "/api/fx", r#"{"track_guid":"{T1}","fx_guid":"{F1}","action":"rm -rf"}"#, Some(&token)).0, 400);
        assert_eq!(post(port, "/api/fx", r#"{"track_guid":"{T1}","fx_guid":"{F1}","action":"open"}"#, None).0, 401);
        assert_eq!(fxs.lock().unwrap().as_slice(), &["{T1} {F1} toggle_bypass".to_string()]);
        let (code, body) = post(port, "/api/chain", r#"{"track_guid":"{T1}"}"#, Some(&token));
        assert!(code == 200 && body.contains(r#""close":false"#), "{body}");
        // muto e solo: azioni del ponte sì, il resto no; senza token no
        let (code, body) = post(port, "/api/track", r#"{"track_guid":"{T1}","action":"mute"}"#, Some(&token));
        assert!(code == 200 && body.contains(r#""mute":true"#), "{body}");
        assert_eq!(post(port, "/api/track", r#"{"action":"unsolo_all"}"#, Some(&token)).0, 200);
        assert_eq!(post(port, "/api/track", r#"{"track_guid":"{T1}","action":"delete"}"#, Some(&token)).0, 400);
        assert_eq!(post(port, "/api/track", r#"{"track_guid":"{T1}","action":"mute"}"#, None).0, 401);
        // progetto: istantanea, "invariato" con la stessa revisione, selezione per GUID
        assert_eq!(get_(port, "/api/project", None).0, 401);
        let (code, body) = get_(port, "/api/project", Some(&token));
        assert!(code == 200 && body.contains("Basso"), "{body}");
        let (code, body) = get_(port, "/api/project?rev=7", Some(&token));
        assert!(code == 200 && body.contains("unchanged"), "{body}");
        assert_eq!(post(port, "/api/select", r#"{"track_guid":"{T1}"}"#, None).0, 401);
        assert_eq!(post(port, "/api/select", r#"{"track_guid":"{T1}"}"#, Some(&token)).0, 200);
        let (code, body) = post(port, "/api/select", r#"{"track_guid":"{T9}"}"#, Some(&token));
        assert!(code == 502 && body.contains("non trovata"), "{body}");
        assert_eq!(get_(port, &format!("/api/img/1?t={token}"), None).0, 404, "token nel parametro: autorizzato, immagine assente");
        // voce sul PC: modelli assenti → il telefono userà Vosk; il WebSocket vuole il token
        assert_eq!(get_(port, "/api/voce", Some(&token)), (200, r#"{"pc":false}"#.to_string()));
        assert_eq!(get_(port, "/api/live", None).0, 401);
        let (code, body) = get_(port, "/api/live", Some(&token));
        assert!(code == 200 && body.contains("Pulito"), "{code} {body}");
        let (code, body) = post(port, "/api/live", r#"{"pos":3}"#, Some(&token));
        assert!(code == 200 && body.contains("Some(3) 0"), "{code} {body}");
        assert_eq!(post(port, "/api/live", r#"{"passo":1}"#, Some(&token)).0, 200);
        assert_eq!(post(port, "/api/live", r#"{"passo":5}"#, Some(&token)).0, 400);
        assert_eq!(post(port, "/api/live", r#"{"pos":1}"#, None).0, 401);
        assert_eq!(get_(port, "/api/voce", None).0, 401);
        // solo la riga di stato: dopo un rifiuto la connessione può restare aperta
        let ws = |t: &str| {
            let mut c = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            c.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
            c.write_all(format!("GET /voce/ws{t} HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n").as_bytes()).unwrap();
            let mut b = [0u8; 64];
            let n = c.read(&mut b).unwrap();
            String::from_utf8_lossy(&b[..n]).split_whitespace().nth(1).and_then(|x| x.parse::<u16>().ok()).unwrap_or(0)
        };
        assert_eq!(ws(""), 401);
        assert_eq!(ws("?t=falso"), 401);

        // il token resta nel DB; revocato, non vale più
        let devs = devices(&db.lock().unwrap()).unwrap();
        assert_eq!((devs.len(), devs[0].nome.as_str(), devs[0].visto_il.is_some()), (1, "telefono", true));
        revoke(&db.lock().unwrap(), devs[0].id).unwrap();
        assert_eq!(get_(port, "/api/library", Some(&token)).0, 401);

        // 5 codici sbagliati: il codice cambia
        let before = run.code();
        for _ in 0..MAX_FAILS {
            post(port, "/api/pair", r#"{"code":"x"}"#, None);
        }
        assert_ne!(run.code(), before);
        run.stop();
    }

    #[test]
    fn codici_e_qr() {
        let c = new_code();
        assert_eq!((c.len(), c.chars().all(|x| x.is_ascii_digit())), (6, true));
        assert_ne!(new_token(), new_token());
        assert!(qr_svg("http://192.168.1.2:7531/#code=123456").starts_with("<?xml"));
    }
}
