# Thak Library

*English: [README.md](README.md)* · Sito: https://thaklibrary.netlify.app

App desktop per Windows che sta accanto a REAPER: indicizza i plugin e li carica sulla traccia selezionata. Funziona senza estensioni di REAPER.

## Stato

Libreria, caricamento, tasti e MIDI, preset di tono, modalità live, salute della libreria, più il telecomando a voce, Thak al posto della casella FX di REAPER e la skin Thak per REAPER (`skin/`), installata insieme all'app.

## Struttura

| Percorso | Contenuto |
|---|---|
| `bridge/bridge.lua` | Ponte in ReaScript Lua (ciclo `defer`, IPC su file) |
| `bridge/json.lua` | JSON in Lua puro, di rxi (MIT), incluso nello script |
| `src-tauri/` | Backend Rust (Tauri 2): client del ponte |
| `src/` | Frontend React + Vite + TypeScript + Zustand |
| `tools/` | Script Node di prova del ponte (`send`, `keys`, `bench`, `check-no-extensions`, accettazioni `accept-*`) e `prepara.ps1` |
| `skin/` | Skin Thak per REAPER: tema generato dal default 7, colori e spazi automatici, tracce nuove al posto giusto (vedi `skin/README.md`) |

## Preparare un PC per compilare

Una volta sola, da PowerShell nella cartella del progetto:

```
powershell -ExecutionPolicy Bypass -File tools\prepara.ps1
```

Installa con winget Visual Studio Build Tools (C++), Rust, Node.js, CMake, Ninja, LLVM e il Vulkan SDK
(quest'ultimo chiede i permessi di amministratore), poi `npm install` e i modelli vocali (Vosk ~50 MB,
Whisper + Silero ~575 MB, in `src-tauri\resources\voce\`, fuori da git). Con `-Scarica` salva anche gli
installer di ogni strumento in `strumenti\`: copiando la cartella del progetto si portano dietro, per un
PC senza internet (lì si lanciano a mano). Dopo, un terminale **nuovo** (il PATH è cambiato).

## Installazione e procedura guidata

`npm run installer` produce l'installer NSIS e lo copia in `installer\` (fuori da git): è il file da
condividere. Prima della build `npm run skin` (Python) genera temi e font della skin Thak: l'installer
li contiene con gli script (`skin/dist`, `skin/scripts`) e l'app installa la skin insieme al ponte
(`src-tauri/src/skin.rs`): temi, script, font, icona della barra e avvio subito; tasti, voce di menu
e pulsante sulla barra la prima volta che trova REAPER chiuso. A ogni avvio rimette i file della sua
versione. Aperta da REAPER (`--da-reaper`) la finestra resta dietro, senza rubare il fuoco. Contiene anche i modelli vocali, quindi pesa ~610 MB; il runtime C/C++ è dentro
l'eseguibile (nessun "Visual C++ Redistributable" da installare) e Vulkan si usa solo se c'è (senza,
la voce la riconosce il telefono). `npm run tauri build` fa solo l'installer, in
`C:\Users\Public\tlb\release\bundle\nsis\`. Si installa per l'utente corrente, senza permessi di amministratore. Al primo avvio la
procedura guidata chiede:

1. la cartella risorse di REAPER (quella con `reaper.ini`; propone `%APPDATA%\REAPER`);
2. il consenso per l'avvio automatico: scrive il ponte in `Scripts\thak-library\` (con una copia di
   `__startup.lua` com'era prima) e un blocco `-- THAK-LIBRARY BEGIN` / `END` in `Scripts\__startup.lua`.
   Se REAPER è aperto, il ponte si ricarica subito dalla copia installata;
3. il primo collegamento, con un caricamento di prova di ReaEQ;
4. le opzioni: avvio con Windows (nella barra di sistema, senza finestra) e backup del DB.

Si riapre dall'indicatore `REAPER · …` in basso a sinistra o da Ctrl+K. Il ponte e `json.lua` sono
inclusi nell'eseguibile (`include_str!`).

**Disinstallazione:** il disinstallatore lancia `Thak Library.exe --cleanup`, che toglie il blocco da
`__startup.lua` (cancella il file se resta vuoto), `Scripts\thak-library\`, `thak-library-ipc\` e
l'avvio con Windows; la casella del disinstallatore cancella anche i dati dell'app.

**Backup:** uno automatico a settimana in `%APPDATA%\app.thak.library\backup\` (gli ultimi 4), più
"Backup adesso" ed "Esporta…" nella procedura guidata e in Ctrl+K.

## Avviare il ponte a mano (sviluppo)

1. Actions > Show action list > New action > Load ReaScript, poi scegli `bridge/bridge.lua`.
2. Esegui l'azione. La console di REAPER mostra `Thak Library: ponte avviato`.

La cartella di scambio è `%APPDATA%\REAPER\thak-library-ipc\` (`in\`, `out\`, `heartbeat`).

## Copertine

Pulsante **COPERTINE** nella barra in alto. La cattura apre in REAPER il progetto dedicato
`%APPDATA%\app.thak.library\thak-library-capture.RPP` (rifiuta di partire se è aperto un progetto dell'utente),
carica ogni plugin, ne fotografa la finestra con `PrintWindow` e salva un WebP in
`%APPDATA%\app.thak.library\copertine\`. Lo stato è nel DB: un lotto interrotto si riprende con "Cattura".
Un'immagine si può sostituire trascinandola sulla carta o con "Scegli immagine…" nel menu della carta.

Per pilotare l'interfaccia nelle prove (screenshot, clic) senza toccare il mouse:

```
set WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333
npm run tauri dev
```

poi il protocollo DevTools su `http://127.0.0.1:9333/json` (`Runtime.evaluate`, `Page.captureScreenshot`).

## Forme

Sidecar, Mini e Anello sono finestre dell'app nascoste finché non si preme il loro tasto (vista
Mappatura → seleziona un tasto → "Apri una forma"). Le voci dell'Anello si fissano dal menu delle
carte ("Anello · posizione"); senza posizioni fissate mostra i primi 8 preferiti.

## Telecomando e MIDI

Pulsante **TELECOMANDO** (snellito il 03/12/2026): aprirlo accende il telecomando e l'hotspot del
PC, anche ai prossimi avvii. Due QR affiancati: «1 · Entra nella rete» (l'hotspot del PC) e
«2 · Apri il telecomando», che lo abbina da solo; il secondo funziona solo dopo il primo. Con un telefono già abbinato
la finestra dice solo «Pronto». Porta, dispositivi (Revoca) e «Spegni telecomando e hotspot» stanno
sotto **Avanzate**. Sul telefono ci sono tre schede: **Effetti** e **Toni** come la casella di Thak in
REAPER (ricerca, categorie o strumenti, preferiti prima) e **Live** (i 16 preset del banco: un tocco
richiama la posizione, ◀ ▶ scorrono, come il MIDI). La voce resta; «Installa» sta nel menu ⋯. La
scheda Tracce e il pannello degli effetti non ci sono più: muto, solo e apri restano a voce.
Il dispositivo resta abbinato finché non lo revochi. Ingresso MIDI: "Assegna MIDI…" nel
menu di una carta, poi premi una nota, un pad o un controllo; il pannello MIDI della vista Mappatura
mostra porte, ultimo messaggio e mappature. `cargo run --example midi_ports ascolta` elenca le porte e
stampa i messaggi per 15 s.

**Controllo vocale del telecomando** (16/11/2026): il telecomando è servito anche in HTTPS sulla
porta + 1 (7532), con un certificato autofirmato salvato nel DB; il QR punta lì, perché il browser dà il
microfono solo a una pagina sicura (il telefono mostra un avviso la prima volta). Pulsante **Voce** nella
pagina: ascolto continuo con lo schermo acceso; "Thak, apri Valhalla Vintage Verb" carica la carta dal
nome più vicino, e se due nomi sono troppo simili non carica niente. Pressione lunga su una carta: **nome
vocale** facile da dire ("equalizzatore"). Il riconoscimento gira nel telefono, senza internet: Vosk
(`vosk-browser`) con il modello italiano piccolo, da scaricare una volta con
`node tools/modello-voce.mjs` (va in `src-tauri/resources/voce/`, fuori da git, ed entra nell'installer).
Il riconoscitore non è libero: ascolta solo una **grammatica** costruita dai nomi della libreria letti
all'italiana ("Pro-Q 4" → "pro cu quattro", sigle in maiuscolo anche lettera per lettera), con le parole
che il modello conosce (`parole.txt`, estratto dal modello) più "[unk]" per tutto il resto. I nomi senza
nessuna parola nota (es. "Decapitator") vogliono un nome vocale; la barra della voce dice quanti sono.

**Voce sul PC con Whisper** (19/11/2026): se il PC ha i modelli, il telefono non riconosce più nulla da
solo. Manda l'audio del microfono (16 kHz, 16 bit) sul WebSocket `/voce/ws` e il PC lo trascrive con
Whisper large-v3-turbo (whisper.cpp, MIT) sulla scheda video via Vulkan: circa 0,3 s per frase su una
RX 6750 XT, molto più robusto al rumore (`src-tauri/src/voce.rs`). Le frasi le divide il rilevatore di
voce Silero; a Whisper si suggeriscono i nomi della libreria (prima preset e preferiti). Senza modelli,
o se il PC non risponde, la pagina torna a Vosk. Modelli (~575 MB, fuori da git e dall'installer):
`node tools/modello-whisper.mjs`. La frase parte con **«vai»** o dopo 2 s di silenzio; **«reset»** o
«cancella» la butta. Prove senza telefono: `cargo run --example voce_prova -- <snr_db|-> file.wav`
(segmentatore e Whisper, anche con rumore) e `cargo run --example voce_ws -- file.wav` (server vero,
WebSocket, audio in tempo reale).

Per compilare servono CMake, Ninja, LLVM e il Vulkan SDK (li installa `tools\prepara.ps1`); i percorsi
sono in `src-tauri/.cargo/config.toml`. La cartella di compilazione è `C:\Users\Public\tlb`: whisper.cpp
crea percorsi profondi e `link.exe` non supera i 260 caratteri.

**Hotspot del PC** (19/11/2026): nella finestra TELECOMANDO, «Hotspot del PC › Accendi» accende
l'hotspot mobile di Windows, con il nome e la password impostati in Windows (Impostazioni › Rete e
Internet › Hotspot mobile). Il telefono entra nella rete con il primo QR e apre il telecomando con il
secondo, sempre all'indirizzo `https://192.168.137.1:7532/`. Serve dove non c'è un router e funziona
anche senza internet: Windows appoggia l'hotspot a una connessione qualsiasi, anche il cavo Ethernet
scollegato. Il Wi‑Fi del PC deve essere acceso. Il certificato del telecomando vale anche per quell'indirizzo; la prima
volta l'app installata sul telefono va aperta e abbinata di nuovo lì, perché per il browser è un
altro sito. `cargo run --example hotspot -- [stato|accendi|spegni]` lo prova da riga di comando.
Con **«Accendi l'hotspot all'avvio»** l'app lo accende da sola quando parte (quindi anche all'avvio
di Windows) e ogni 30 s lo riaccende se Windows l'ha spento, per esempio per il risparmio energetico
quando non ci sono telefoni collegati. Non lo riaccende se l'hai spento tu dal pulsante. Così basta
aprire l'app Thak sul telefono: il QR serve solo la prima volta.

**App sul telefono** (PWA): pulsante **Installa** nella pagina del telecomando, guida in due passi.
1) Il telefono installa una volta `/certificato.crt`, l'autorità di certificazione locale che l'app crea
e tiene nel DB (`telecomando_tls`): da lì l'HTTPS è fidato, niente avvisi, il permesso del microfono
resta. Il certificato del telecomando (800 giorni, limite Apple 825) si rifà da solo se cambia l'IP o sta
per scadere, sempre firmato dalla stessa autorità. 2) "Installa app" in Chrome o "Aggiungi alla schermata
Home" in Safari: icona, schermo intero; se il PC non risponde l'app lo dice invece dell'errore del browser.
L'app punta all'IP del PC: conviene fissarlo nel router.

## Console live (show)

Vista **Live**: un rack a catena **ingressi → scena → luci → uscite**; un clic su un modulo apre il suo pannello sotto. Le manopole di colpi e fari muovono i JSFX in REAPER. In alto, l'interruttore **Banco toni** porta al banco dei preset.

1. **REAPER → Prepara il progetto**: cartella THAK SHOW e traccia Uscita (Thak Uscita + ReaStream verso l'app).
2. Seleziona la traccia del rullante (o altro) e aggiungi **Thak Colpo**; regola salto, soglia e selettività nel suo grafico.
3. Aggiungi fari (**Thak Luce**, 13 profili) o canali liberi (**Thak Canali**): indirizzo DMX automatico. Le automazioni
   di REAPER muovono intensità e colori; ogni faro può reagire ai colpi, al battito o alle note MIDI.
4. **Scene**: livelli di immagini, video, colore o testo con reazioni ai colpi; un marker o una regione col nome della
   scena la attiva durante la riproduzione.
5. **Luci**: uscita Art-Net, sACN o Enttec USB Pro. **OSC**: destinazioni con messaggi `/thak/…` e regole proprie;
   OSC in entrata per scene, colpi, buio.
6. **Palco**: grafiche a schermo intero sul proiettore (Esc chiude, frecce cambiano scena).

## Modalità live e palette

Pulsante **LIVE**: banco di 16 preset di tono richiamati dal MIDI (nota o CC per posizione, "Note in
sequenza", Program Change, successivo/precedente). **SCHERMO LIVE** apre lo schermo intero (frecce o
PagSu/PagGiù per cambiare, Esc per uscire). Un doppio colpo entro 300 ms si ignora; il cambio sostituisce
la catena della traccia selezionata. **Ctrl+K** apre la palette: plugin, toni, azioni di REAPER, comandi.

## Take FX e varianti

Alt+clic su una carta (plugin o tono) carica sull'item selezionato, come take FX; il menu della carta
ha la stessa voce. "Varianti (preset)…" nel menu della carta crea varianti dello stesso plugin con un
preset diverso (preset di REAPER, di fabbrica, `.rpl` dei JSFX, `.vstpreset`). Ai tasti si può dare la
destinazione TRACCIA o ITEM (TAKE FX) nel pannello della vista Mappatura.

## Salute della libreria

Pulsante **SALUTE** nella barra in alto: duplicati tra formati e cartelle, spazio recuperabile, file che
REAPER non riesce a caricare, plugin usati e mancanti nei progetti delle cartelle indicate. Il controllo
parte da solo una volta al mese (20 s dopo l'avvio) o con "Controlla ora". Trascinando un `.RPP` sulla
vista si vedono i suoi plugin, con i mancanti in rosso. L'app non cancella mai file: MOSTRA apre la
cartella in Esplora risorse.

## Comandi

```
npm install
npm run tauri dev     # sviluppo
npm run typecheck     # tsc --noEmit
npm test              # vitest (frontend)
cargo test            # backend Rust (da src-tauri/)
npm run tauri build   # installer

node tools/send.mjs ping                      # comando singolo al ponte
node tools/send.mjs add_fx '{"fx":"ReaEQ"}'
node tools/keys.mjs                           # prova delle chiavi dei plugin
node tools/bench.mjs 50                       # latenza su 50 caricamenti
node tools/check-no-extensions.mjs            # il ponte non usa API di estensioni
node tools/info.mjs project_info              # stato del progetto in una riga JSON
node tools/send.mjs reload                    # ricarica bridge.lua (dalla 0.5.0), senza dialoghi di REAPER
powershell -File tools\reaper-dialog.ps1 -Title "ReaScript Error"   # legge (o preme -Button) un dialogo di REAPER
cargo run --example accept_iter5              # accettazione iterazione 5 (da src-tauri/)
cargo run --example health_dump -- <copia del DB> <cartella progetti>   # rapporto di salute in JSON

# accettazione dell'iterazione 4 (tasti sintetici con SendInput; prerequisiti in testa ai file)
powershell -ExecutionPolicy Bypass -File tools\accept-iter4.ps1
powershell -ExecutionPolicy Bypass -File tools\accept-iter4-text.ps1
```

Requisiti: Node 20+, Rust (rustup) e Visual Studio Build Tools con il carico di lavoro C++, WebView2 (già presente in Windows 11).
