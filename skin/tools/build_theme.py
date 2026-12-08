"""Thak — costruzione della skin di REAPER.

Parte dal tema di default 7 di REAPER (Default_7.0.ReaperThemeZip), ne ricolora
tutte le immagini e i colori con la palette sangue e ferro di skin/palette.json e
scrive skin/dist/Thak.ReaperThemeZip.

Uso:  python skin/tools/build_theme.py [percorso del Default_7.0.ReaperThemeZip]
      python skin/tools/build_theme.py --installa   (copia anche in ColorThemes di REAPER)

Regole (vedi .claude/skills/reaper-theme/SKILL.md):
- i pixel magenta puri (255,0,255) e i gialli puri sul bordo di 1 px sono i segni
  con cui REAPER legge margini e zone da stirare: non si toccano mai;
- l'alfa resta quello originale; si cambia solo il colore;
- le immagini in OVERRIDE vengono disegnate da draw_parts.py invece che ricolorate.
"""
from __future__ import annotations

import io
import json
import os
import re
import shutil
import struct
import sys
import zipfile
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]          # skin/
PALETTE = json.loads((ROOT / "palette.json").read_text(encoding="utf-8"))
T = PALETTE["token"]
NAME = "Thak"
DIST = ROOT / "dist"

sys.path.insert(0, str(Path(__file__).resolve().parent))
import draw_parts  # noqa: E402  (immagini disegnate a mano: fader, LED delle cartelle, ...)


def hex_rgb(h: str) -> tuple[int, int, int]:
    h = h.lstrip("#")
    return int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)


# ------------------------------------------------------------------ ricolorazione
RAMP_X = np.array([p[0] for p in PALETTE["rampaFerro"]], dtype=np.float32)
RAMP_C = np.array([hex_rgb(p[1]) for p in PALETTE["rampaFerro"]], dtype=np.float32)
TINTS = [(t["da"], t["a"], np.array(hex_rgb(t["colore"]), dtype=np.float32)) for t in PALETTE["tinte"]]
# Fuori dall'automazione: tutto ciò che è colorato diventa cremisi (azione, acceso), il giallo
# ottone (solo), l'arancio fuoco. Toglie il verde acqua del tema di default (toolbar, play,
# FX attivi) e il rosa della registrazione (richiesta dell'utente, 02/12/2026: "il blu stona").
TINTS_THAK = [(t["da"], t["a"], np.array(hex_rgb(t["colore"]), dtype=np.float32)) for t in PALETTE["tinteThak"]]
# Immagini dove il colore distingue un modo (lettura/scrittura/tocco/latch dell'automazione).
# la toolbar no: l'icona "punti che seguono gli item" restava verde (richiesta dell'utente, 02/12/2026)
SEMANTIC = re.compile(r"^(?!toolbar_).*(env|global_)", re.I)
BONE = np.array(hex_rgb(T["bone"]), dtype=np.float32)
BONE_L = float(0.299 * BONE[0] + 0.587 * BONE[1] + 0.114 * BONE[2]) / 255.0

# Immagini lasciate come sono: scale di colore dell'editor MIDI, servono per i valori.
KEEP = re.compile(r"(colormap)", re.I)


def ramp(lum: np.ndarray) -> np.ndarray:
    out = np.empty(lum.shape + (3,), dtype=np.float32)
    for c in range(3):
        out[..., c] = np.interp(lum, RAMP_X, RAMP_C[:, c])
    return out


def tint_for_hue(hue: np.ndarray, tints) -> np.ndarray:
    out = np.zeros(hue.shape + (3,), dtype=np.float32)
    for da, a, col in tints:
        mask = (hue >= da) & (hue < a) if da < a else (hue >= da) | (hue < a)
        out[mask] = col
    return out


def recolor_rgb(rgb: np.ndarray, tints=None) -> np.ndarray:
    """rgb float32 0..255 (..., 3) -> rgb ricolorato."""
    r, g, b = rgb[..., 0], rgb[..., 1], rgb[..., 2]
    mx = rgb.max(-1)
    mn = rgb.min(-1)
    chroma = (mx - mn) / 255.0
    lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255.0
    val = mx / 255.0
    sat = np.where(mx > 0, (mx - mn) / np.maximum(mx, 1), 0)

    # tinta HSV in gradi
    d = np.maximum(mx - mn, 1e-6)
    hue = np.where(mx == r, ((g - b) / d) % 6, np.where(mx == g, (b - r) / d + 2, (r - g) / d + 4)) * 60.0

    neutral = ramp(lum)
    tint = tint_for_hue(hue, tints if tints is not None else TINTS_THAK)
    tint_val = np.maximum(tint.max(-1), 1) / 255.0
    scaled = np.clip(tint * (val / tint_val)[..., None] * 0.95, 0, 255)
    # il cremisi è scuro a vista: dove l'originale era chiaro (scritte, bordi accesi)
    # si schiarisce verso l'osso per tenere il contrasto di luminanza
    l_scaled = (0.299 * scaled[..., 0] + 0.587 * scaled[..., 1] + 0.114 * scaled[..., 2]) / 255.0
    l_target = lum * 0.97
    # tetto più basso per le tinte Thak: oltre, il cremisi acceso diventa rosa (play, loop)
    k_max = 0.85 if tints is TINTS else 0.5
    k = np.clip((l_target - l_scaled) / np.maximum(BONE_L - l_scaled, 1e-3), 0, k_max)[..., None]
    scaled = scaled + (BONE - scaled) * k
    chrom = neutral + (scaled - neutral) * np.clip(sat * 1.15, 0, 1)[..., None]

    w = np.clip((chroma - 0.06) / 0.14, 0, 1)[..., None]
    return neutral + (chrom - neutral) * w


def recolor_image(data: bytes, semantic: bool = False) -> bytes:
    im = Image.open(io.BytesIO(data))
    mode = im.mode
    im = im.convert("RGBA")
    a = np.asarray(im).astype(np.float32)
    rgb, alpha = a[..., :3], a[..., 3:]

    # segni di REAPER: magenta puro ovunque, giallo puro solo sul bordo
    pink = (rgb[..., 0] == 255) & (rgb[..., 1] == 0) & (rgb[..., 2] == 255)
    yellow = (rgb[..., 0] == 255) & (rgb[..., 1] == 255) & (rgb[..., 2] == 0)
    border = np.zeros(pink.shape, bool)
    border[0, :] = border[-1, :] = border[:, 0] = border[:, -1] = True
    keep = pink | (yellow & border)

    new = recolor_rgb(rgb, TINTS if semantic else TINTS_THAK)
    new[keep] = rgb[keep]
    out = np.concatenate([np.clip(np.rint(new), 0, 255), alpha], -1).astype(np.uint8)
    res = Image.fromarray(out, "RGBA")
    if mode == "RGB":
        res = res.convert("RGB")
    buf = io.BytesIO()
    res.save(buf, "PNG", optimize=True)
    return buf.getvalue()


# ------------------------------------------------------------------ colori del .ReaperTheme
def colorref(h: str) -> int:
    r, g, b = hex_rgb(h)
    return r | (g << 8) | (b << 16)


# Valori scelti a mano per gli elementi principali (il resto si ricolora come le immagini).
C = {
    "arr": "#0B0708", "tr1": "#120B0C", "tr2": "#150D0F", "sel1": "#22121A", "sel2": "#26141B",
    "grid": "#2E1A1D", "grid2": "#46262B", "grid3": "#1F1214",
}
ENV_COLORS = {
    "col_env1": "#E8DCCF", "col_env2": "#B8A399", "col_env3": "#C8743C", "col_env4": "#9A5A30",
    "col_env5": "#D63446", "col_env6": "#B58F6A", "col_env7": "#8C6A4C", "col_env8": "#E9C046",
    "col_env9": "#8FA3B0", "col_env10": "#6F8290", "col_env11": "#D8C6A8", "col_env12": "#B58F6A",
    "col_env13": "#E07A22", "col_env14": "#CF6A5A", "col_env15": "#A51E2E",
    # parametri degli effetti (verificato: col_env16), quindi anche i cue di Thak Show: ottone chiaro
    "col_env16": "#E6C277",
    "env_trim_vol": "#B8A399", "env_track_mute": "#D63446", "env_sends_mute": "#A51E2E",
    "env_item_vol": "#E8DCCF", "env_item_pan": "#D4AF62", "env_item_mute": "#D63446", "env_item_pitch": "#8FA3B0",
}
OVERRIDES = {
    "col_main_bg2": T["hull"], "col_main_bg": T["plate"], "col_main_text": T["bone"],
    "col_main_text2": T["ash"], "col_main_textshadow": T["void"], "col_main_3dhl": T["line"],
    "col_main_3dsh": T["void"], "col_main_resize2": T["signal"], "col_main_editbk": T["void"],
    "col_transport_editbk": T["void"], "col_toolbar_text": T["ash"], "col_toolbar_text_on": T["signalHi"],
    "col_toolbar_frame": T["line"], "toolbararmed_color": T["signal"],
    "io_text": T["bone"], "io_3dhl": T["line"], "io_3dsh": T["void"],
    "genlist_bg": T["hull"], "genlist_fg": T["bone"], "genlist_grid": T["line"],
    "genlist_selbg": T["lineHi"], "genlist_selfg": "#FFFFFF", "genlist_seliabg": T["plate"],
    "genlist_seliafg": T["ash"], "genlist_hilite": T["signal"], "genlist_hilite_sel": T["signalHi"],
    "col_tcp_text": T["bone"], "col_tcp_textsel": "#FFFFFF",
    "col_seltrack": T["lineHi"], "col_seltrack2": T["lineHi"], "tcplocked_color": T["void"],
    "col_tracklistbg": T["void"], "col_mixerbg": T["void"], "col_arrangebg": C["arr"],
    "arrange_vgrid": "#1A1012",
    "col_tl_fg": T["ash"], "col_tl_fg2": T["dust"], "col_tl_bg": T["hull"],
    # selezione di tempo e loop in ottone: si vedono subito, distinti dal cremisi dell'azione
    "col_tl_bgsel": T["nebula"], "col_tl_bgsel2": "#5A4626",
    "col_trans_bg": T["hull"], "col_trans_fg": T["ash"],
    # nomi degli item bianchi (e in grassetto, vedi font_line): si staccano dall'onda color osso
    "col_mi_label": "#FFFFFF", "col_mi_label_sel": "#FFFFFF", "col_mi_label_float": T["ash"],
    "col_mi_label_float_sel": T["bone"], "col_mi_bg": "#2A1A1C", "col_mi_bg2": "#2A1A1C",
    "col_tr1_itembgsel": "#4A2A2E", "col_tr2_itembgsel": "#4A2A2E",
    "col_tr1_peaks": "#D8C8BC", "col_tr2_peaks": "#D0BFB3", "col_tr1_ps2": "#FFFFFF", "col_tr2_ps2": "#FFFFFF",
    "col_peaksedge": "#6E5D58", "col_peaksedge2": "#6E5D58", "col_peaksedgesel": T["bone"], "col_peaksedgesel2": T["bone"],
    "col_tr1_bg": C["tr1"], "col_tr2_bg": C["tr2"], "selcol_tr1_bg": C["sel1"], "selcol_tr2_bg": C["sel2"],
    "col_tr1_divline": T["line"], "col_tr2_divline": T["line"],
    "col_envlane1_divline": T["line"], "col_envlane2_divline": T["line"],
    "marquee_fill": T["lineHi"], "marquee_outline": T["bone"],
    "areasel_fill": T["signal"], "areasel_outline": T["signalHi"],
    "col_cursor": T["bone"], "col_cursor2": T["bone"], "playcursor_color": T["signalHi"],
    "col_gridlines": C["grid"], "col_gridlines2": C["grid2"], "col_gridlines3": C["grid3"],
    # marker cremisi (un punto, un'azione), regioni ottone (un tratto, un tono)
    "region": "#6E5630", "region_lane_bg": T["hull"], "region_lane_text": T["bone"],
    "region_edge": T["nebula"], "region_edge_sel": T["bone"],
    "marker": T["signal"], "marker_lane_bg": T["hull"], "marker_lane_text": T["bone"],
    "marker_edge": T["signal"], "marker_edge_sel": T["signalHi"],
    "ts_lane_bg": T["hull"], "ts_lane_text": T["ash"], "timesig_sel_bg": T["signal"],
    # misuratori disegnati da REAPER (fuori dai pannelli): stessa scala delle immagini meter_strip
    "col_vuclip": "#FF3448", "col_vutop": "#E6BA62", "col_vumid": "#E2D6CA", "col_vubot": "#B0A096",
    "col_vuintcol": T["void"], "col_vuind1": T["void"], "col_vuind2": "#4A0A14", "col_vuind3": T["signal"],
    "col_vuind4": T["fault"], "col_vudoint": T["void"], "vu_gr_bgcol": T["void"], "vu_gr_fgcol": T["nebula"],
    "docker_shadow": T["void"], "docker_selface": T["plate"], "docker_unselface": T["hull"],
    "docker_text": T["ash"], "docker_text_sel": T["bone"], "docker_bg": T["hull"], "windowtab_bg": T["hull"],
    "midi_trackbg1": C["tr1"], "midi_trackbg2": "#0E090A", "midi_trackbg_outer1": T["void"],
    "midi_trackbg_outer2": T["void"], "midi_inline_trackbg1": C["tr1"], "midi_inline_trackbg2": "#0E090A",
    "midi_rulerbg": T["hull"], "midi_rulerfg": T["ash"], "midi_editcurs": T["bone"],
    "midieditorlist_bg": T["hull"], "midieditorlist_fg": T["bone"], "midieditorlist_grid": T["line"],
    "midieditorlist_selbg": T["lineHi"], "midieditorlist_selfg": "#FFFFFF", "midieditorlist_seliabg": T["plate"],
    "midieditorlist_seliafg": T["ash"], "midieditorlist_bg2": T["plate"], "midieditorlist_fg2": T["ash"],
    "midieditorlist_selbg2": T["lineHi"], "midieditorlist_selfg2": T["bone"],
    "pinned_track_gap": T["void"], "mouseitem_color": T["lineHi"],
    # dissolvenze (richiesta dell'utente, 03/12/2026: "non sono per niente abbastanza visibili"):
    # curva in ottone chiaro, parte tagliata sopra la curva velata di cremisi, sotto appena scurita.
    # Prima la curva era cremisi scuro su fondo scuro e le aree quasi trasparenti.
    "col_mi_fades": "#E6BA62", "fadezone_color": T["signal"], "fadearea_color": "#000000",
    # Automazioni (07/12/2026, "il colore delle automazioni è completamente casuale"): erano i colori
    # del tema di default (verde, ciano, giallo, magenta). Una famiglia sola, metalli e sangue come le
    # tracce, ma ogni corsia resta riconoscibile: osso il volume, rame il pan, ottone i parametri degli effetti,
    # cremisi i muti, acciaio le mandate e il tempo.
    **ENV_COLORS,
}
# Modi di disegno (non colori). itembg_drawmode 98304: fondo degli item scuro e forma d'onda
# nel colore della traccia (funzione K: "il plugin è la copertina", gli item non gridano).
# Trovato provando dal vivo con tinttcp 298: 196608 (default) = fondo pieno del colore.
# modi: 0x2AA00 = miscela con opacità AA. Cursore di riproduzione quasi pieno (era 0x80),
# selezione di tempo un poco più presente (era 0x11)
MODE_OVERRIDES = {"itembg_drawmode": 98304, "playcursor_drawmode": 0x2F000, "timesel_drawmode": 0x22000,
                  "fadezone_drawmode": 0x24800, "fadearea_drawmode": 0x23000}

# non sono colori, o vanno lasciati distinti come sono
SKIP = re.compile(r"(mode|_dm|dm\d?$|^col_nodarkmodemiscwnd$|^group_|^col_env|^env_|^score_|^midi_pkey|^midifont_)")


def recolor_int(v: int) -> int:
    flags = v & ~0xFFFFFF if v >= 0 else (v & 0xFFFFFFFF) & ~0xFFFFFF
    rgb = np.array([[[v & 255, (v >> 8) & 255, (v >> 16) & 255]]], dtype=np.float32)
    n = np.clip(np.rint(recolor_rgb(rgb)[0, 0]), 0, 255).astype(int)
    out = int(n[0]) | (int(n[1]) << 8) | (int(n[2]) << 16) | flags
    return out - (1 << 32) if out >= (1 << 31) else out


# ------------------------------------------------------------------ varianti
# "Thak" per lo studio; "Thak Live" per il palco.
# Thak Live (rifatta il 03/12/2026, richiesta dell'utente: "bruttissimo, rivoluziona e rendila davvero
# un'altra skin perfetta per i live, togliendo ciò che non serve e mostrando quello che è nascosto"):
#   - via: routing, pan, fase, automazione, modo di registrazione (sul palco non si toccano);
#   - in vista: monitor e ingresso sempre (prima solo con la traccia armata), misuratori larghi con i
#     valori in dB, nel mixer misuratori con i valori e sezione dell'ingresso da 200 px;
#   - ordine del pannello: nome, M/S, ingresso, poi il resto;
#   - fondi delle tracce scuri (il colore pieno al 60% faceva tracce color sabbia): il colore della
#     traccia vive nel nome e nella striscia del numero; timer grande, da leggere a distanza.
_LIVE_HIDE = {"hideTcpIo": 8, "hideTcpPanBlock": 8, "hideTcpPhase": 8, "hideTcpEnv": 8, "hideTcpRecmode": 8,
              "hideTcpRecmon": 0, "hideTcpInputBlock": 0, "hideTcpMeterValues": 0, "hideTcpLabelsValues": 8,
              "tcpLabelSize": 5, "tcpLabelLength": 130, "tcpVolumeLength": 40, "tcpMeterWidth": 48,
              "tcpInputFontSize": 3, "tcpRecinputLength": 110}
_LIVE_MCP = {"mcpLabelSize": 5, "mcpWidth": 100, "mcpWidthSel": 100, "mcpWidthRecarm": 100,
             "mcpMeterVals": 1, "mcpMeterValsSel": 1, "mcpMeterValsRecarm": 1, "mcpMeterReadout": 1,
             "mcpNormalShowRoute": 0, "mcpNormalShowEnv": 0, "mcpNormalShowPhase": 0,
             "mcpNormalShowSecIn": 300, "mcpInterShowSecIn": 300, "mcpInterShowSecButtons": 120,
             "mcpNormalShowSecPan": 500, "mcpInterShowSecPan": 500}
VARIANTS = {
    "Thak": {"font_scale": 1.25, "trans_scale": 0.6, "rt": {}, "lines": {}, "patches": []},
    "Thak Live": {
        "font_scale": 1.45,
        "trans_scale": 1.25,
        "rt": {"textBrightness": 130, "customColorDepthParam": 18, "selectStrength": 14,
               "transSelectionFontSize": 5, "tcpDivOpacity": 200, "mcpDivOpacity": 200,
               # nome, M/S, ingresso, infoblock, FX, pan, modo, routing, automazione, fase
               "tcpFlowLocation2": 3, "tcpFlowLocation3": 8, "tcpFlowLocation4": 2, "tcpFlowLocation8": 4,
               **{f"Layout{L}-{k}": v for L in "ABC" for k, v in {**_LIVE_HIDE, **_LIVE_MCP}.items()}},
        "lines": {"tcp_heights": "tcp_heights 4 40 76 110"},
        # timer: margini di 2 px invece di 9, REAPER lo ingrandisce fino all'altezza della barra
        "patches": [(r"(set trans\.status\.margin\s+\* Scale )\[transMargin\{0\} 9 transMargin\{0\} 9\]",
                     r"\g<1>[transMargin{0} 2 transMargin{0} 2]")],
    },
}

# ------------------------------------------------------------------ font (blocchi LOGFONT del .ReaperTheme)
# REAPER usa i font installati in Windows: skin/tools/fonts.py li prepara, l'installazione
# della skin li installa per l'utente. Nomi di famiglia come li vede GDI (max 31 caratteri).
FONT_TEXT = "Big Shoulders Text Thin Medium"    # peso 500
FONT_BOLD = "Big Shoulders Text Thin"           # stile Bold (700)
FONT_DISPLAY = "Big Shoulders Display Thin"     # stile Bold (700), trasporto


def logfont(hexstr: str, scale: float, face: str | None = None, weight: int | None = None) -> str:
    b = bytearray(bytes.fromhex(hexstr)[:-1])            # l'ultimo byte è la somma di controllo
    height = struct.unpack("<i", b[0:4])[0]
    b[0:4] = struct.pack("<i", int(round(height * scale)))
    cur_w = struct.unpack("<i", b[16:20])[0]
    b[16:20] = struct.pack("<i", weight if weight is not None else cur_w)
    if face:
        name = face.encode("latin-1")[:31]
        b[28:60] = name + bytes(32 - len(name))
    b.append(sum(b) & 0xFF)
    return b.hex().upper()


def font_line(k: str, v: str, scale: float, trans: float = 0.6) -> str:
    try:
        cur_w = struct.unpack("<i", bytes.fromhex(v)[16:20])[0]
    except ValueError:
        return f"{k}={v}"
    if k == "mi_font":
        return f"{k}={logfont(v, scale, FONT_BOLD, 700)}"             # nomi degli item in grassetto
    if k == "trans_font":
        return f"{k}={logfont(v, scale * trans, FONT_DISPLAY, 700)}"  # timer: piccolo in studio (02/12/2026), grande dal vivo
    if cur_w >= 500:
        return f"{k}={logfont(v, scale, FONT_BOLD, 700)}"
    return f"{k}={logfont(v, scale, FONT_TEXT, 400)}"


def build_reapertheme(text: str, name: str = NAME) -> str:
    variant = VARIANTS[name]
    out = []
    section = ""
    for line in text.splitlines():
        m = re.match(r"^\[(.+)\]$", line)
        if m:
            section = m.group(1)
            out.append(line)
            continue
        if "=" not in line:
            out.append(line)
            continue
        k, v = line.split("=", 1)
        if section == "color theme" and re.fullmatch(r"-?\d+", v):
            iv = int(v)
            flags = (iv & 0xFFFFFFFF) & ~0xFFFFFF
            if k in MODE_OVERRIDES:
                line = f"{k}={MODE_OVERRIDES[k]}"
            elif k in OVERRIDES:
                nv = colorref(OVERRIDES[k]) | flags
                nv = nv - (1 << 32) if nv >= (1 << 31) else nv
                line = f"{k}={nv}"
            elif not SKIP.search(k):
                line = f"{k}={recolor_int(iv)}"
        elif section == "REAPER" and k == "ui_img":
            line = f"ui_img={name}"
        elif section == "REAPER" and re.fullmatch(r"(lb_font2?|user_font\d+|tl_font|trans_font|mi_font)", k):
            line = font_line(k, v, variant["font_scale"], variant["trans_scale"])
        out.append(line)
    return "\n".join(out) + "\n"


# ------------------------------------------------------------------ rtconfig: valori di partenza
RT_DEFAULTS = {
    # parametro: nuovo valore di default (gli utenti possono cambiarlo dal Theme Adjuster)
    "tcpBgColR": 30, "tcpBgColG": 19, "tcpBgColB": 21,
    "mcpBgColR": 30, "mcpBgColG": 19, "mcpBgColB": 21,
    "masterTcpBgColR": 40, "masterTcpBgColG": 12, "masterTcpBgColB": 16,
    "masterMcpBgColR": 40, "masterMcpBgColG": 12, "masterMcpBgColB": 16,
    "envcpBgColR": 20, "envcpBgColG": 12, "envcpBgColB": 14,
    "transBgColR": 17, "transBgColG": 10, "transBgColB": 11,
    "transStatusColR": 27, "transStatusColG": 15, "transStatusColB": 17,
    "customColorDepthParam": 42,
    "selectStrength": 30,
    "tcpDivOpacity": 140, "mcpDivOpacity": 140,
    # FX nel blocco dell'etichetta: il blocco FX originale resta nascosto
    # rientro delle cartelle nel mixer a 0: con 10 px per livello le tracce in cartella, le
    # cartelle e il master avevano il fondo ad altezze diverse e scattavano in punti diversi
    "mcpfolderIndentSize": 0,
    # mixer: M/S/FX restano visibili anche con il mixer basso (prima sparivano sotto 280 px);
    # l'ingresso di registrazione è la prima cosa che si nasconde
    "LayoutA-mcpInterShowSecButtons": 120, "LayoutA-mcpInterShowSecPan": 170, "LayoutA-mcpInterShowSecIn": 360,
    "LayoutA-mcpNormalShowSecPan": 170, "LayoutA-mcpNormalShowSecIn": 360,
    "LayoutA-hideTcpFxBlock": 8, "LayoutB-hideTcpFxBlock": 8, "LayoutC-hideTcpFxBlock": 8,
    # mixer più snello (richiesta dell'utente, 02/12/2026: "troppo ciccione"); erano 88 px
    "LayoutA-mcpWidth": 60, "LayoutA-mcpWidthSel": 60, "LayoutA-mcpWidthRecarm": 60,
}


def build_rtconfig(text: str, name: str = NAME) -> str:
    variant = VARIANTS[name]
    defaults = {**RT_DEFAULTS, **variant["rt"]}

    def sub(m: re.Match) -> str:
        pname = m.group(2)
        if pname in defaults:
            return f"{m.group(1)}{defaults[pname]}{m.group(4)}"
        return m.group(0)

    for key, newline in variant["lines"].items():
        text = re.sub(rf"^{key}\b.*$", newline, text, count=1, flags=re.M)

    text = draw_parts.rtconfig_patch(text)
    for pat, rep in variant["patches"]:
        text, n = re.subn(pat, rep, text, count=1)
        if n != 1:
            raise SystemExit(f"rtconfig ({name}): riga non trovata: {pat[:50]}")
    text = re.sub(r"^(define_parameter\s+(\S+)\s+'[^']*'\s+)(-?\d+)(\s+-?\d+\s+-?\d+.*)$", sub, text, flags=re.M)
    header = "; Thak — skin sangue e ferro, derivata dal tema di default 7 di REAPER (Cockos).\n" \
             "; Generata da skin/tools/build_theme.py: non modificare a mano, cambia lo script.\n"
    return header + text + "\n" + draw_parts.RTCONFIG_EXTRA


# ------------------------------------------------------------------ main
def find_default_zip() -> Path:
    cands = [
        Path(os.environ.get("APPDATA", "")) / "REAPER" / "ColorThemes" / "Default_7.0.ReaperThemeZip",
        Path(r"C:\Program Files\REAPER (x64)\ColorThemes\Default_7.0.ReaperThemeZip"),
    ]
    for c in cands:
        if c.exists():
            return c
    raise SystemExit("Default_7.0.ReaperThemeZip non trovato: passalo come argomento.")


# Icone della toolbar che il tema di default non ha: REAPER le prende da Data/toolbar_icons, nei
# grigi-acqua del default 7. Erano rimaste "acqua" la selezione a rettangolo, la lama (razor) e
# l'animazione del ripple acceso ("un radar verde"). Se il tema ha un file con lo stesso nome,
# REAPER usa quello: si copiano tutte, ricolorate con le tinte Thak (richiesta dell'utente, 02/12/2026).
ANIMATIONS = ("animation_toolbar_highlight.png", "animation_toolbar_armed.png")


def toolbar_icons() -> list[tuple[str, bytes]]:
    roots = [Path(r"C:\Program Files\REAPER (x64)") / "InstallData" / "Data" / "toolbar_icons",
             Path(os.environ.get("APPDATA", "")) / "REAPER" / "Data" / "toolbar_icons"]
    root = next((r for r in roots if (r / ANIMATIONS[0]).exists()), None)
    if root is None:
        raise SystemExit("animation_toolbar_highlight.png non trovata nell'installazione di REAPER")
    out = []
    for sub in ("", "150/", "200/"):
        for f in sorted((root / sub).glob("*.png")):
            out.append((sub + f.name, f.read_bytes()))
    return out


def main() -> None:
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    src = Path(args[0]) if args else find_default_zip()
    DIST.mkdir(exist_ok=True)
    n_img = n_keep = n_draw = 0
    files: list[tuple[str, bytes]] = []      # (percorso relativo alla cartella delle immagini, dati)
    theme_text = rt_text = ""
    with zipfile.ZipFile(src) as zin:
        prefix = next(n for n in zin.namelist() if n.endswith(".ReaperTheme")).rsplit(".", 1)[0]
        for info in zin.infolist():
            name = info.filename
            data = zin.read(name)
            if name.endswith(".ReaperTheme"):
                theme_text = data.decode("utf-8", "replace")
                continue
            rel = name[len(prefix) + 1:]
            if not rel:
                continue
            if rel == "rtconfig.txt":
                rt_text = data.decode("utf-8", "replace")
            elif rel.lower().endswith(".png"):
                base = rel.rsplit("/", 1)[-1]
                scale = 1.0 if "/" not in rel else int(rel.split("/")[0]) / 100
                drawn = draw_parts.draw(base, data, scale)
                if drawn is not None:
                    files.append((rel, drawn)); n_draw += 1
                elif KEEP.search(base):
                    files.append((rel, data)); n_keep += 1
                else:
                    files.append((rel, recolor_image(data, bool(SEMANTIC.search(base))))); n_img += 1
            else:
                files.append((rel, data))
    for rel, data in draw_parts.extra_images():
        files.append((rel, data)); n_draw += 1
    have = {rel for rel, _ in files}
    for rel, data in toolbar_icons():
        if rel not in have:               # le icone del tema restano quelle del tema
            scale = 1.0 if "/" not in rel else int(rel.split("/")[0]) / 100
            drawn = draw_parts.draw(rel.rsplit("/", 1)[-1], data, scale)
            if drawn is not None:
                files.append((rel, drawn)); n_draw += 1
            else:
                files.append((rel, recolor_image(data))); n_img += 1
    print(f"immagini: ricolorate {n_img}, disegnate {n_draw}, lasciate {n_keep}")

    # icona del pulsante "Thak Skin" per la barra principale (la installa install.py in Data/toolbar_icons)
    import draw_buttons
    for sub, sc in (("", 1.0), ("150/", 1.5), ("200/", 2.0)):
        out = DIST / "toolbar_icons" / sub / "thak_skin.png"
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_bytes(draw_buttons.thak_toolbar_icon(sc))

    for vname in VARIANTS:
        out_zip = DIST / f"{vname}.ReaperThemeZip"
        with zipfile.ZipFile(out_zip, "w", zipfile.ZIP_DEFLATED) as zout:
            zout.writestr(f"{vname}.ReaperTheme", build_reapertheme(theme_text, vname))
            zout.writestr(f"{vname}/rtconfig.txt", build_rtconfig(rt_text, vname))
            for rel, data in files:
                zout.writestr(f"{vname}/{rel}", data)
        print(out_zip)
        if "--installa" in sys.argv:
            dest = Path(os.environ["APPDATA"]) / "REAPER" / "ColorThemes" / out_zip.name
            shutil.copyfile(out_zip, dest)
            print(f"  installata in {dest}")


if __name__ == "__main__":
    main()
