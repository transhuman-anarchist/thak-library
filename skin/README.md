# Skin Thak per REAPER

Tema di REAPER nello stile di Thak Library (sangue e ferro) più script che colorano e
distanziano le tracce da soli. Derivato dal tema di default 7 di REAPER (LGPL, Cockos):
il tema **si genera**, non si modifica a mano.

Chi installa Thak Library riceve la skin dall'installer: l'app la copia in REAPER insieme al ponte
(`src-tauri/src/skin.rs`, vedi il README principale). I comandi qui sotto servono allo sviluppo.

## Comandi

```
python skin/tools/fonts.py          # una volta: .ttf dei font di Thak in skin/dist/fonts
python skin/tools/build_theme.py    # genera skin/dist/Thak.ReaperThemeZip e "Thak Live.ReaperThemeZip"
python skin/tools/install.py        # temi, script, font utente, blocco THAK-SKIN in __startup.lua
python skin/tools/install.py --senza-font --senza-avvio    # solo temi e script (dopo una modifica)
```

Dopo l'installazione: ricaricare il tema in REAPER (Options > Themes, o il pannello
"Thak Skin - impostazioni"). Le azioni nuove si registrano al riavvio di REAPER.

## Struttura

| Percorso | Contenuto |
|---|---|
| `palette.json` | token del design di Thak, rampa del ferro, tinte, palette delle tracce |
| `tools/build_theme.py` | ricolora le 1437 immagini e i colori del tema di default, varianti Thak e Thak Live, font |
| `tools/draw_parts.py` | LED delle cartelle, patch WALTER al `rtconfig.txt`, layout dei segni Thak |
| `tools/draw_buttons.py` | pulsanti M/S/FX/registrazione, trasporto, targhetta del nome, manopole, fader del mixer |
| `tools/fonts.py` | `.woff` di @fontsource → `.ttf` installabili (REAPER usa solo font di Windows) |
| `tools/install.py` | installazione in `%APPDATA%\REAPER` |
| `tools/accesso.py` | a REAPER chiuso: voce «Thak Skin…» nel menu Extensions e tasti Alt+Maiusc+T / C |
| `tools/prove/` | progetto di prova, audio di prova, schermata senza rubare il primo piano, provini delle immagini |
| `scripts/thak_skin_core.lua` | motore: colori per cartella e per nome, separatori, altezze, segni Thak |
| `scripts/thak_skin_tracks.lua` | tracce nuove al posto giusto (ricalcola le chiusure delle cartelle) |
| `scripts/thak_skin_ui.lua` | pezzi comuni delle finestre: stile, font, pulsanti, campo di testo, Tab e fuoco |
| `scripts/Thak Skin - *.lua` | azioni di REAPER (vedi sotto) |
| `scripts/thak_skin_startup.lua` | all'avvio registra le azioni e riaccende il motore |
| `scripts/thak_skin_lang.lua` | lingua dei testi (italiano o inglese), vedi «Lingua» |
| `dist/` | generato, ignorato da git |

## Azioni in REAPER

| Azione | Tasto |
|---|---|
| Thak Skin - nuova traccia isolata | Alt+Maiusc+N |
| Thak Skin - nuova traccia nella cartella | Alt+Maiusc+D |
| Thak Skin - nuova cartella | Alt+Maiusc+F |
| Thak Skin - automatico (on-off) | — (acceso all'avvio) |
| Thak Skin - applica ora / togli tutto | — (annullabili con Ctrl+Z) |
| Thak Skin - impostazioni | — (pannello in stile Thak) |
| Thak Skin - apri Thak sulla traccia | — (apre la casella di Thak, iterazione 15) |
| Thak Skin - menu | Alt+Maiusc+T, e Extensions › Thak Skin… (menu con tutti i comandi) |
| Thak Skin - colori delle tracce | Alt+Maiusc+C (anche «colore dal nome», che apre questa finestra) |
| Thak Skin - rinomina | Alt+Maiusc+R, doppio clic sul nome della traccia, menu Thak Skin |
| Thak Skin - menu (pulsante) | pulsante «T» in fondo alla barra principale, dopo il rasoio (vedi sotto) |
| Thak Skin - doppio clic sul pannello | doppio clic nel pannello delle tracce (sul nome: rinomina; altrove: seleziona gli item) |

**Colori delle tracce** (finestra, 03/12/2026). Una traccia prende il colore del primo gruppo che
trova nel suo nome (parola intera, anche al plurale o con un numero: `Kick 2`, `Guitars`). Nella
finestra ogni gruppo è una scheda: clic sul colore per sceglierne un altro della tavolozza Thak, sul
nome per rinominarlo, sulla × di una parola per toglierla, su «+ parola» per aggiungerne; «+ Nuovo
gruppo» ne crea uno, la × in alto a destra lo toglie, «Ripristina» torna alla palette. In cima c'è la
traccia selezionata: «Usa per questa traccia» le dà quel gruppo (vale per quel nome, senza i numeri
in fondo, in tutti i progetti, anche dentro le cartelle). Dati nell'ExtState `ThakSkin`: `nome_<id>`,
`colore_<id>`, `parole_<id>`, `nascosto_<id>`, `gruppi_extra`, `nomi_scelti`.

**Rinomina** (03/12/2026). Il campo bianco che REAPER apre sul nome è un controllo di Windows che
nessun tema può colorare: al suo posto una finestra Thak (colore e gruppo che il nome prenderà,
Invio conferma, Esc annulla, Tab passa alla traccia dopo). Il doppio clic sul nome la apre da solo;
si torna al campo di REAPER dal menu Thak Skin («Doppio clic sul nome: rinomina Thak»).

**Thak Live** (03/12/2026). Una skin per il palco, non lo studio ingrandito: niente routing, pan,
fase, automazione e modo di registrazione; monitor e ingresso sempre in vista; misuratori larghi con
i dB; mixer a 100 px con nomi grandi; timer grande; fondi delle tracce scuri.

**Pulsante sulla barra.** Finché la barra principale non è mai stata personalizzata, REAPER tiene i
suoi pulsanti dentro il programma e non si possono aggiungere da fuori senza perderli. Una volta sola:
tasto destro sulla barra › Customize toolbar… › Add… › «Thak Skin - menu» › Icon… › `thak_skin`.
Da lì `python skin/tools/accesso.py` (a REAPER chiuso) lo rimette in fondo se manca.

**Spacer.** Ogni traccia nuova fuori dalle cartelle ha il suo separatore sopra; le figlie restano
attaccate alla cartella; le tracce che c'erano già non cambiano.

## Lingua

Gli script e le finestre dei JSFX di Thak Show parlano italiano se REAPER è in italiano, inglese
negli altri casi. I nomi dei file, gli ExtState e i nomi che l'app cerca (la traccia «THAK SHOW», i
marker «Luci · 03 Nome», i nomi dei JSFX) restano gli stessi in ogni lingua.

- **Script Lua** — `thak_skin_lang.lua` legge il language pack di REAPER (`langpack` in
  `reaper.ini`): un nome che contiene «ital» o comincia con «it» vale italiano, il resto inglese.
  Per forzare la lingua: `reaper.SetExtState("ThakSkin", "lang", "it", true)` (oppure `"en"`);
  vuoto torna all'automatico.
- **JSFX** (`show/jsfx/thak_ui.jsfx-inc`, `tu_l("italiano", "english")`) — un JSFX non sa leggere
  la lingua di REAPER. La scrive `thak_skin_startup.lua` all'avvio (e «Thak Show - prepara»)
  in `gmem[30]` della memoria `ThakShow`: 2 italiano, 1 inglese. Senza (skin non installata), le
  finestre sono in inglese. Le descrizioni degli slider (nascoste) restano in italiano.

Le finestre di Thak Show, Luce, Canali, Colpo, Timecode e Uscita hanno la targhetta **BETA** in
ottone accanto al titolo (`tu_beta = 1`): lo show non è ancora stato provato con fari DMX veri.

## Provare

```
python skin/tools/prove/genera_wav.py
"C:\Program Files\REAPER (x64)\reaper.exe" skin\tools\prove\progetto_prova.lua
powershell -NoProfile -ExecutionPolicy Bypass -File skin\tools\prove\cattura.ps1 schermata.png
```

