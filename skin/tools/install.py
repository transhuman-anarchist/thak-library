"""Installa la skin Thak in REAPER (da chiudere prima, o da riavviare dopo).

Uso: python skin/tools/install.py [--senza-font] [--senza-avvio]

Copia:
  skin/dist/Thak*.ReaperThemeZip     -> <REAPER>/ColorThemes/
  skin/scripts/*.lua                 -> <REAPER>/Scripts/thak-skin/
  skin/dist/fonts/*.ttf              -> font dell'utente di Windows (nessun permesso di amministratore)
e aggiunge a <REAPER>/Scripts/__startup.lua il blocco THAK-SKIN (con un backup accanto):
registra le azioni "Thak Skin - …" e riaccende il motore automatico se era acceso.
Per togliere l'avvio: cancellare il blocco da "-- THAK-SKIN BEGIN" a "-- THAK-SKIN END".
"""
from __future__ import annotations

import os
import shutil
import sys
from pathlib import Path

SKIN = Path(__file__).resolve().parents[1]
DIST = SKIN / "dist"
RES = Path(os.environ["APPDATA"]) / "REAPER"

BEGIN, END = "-- THAK-SKIN BEGIN", "-- THAK-SKIN END"


def copy_tree(src: Path, dst: Path, pattern: str) -> int:
    dst.mkdir(parents=True, exist_ok=True)
    n = 0
    for f in src.glob(pattern):
        shutil.copyfile(f, dst / f.name)
        n += 1
    return n


def install_fonts() -> int:
    import winreg
    fonts_dir = Path(os.environ["LOCALAPPDATA"]) / "Microsoft" / "Windows" / "Fonts"
    fonts_dir.mkdir(parents=True, exist_ok=True)
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import fonts as F
    n = 0
    key = winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows NT\CurrentVersion\Fonts", 0,
                         winreg.KEY_SET_VALUE)
    for ttf in sorted((DIST / "fonts").glob("*.ttf")):
        names = F.name_table(ttf.read_bytes())
        dst = fonts_dir / ttf.name
        try:
            shutil.copyfile(ttf, dst)
        except PermissionError:
            pass  # font già in uso (installato prima): resta quello
        winreg.SetValueEx(key, f"{names.get(4, ttf.stem)} (TrueType)", 0, winreg.REG_SZ, str(dst))
        n += 1
    winreg.CloseKey(key)
    # avvisa le applicazioni aperte (WM_FONTCHANGE)
    try:
        import ctypes
        ctypes.windll.user32.SendMessageTimeoutW(0xFFFF, 0x001D, 0, 0, 0x0002, 1000, None)
    except Exception:
        pass
    return n


def install_startup(skin_dir: Path) -> str:
    startup = RES / "Scripts" / "__startup.lua"
    text = startup.read_text(encoding="utf-8") if startup.exists() else ""
    block = (
        f"{BEGIN}\n"
        "-- Avvia la skin Thak (azioni e colori automatici). Per disattivarla, cancella questo\n"
        "-- blocco (dalla riga BEGIN alla riga END); il resto del file non va toccato.\n"
        f"THAK_SKIN_DIR = [[{skin_dir}\\]]\n"
        "do\n"
        "local ok, err = pcall(dofile, THAK_SKIN_DIR .. \"thak_skin_startup.lua\")\n"
        "if not ok then reaper.ShowConsoleMsg(\"Thak Skin: avvio non riuscito: \" .. tostring(err) .. \"\\n\") end\n"
        "end\n"
        f"{END}\n"
    )
    if BEGIN in text and END in text:
        pre = text[:text.index(BEGIN)]
        post = text[text.index(END) + len(END):].lstrip("\r\n")
        new = pre + block + post
        what = "aggiornato"
    else:
        new = text + ("" if text.endswith("\n") or not text else "\n") + block
        what = "aggiunto"
    if new != text:
        if startup.exists():
            shutil.copyfile(startup, startup.with_suffix(".lua.thak-skin.backup"))
        startup.write_text(new, encoding="utf-8")
    return what


def main() -> None:
    zips = sorted(DIST.glob("Thak*.ReaperThemeZip"))
    if not zips:
        raise SystemExit("Prima: python skin/tools/build_theme.py")
    for z in zips:
        shutil.copyfile(z, RES / "ColorThemes" / z.name)
    print(f"temi: {', '.join(z.name for z in zips)}")
    old_icons = RES / "Data" / "track_icons" / "Thak"   # icone della 1.0.0, tolte
    if old_icons.exists():
        shutil.rmtree(old_icons)
        print("icone Thak tolte da Data/track_icons")
    icons = DIST / "toolbar_icons"            # pulsante "Thak Skin" della barra principale
    if icons.exists():
        for f in icons.rglob("thak_skin.png"):
            dst = RES / "Data" / "toolbar_icons" / f.relative_to(icons)
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(f, dst)
    skin_dir = RES / "Scripts" / "thak-skin"
    print(f"script: {copy_tree(SKIN / 'scripts', skin_dir, '*.lua')} in {skin_dir}")
    if "--senza-font" not in sys.argv:
        if not (DIST / "fonts").exists():
            raise SystemExit("Prima: python skin/tools/fonts.py")
        print(f"font installati per l'utente: {install_fonts()}")
    if "--senza-avvio" not in sys.argv:
        print(f"__startup.lua: blocco THAK-SKIN {install_startup(skin_dir)}")
    print("Fatto. Riavvia REAPER, poi Options > Themes > Thak (o dal pannello 'Thak Skin - impostazioni').")


if __name__ == "__main__":
    main()
