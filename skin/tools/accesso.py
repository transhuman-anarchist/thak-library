"""Thak Skin — accesso rapido in REAPER (03/12/2026).

Aggiunge, a REAPER CHIUSO (REAPER riscrive questi file quando esce):
  - la voce "Thak Skin…" nel menu Extensions della barra dei menu (reaper-menu.ini, [Main extensions]),
    che apre il menu con tutti i comandi della skin ("Thak Skin - menu.lua");
  - i tasti Alt+Maiusc+T (menu), Alt+Maiusc+C (colore della traccia selezionata) e
    Alt+Maiusc+R (rinomina in stile Thak), se liberi;
  - il pulsante "Thak Skin" in fondo alla barra principale (dopo il rasoio), se REAPER ha già
    scritto la barra in reaper-menu.ini (vedi sotto).

Gli script devono essere già registrati fra le azioni (righe SCR di reaper-kb.ini): lo fa
thak_skin_startup.lua all'avvio di REAPER, o una volta "Thak Skin - impostazioni".
Prima di scrivere fa una copia: reaper-kb.ini.thak-skin.backup e reaper-menu.ini.thak-skin.backup.

Uso: python skin/tools/accesso.py
"""
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

RES = Path(os.environ["APPDATA"]) / "REAPER"
KB = RES / "reaper-kb.ini"
MENU = RES / "reaper-menu.ini"

# tasto: (flag, codice virtuale), come le righe KEY già scritte per Alt+Maiusc+N/D/F
TASTI = {
    "Thak Skin - menu.lua": ("Alt+Shift+T", 21, 84),
    "Thak Skin - colore dal nome.lua": ("Alt+Shift+C", 21, 67),
    "Thak Skin - rinomina.lua": ("Alt+Shift+R", 21, 82),
}


def reaper_aperto() -> bool:
    out = subprocess.run(["tasklist", "/FI", "IMAGENAME eq reaper.exe"], capture_output=True, text=True).stdout
    return "reaper.exe" in out.lower()


def leggi(p: Path) -> str:
    return p.read_text(encoding="utf-8", errors="replace") if p.exists() else ""


def scrivi(p: Path, testo: str) -> None:
    if p.exists():
        backup = p.with_name(p.name + ".thak-skin.backup")
        if not backup.exists():
            shutil.copyfile(p, backup)
    p.write_text(testo, encoding="utf-8", newline="\n")


def main() -> int:
    if reaper_aperto():
        print("REAPER è aperto: salva il progetto, chiudi REAPER e rilancia questo comando.")
        return 1
    kb = leggi(KB)
    ids = {}
    for m in re.finditer(r'^SCR \d+ \d+ (RS[0-9a-f]+) "[^"]*" "[^"]*?([^/"]+)"', kb, re.M):
        ids[m.group(2)] = m.group(1)
    mancano = [n for n in TASTI if n not in ids]
    if mancano:
        print("Azioni non ancora registrate in REAPER:", ", ".join(mancano))
        print("Apri REAPER una volta (le registra l'avvio di Thak Skin), chiudilo e rilancia.")
        return 1

    righe = kb.rstrip("\n").split("\n") if kb else []
    for nome, (etichetta, flag, vk) in TASTI.items():
        cmd = "_" + ids[nome]
        occupato = [r for r in righe if r.startswith(f"KEY {flag} {vk} ")]
        if any(cmd in r for r in occupato):
            print(f"{etichetta}: già su {nome}")
        elif occupato:
            print(f"{etichetta}: occupato ({occupato[0].split('#')[-1].strip()}), non lo tocco")
        else:
            righe.append(f"KEY {flag} {vk} {cmd} 0\t\t # Main : {etichetta} : Script: {nome}")
            print(f"{etichetta}: assegnato a {nome}")
    scrivi(KB, "\n".join(righe) + "\n")

    # menu Extensions: una voce "Thak Skin…" che apre il menu dei comandi
    menu = leggi(MENU)
    voce = f"_{ids['Thak Skin - menu.lua']} Thak Skin…"
    if voce in menu:
        print("Menu Extensions: «Thak Skin…» c'è già")
    else:
        m = re.search(r"^\[Main extensions\]\n((?:item_\d+=.*\n?)*)", menu, re.M)
        if m:
            n = len(re.findall(r"^item_\d+=", m.group(1), re.M))
            blocco = m.group(0).rstrip("\n") + f"\nitem_{n}={voce}\n"
            menu = menu[: m.start()] + blocco + menu[m.end():]
        else:
            menu = (menu.rstrip("\n") + "\n\n" if menu.strip() else "") + f"[Main extensions]\nitem_0={voce}\n"
        scrivi(MENU, menu)
        print("Menu Extensions: aggiunta la voce «Thak Skin…»")
    # Pulsante sulla barra principale, in fondo (subito dopo il rasoio). Solo se REAPER ha già scritto
    # la barra in reaper-menu.ini: finché non è mai stata personalizzata i pulsanti predefiniti stanno
    # dentro reaper.exe, e riscriverla a mano li perderebbe.
    menu = leggi(MENU)
    cmd = "_" + ids["Thak Skin - menu.lua"]
    m = re.search(r"^\[Main toolbar\]\n((?:[^\[\n].*\n?)*)", menu, re.M)
    if not m:
        print("Barra principale: mai personalizzata, il pulsante Thak non si può aggiungere da qui.")
        print("  In REAPER: tasto destro sulla barra > Customize toolbar… > Add… > «Thak Skin - menu»,")
        print("  poi Icon… > thak_skin.")
    elif cmd in m.group(1):
        # c'è già: se manca l'icona (aggiunto a mano senza "Icon…"), le si dà quella Thak
        k = re.search(rf"^item_(\d+)={re.escape(cmd)}\b", m.group(1), re.M).group(1)
        if re.search(rf"^icon_{k}=", m.group(1), re.M):
            print("Barra principale: il pulsante Thak c'è già")
        else:
            blocco = m.group(0).rstrip("\n") + f"\nicon_{k}=thak_skin.png\n"
            menu = menu[: m.start()] + blocco + menu[m.end():]
            scrivi(MENU, menu)
            print("Barra principale: data l'icona Thak al pulsante")
    else:
        n = len(re.findall(r"^item_\d+=", m.group(1), re.M))
        blocco = m.group(0).rstrip("\n") + f"\nitem_{n}={cmd} Thak Skin\nicon_{n}=thak_skin.png\n"
        menu = menu[: m.start()] + blocco + menu[m.end():]
        scrivi(MENU, menu)
        print("Barra principale: aggiunto il pulsante Thak in fondo (dopo il rasoio)")
    print("Fatto. Riapri REAPER.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
