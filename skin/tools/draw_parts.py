"""Parti della skin Thak disegnate a mano invece che ricolorate.

draw(nome, png_originale, scala) -> bytes PNG oppure None (None = ricolora come le altre).
extra_images() -> [(percorso relativo, bytes)] per immagini nuove.
rtconfig_patch(testo) -> rtconfig.txt con le modifiche WALTER di Thak.
RTCONFIG_EXTRA -> testo WALTER aggiunto in fondo a rtconfig.txt (layout dei segni Thak).
"""
from __future__ import annotations

import io
import json
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[1]
T = json.loads((ROOT / "palette.json").read_text(encoding="utf-8"))["token"]


def rgb(h: str) -> tuple[int, int, int]:
    h = h.lstrip("#")
    return int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)


def png(im: Image.Image) -> bytes:
    b = io.BytesIO()
    im.save(b, "PNG", optimize=True)
    return b.getvalue()


def markers(im: Image.Image) -> np.ndarray:
    """Maschera dei segni di REAPER (magenta puro ovunque, giallo puro sul bordo)."""
    a = np.asarray(im.convert("RGBA"))
    pink = (a[..., 0] == 255) & (a[..., 1] == 0) & (a[..., 2] == 255) & (a[..., 3] > 0)
    yel = (a[..., 0] == 255) & (a[..., 1] == 255) & (a[..., 2] == 0) & (a[..., 3] > 0)
    border = np.zeros(pink.shape, bool)
    border[0, :] = border[-1, :] = border[:, 0] = border[:, -1] = True
    return pink | (yel & border)


# ------------------------------------------------------------------ acciaio cromato (--g-steel)
STEEL = [(0.00, "#F0E6DC"), (0.38, "#9C8A82"), (0.48, "#3A2C2C"), (0.52, "#1E1416"),
         (0.60, "#6E5D58"), (1.00, "#BFAEA4")]


def steel_column(h: int) -> np.ndarray:
    xs = np.linspace(0, 1, h)
    out = np.zeros((h, 3), np.float32)
    px = [p for p, _ in STEEL]
    cs = np.array([rgb(c) for _, c in STEEL], np.float32)
    for c in range(3):
        out[:, c] = np.interp(xs, px, cs[:, c])
    return out


def restyle_steel(data: bytes, tick: str | None = None, tick_rows: tuple[float, float] | None = None,
                  vertical: bool = False) -> bytes:
    """Stessa sagoma dell'originale (alfa), superficie in acciaio cromato; il rilievo
    dell'originale resta come ombreggiatura. tick: linea cremisi orizzontale al centro."""
    src = Image.open(io.BytesIO(data)).convert("RGBA")
    a = np.asarray(src).astype(np.float32)
    keep = markers(src)
    alpha = a[..., 3].copy()
    alpha[keep] = 0
    ys, xs = np.nonzero(alpha > 10)
    if len(ys) == 0:
        return data
    y0, y1 = ys.min(), ys.max() + 1
    col = steel_column(y1 - y0)
    surf = np.zeros(a.shape[:2] + (3,), np.float32)
    surf[y0:y1] = col[:, None, :]
    lum = (0.299 * a[..., 0] + 0.587 * a[..., 1] + 0.114 * a[..., 2]) / 255.0
    shade = 0.45 + 0.75 * lum
    out = np.clip(surf * shade[..., None], 0, 255)
    if tick and vertical:
        # lancetta verticale al centro della sagoma (fader orizzontale)
        tr = rgb(tick)
        xs_in = np.nonzero((alpha > 128).any(0))[0]
        cx = int((xs_in.min() + xs_in.max()) / 2)
        r0, r1 = tick_rows or (0.25, 0.75)
        ya, yb = int(y0 + (y1 - y0) * r0), int(y0 + (y1 - y0) * r1)
        w = max(1, (xs_in.max() - xs_in.min()) // 9)
        out[ya:yb, cx - w // 2:cx - w // 2 + w] = tr
    elif tick:
        tr = rgb(tick)
        r0, r1 = tick_rows or (0.5, 0.5)
        ty0 = int(y0 + (y1 - y0) * r0)
        ty1 = max(ty0 + 1, int(y0 + (y1 - y0) * r1))
        x_in = alpha[ty0] > 128
        if x_in.any():
            xi = np.nonzero(x_in)[0]
            xa, xb = xi.min() + 2, xi.max() - 1
            out[ty0:ty1, xa:xb] = tr
    res = np.concatenate([out, a[..., 3:4]], -1)
    res[keep] = a[keep]
    return png(Image.fromarray(np.rint(res).astype(np.uint8), "RGBA"))


# ------------------------------------------------------------------ LED delle cartelle (J)
def folder_leds(kind: str, data: bytes) -> bytes:
    """track_folder_{off,on,last}: 3 riquadri orizzontali (riposo, hover, premuto).
    off = traccia normale, on = cartella, last = ultima traccia di una cartella."""
    src = Image.open(io.BytesIO(data)).convert("RGBA")
    W, H = src.size
    k = 4  # sovracampionamento
    fw = W // 3
    im = Image.new("RGBA", (W * k, H * k), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    s = max(5, round(H * 0.46)) * k          # lato del LED
    for f in range(3):
        cx = (f * fw + fw / 2) * k
        cy = (H / 2 - (0.5 if kind == "last" else 0)) * k
        box = [cx - s / 2, cy - s / 2, cx + s / 2, cy + s / 2]
        lit = kind == "on"
        hover = f > 0
        if lit:
            glow = Image.new("RGBA", im.size, (0, 0, 0, 0))
            gd = ImageDraw.Draw(glow)
            g = s * 0.9
            gd.rectangle([cx - g, cy - g, cx + g, cy + g], fill=rgb(T["signal"]) + (110 if hover else 70,))
            glow = glow.filter(ImageFilter.GaussianBlur(s * 0.45))
            im.alpha_composite(glow)
            d.rectangle(box, fill=rgb(T["signalHi"] if hover else T["signal"]) + (255,))
            inner = s * 0.28
            d.rectangle([cx - inner, cy - inner - s * 0.12, cx + inner * 0.4, cy - s * 0.12],
                        fill=(255, 200, 200, 150))
        elif kind == "last":
            d.rectangle(box, outline=rgb(T["signalHi"] if hover else T["lineHi"]) + (255,), width=k)
            bar = H * k - k * 2
            d.rectangle([f * fw * k + k, bar, (f + 1) * fw * k - k, bar + k],
                        fill=rgb(T["lineHi"]) + (255,))
        else:
            d.rectangle(box, outline=rgb(T["ash"] if hover else T["dust"]) + (255 if hover else 150,), width=k)
            if f == 2:
                d.rectangle([cx - s * 0.18, cy - s * 0.18, cx + s * 0.18, cy + s * 0.18],
                            fill=rgb(T["signal"]) + (255,))
    out = im.resize((W, H), Image.LANCZOS)
    keep = markers(src)
    if keep.any():
        o = np.asarray(out).copy()
        o[keep] = np.asarray(src)[keep]
        out = Image.fromarray(o, "RGBA")
    return png(out)


# ------------------------------------------------------------------ entrata
# Misuratori: meter_strip_v/_h sono tavolozze di 32 px = 8 gruppi da 4, per 4 zone (basso, medio,
# vicino allo 0 dB, oltre lo 0) ciascuna "spenta" e "accesa". Nel default: verde, verde, arancio,
# rosso; ricolorati venivano rosa. Thak (richiesta dell'utente, 02/12/2026): ferro e osso, ottone
# verso lo 0 dB, cremisi per il clip. L'RMS è la stessa scala più scura.
METER = {
    "peak": [(20, 13, 14), (176, 160, 150), (22, 14, 15), (226, 214, 202),
             (38, 28, 18), (230, 186, 98), (52, 14, 20), (255, 52, 72)],
    "rms": [(20, 13, 14), (118, 104, 98), (22, 14, 15), (160, 146, 136),
            (38, 28, 18), (168, 132, 64), (52, 14, 20), (190, 30, 48)],
}


def meter_strip(name: str, data: bytes) -> bytes:
    src = Image.open(io.BytesIO(data)).convert("RGBA")
    pal = METER["rms" if "_rms" in name else "peak"]
    row = np.zeros((32, 4), np.uint8)
    for g, c in enumerate(pal):
        row[g * 4:(g + 1) * 4] = (*c, 255)
    if src.size[0] >= src.size[1]:                       # verticale: 32×n, colori lungo x
        a = np.repeat(row[None, :, :], src.size[1], 0)
    else:                                                # orizzontale: n×32, colori lungo y
        a = np.repeat(row[:, None, :], src.size[0], 1)
    out = Image.fromarray(a, "RGBA").resize(src.size, Image.NEAREST)
    buf = io.BytesIO()
    out.save(buf, "PNG")
    return buf.getvalue()


def draw(name: str, data: bytes, scale: float) -> bytes | None:
    import draw_buttons
    drawn = draw_buttons.draw(name, data)
    if drawn is not None:
        return drawn
    if name in ("meter_strip_v.png", "meter_strip_h.png", "meter_strip_v_rms.png", "meter_strip_h_rms.png"):
        return meter_strip(name, data)
    if name in ("track_folder_on.png", "track_folder_off.png", "track_folder_last.png"):
        return folder_leds(name[len("track_folder_"):-4], data)
    if name in ("tcp_volthumb.png", "tcp_volthumbsel.png"):
        return restyle_steel(data, tick=T["signal"], tick_rows=(0.22, 0.78), vertical=True)
    if name in ("mcp_volthumb.png", "mcp_volthumbsel.png"):
        return restyle_steel(data, tick=T["signal"], tick_rows=(0.43, 0.47))
    return None


def extra_images() -> list[tuple[str, bytes]]:
    return []


# ------------------------------------------------------------------ WALTER
SMART_INDENT_OLD = "set thisTcpfolderIndent							* - maxfolderdepth - maxfolderdepth folderdepth tcpfolderIndentSize"
SMART_INDENT_NEW = ("set thisTcpfolderIndent							thakSmartIndent{0}==1 "
                    "* tcpfolderIndentSize folderdepth>0 + 0.5 * 0.5 folderdepth 0 "
                    "* - maxfolderdepth - maxfolderdepth folderdepth tcpfolderIndentSize")


# Pulsante FX accanto alla registrazione (richiesta dell'utente, 02/12/2026): nel tema di
# default l'FX sta nel quinto blocco del flusso e sulle tracce basse va a capo e sparisce.
# Qui entra nel blocco dell'etichetta, la prima riga, sempre visibile:
#   [rec 24][FX 20][monitor][nome][volume]
# Il blocco FX originale si nasconde (visflag 8, vedi RT_DEFAULTS in build_theme.py).
FX_PATCHES = [
    # larghezza del blocco dell'etichetta: +20 per il pulsante FX
    (r"(set tcpLabelBlockW\s+)\+ \+ \+ thisTcpLabelLength\{0\} (Layout##thisLayout##-tcpVolumeLength\{0\}) 20 tcpRecmonW\{0\}",
     r"\g<1>+ + + + thisTcpLabelLength{0} \g<2> 20 20 tcpRecmonW{0}"),
    # il monitor si sposta di 20 a destra
    (r"(set tcp\.recmon\s+!tcpLabelBlock\{2\} \[0\] \+ \[tcp\.recarm tcp\.recarm\] \+ \[tcp\.recarm\{2\}\] \* Scale )\[0 0 tcpRecmonW\{0\} 20\]",
     r"\g<1>[20 0 tcpRecmonW{0} 20]"),
    # FX subito dopo la registrazione
    (r"set tcp\.fx(\s+)!tcpFxBlock\{2\} \[0\] \+ \[tcpFxBlock tcpFxBlock\] \* Scale \[0 0 20 20\]",
     r"set tcp.fx\g<1>!tcpLabelBlock{2} [0] + [tcp.recarm tcp.recarm] + [tcp.recarm{2}] * Scale [0 0 20 20]"),
    # il bypass resta raggiungibile dalla finestra degli FX: sul pannello non c'è posto
    (r"set tcp\.fxbyp(\s+)!tcpFxBlock\{2\} \[0\] \+ \[tcp\.fx tcp\.fx\] \* Scale \[20 0 16 20\]",
     r"set tcp.fxbyp\g<1>[0]"),
]


def _fx_next_to_recarm(text: str) -> str:
    import re
    for pat, rep in FX_PATCHES:
        text, n = re.subn(pat, rep, text, count=1)
        if n != 1:
            raise SystemExit(f"rtconfig: riga per il pulsante FX non trovata: {pat[:40]}")
    return text


# Traccia selezionata: il default inverte il nome (fondo chiaro, testo grigio scuro). In Thak
# il fondo selezionato è cremisi scuro (tcp_labelBlock_bg_sel), quindi il testo resta chiaro.
SEL_LABEL_PATCHES = [
    # timer del trasporto: REAPER lo ingrandisce fino a riempire l'altezza; con 5 px sopra
    # e sotto torna di una misura da leggere, non da guardare (richiesta dell'utente, 02/12/2026)
    (r"(set trans\.status\.margin\s+\* Scale )\[transMargin\{0\} 0 transMargin\{0\} 0\]",
     r"\g<1>[transMargin{0} 9 transMargin{0} 9]"),   # ancora più piccolo (seconda richiesta, 02/12/2026)
    # pulsanti del trasporto da 28×30 a 22×22, centrati nella barra da 36 (richiesta dell'utente:
    # "le icone sono ancora troppo grandi"); la sezione si stringe di conseguenza
    (r"(set trans\.custom\.sectionButtons\s+\+ \* Scale )\[transMargin 4 200 30\]",
     r"\g<1>[transMargin 4 168 30]"),
    (r"(set trans\.rew\s+\+ \[trans\.custom\.sectionButtons trans\.custom\.sectionButtons\] \* Scale )\[0 0 28 30\]",
     r"\g<1>[0 4 22 22]"),
    (r"(set trans\.fwd\s+\+ \+ \[trans\.rew trans\.rew\] \* Scale )\[0 0 28 30\]", r"\g<1>[0 0 22 22]"),
    (r"(set trans\.rec\s+\+ \+ \[trans\.fwd trans\.fwd\] \* Scale )\[2 0 30 30\]", r"\g<1>[2 0 22 22]"),
    (r"(set trans\.play\s+\+ \+ \[trans\.rec trans\.rec\] \* Scale )\[-2 0 32 30\]", r"\g<1>[2 0 22 22]"),
    (r"(set trans\.repeat\s+\+ \+ \[trans\.play trans\.play\] \* Scale )\[-2 0 28 30\]", r"\g<1>[2 0 22 22]"),
    (r"(set trans\.stop\s+\+ \+ \[trans\.repeat trans\.repeat\] \* Scale )\[2 0 28 30\]", r"\g<1>[2 0 22 22]"),
    (r"(set trans\.pause\s+\+ \+ \[trans\.stop trans\.stop\] \* Scale )\[0 0 28 30\]", r"\g<1>[2 0 22 22]"),
    (r"(set tcp\.label\.color\s+\?selInvertLabels\{0\} \?track_selected \?recarm )\[180 0 10\] \[38 38 38\]",
     r"\g<1>[255 65 82] [240 230 220]"),
    (r"(set master\.tcp\.label\.color\s+\?selInvertLabels\{0\} \?track_selected )\[38 38 38\]",
     r"\g<1>[240 230 220]"),
    (r"(set envcp\.label\.color\s+\* textBrightnessMult\{0\} \?selInvertLabels\{0\} \?env_selected )\[38 38 38\]",
     r"\g<1>[240 230 220]"),
]


# Nomi lunghi nel mixer: REAPER li taglia di netto e WALTER non ha i puntini di sospensione.
# Il bordo destro del nome sfuma nel colore del suo fondo (come mcp.custom.mcpNameBg: grigio 38,
# o bianco al 39% sopra la striscia se selezionata): un nome lungo svanisce, uno corto (centrato) non arriva al bordo e resta intatto.
# Richiesta dell'utente, 02/12/2026: "o ci metti dei tre puntini o trova un'altra soluzione".
_FADE = [(-19, 3, 45), (-16, 3, 95), (-13, 3, 145), (-10, 3, 195), (-7, 7, 255)]
MCP_NAME_FADE = (
    "\n; THAK: sfumatura a destra del nome (nomi lunghi)\n"
    "set thakNameCol ?selInvertLabels{0} ?track_selected + * 0.608 mcpMainSecCol * 0.392 [255 255 255] "
    "[38 38 38] [38 38 38]\n"
    + "".join(
        f"custom mcp.custom.thakFade{i}\n"
        f"set mcp.custom.thakFade{i} mcp.label{{2}}>0 + + [mcp.label mcp.label 0 mcp.label] [mcp.label{{2}}] "
        f"* Scale [{x} 0 {w} 0] [0]\n"
        f"set mcp.custom.thakFade{i}.color [0 0 0 0 thakNameCol{{0}} thakNameCol{{1}} thakNameCol{{2}} {a}]\n"
        for i, (x, w, a) in enumerate(_FADE, 1))
    + "front " + " ".join(f"mcp.custom.thakFade{i}" for i in range(1, len(_FADE) + 1)) + "\n"
)

# Cartelle nel mixer sollevate (richiesta dell'utente, 02/12/2026: "un accenno", stesse misure;
# poi: "lo spazio non in alto ma in basso"). Le tracce dentro una cartella finiscono 7 px più in
# alto per livello (massimo 14; erano 4, "falle un po' più basse"): la zona del fader si accorcia, nome e numero salgono, sotto resta
# una fascia del fondo del mixer. In alto tutte le strisce restano allineate. Il rientro del tema
# di default (mcpfolderIndentSize) allungava invece la zona del nome: resta a 0.
# Le cartelle hanno anche un filo di luce in alto e un'ombra a destra.
MCP_FOLDER_DROP = (
    "set thakDrop\t\t\t\t\t\t\tfolderdepth>2 14 * 7 folderdepth\n"
    "set thakDrop\t\t\t\t\t\t\t* Scale thakDrop{0}\n"
)
FOLDER_DROP_PATCHES = [
    (r"(\* -1 \+ \+ )(\[0 0 0 mcp\.custom\.sectionPan\{1\}\] \[0 0 0 mcp\.custom\.sectionPan\{3\}\] \[0 0 0 sectionBottomH\])(\s*\nset mcp\.volume\.label\s+mcpForm\{0\}==2)",
     r"* -1 + + + \g<2> [0 0 0 thakDrop{0}]\g<3>"),
    # Tasti del mixer in griglia (richiesta dell'utente, 02/12/2026: "molto disallineati"). Nel
    # default la colonna destra (FX 20 + bypass 16) è 4 px più corta della sinistra (M 20 + S 20):
    # automazione e fase partivano più in alto del routing, e la colonna era 2 px fuori centro.
    #   [M][FX] / [S][bypass] / [routing][automazione] / fase al centro
    (r"(set mcp\.fx\s+mcpForm\{0\}==2 mcpIntermediateSectionButtonsH\{0\}==0 \[0\] \+ \+ \[secondThirdW\{0\}\] \[0 mcp\.custom\.sectionButtons\] \* Scale )\[-6 6 20 20\]",
     r"\g<1>[-8 6 20 20]"),
    (r"(set mcp\.fxbyp\s+mcpForm\{0\}==2 mcpIntermediateSectionButtonsH\{0\}==0 \[0\] \+ \+ \[mcp\.fx mcp\.fx\] \[0 mcp\.fx\{3\}\] \* Scale )\[0 0 20 16\]",
     r"\g<1>[0 2 20 16]"),
    (r"(set mcp\.env\s+mcpForm\{0\}==2 mcpIntermediateSectionButtonsH\{0\}==0 \[0\] \+ \+ )\[mcp\.fxbyp mcp\.fxbyp\] \[0 mcp\.fxbyp\{3\}\] \* Scale (\?Layout##thisLayout##-verboseMcp\{0\} )\[0 6 20 32\] \[0 6 20 22\]",
     r"\g<1>[mcp.fx mcp.fx] [0 mcp.fx{3}] * Scale \g<2>[0 26 20 32] [0 26 20 22]"),
    (r"(set mcp\.phase\s+mcpForm\{0\}==2 mcpIntermediateSectionButtonsH\{0\}==0 \[0\] \+ \+ )\[mcp\.env mcp\.env\] \[0 mcp\.env\{3\}\] \* Scale \[0 4 20 16\]",
     r"\g<1>[centW{0} mcp.env] [0 mcp.env{3}] * Scale [-10 4 20 16]"),
    (r"(set mcpIntermediateSectionButtonsH\s+.*\* Scale !Layout##thisLayout##-verboseMcp\{0\} )92 102",
     r"\g<1>96 106"),
    # "Rate:" e il valore andavano a capo con il carattere Thak e la seconda riga usciva dalla
    # barra (richiesta dell'utente, 02/12/2026): la sezione con la manopola passa da 60 a 84 px
    (r"(set transSectionRateW\s+\+ transRateFaderWidth\{0\} transRateFaderWidth\{0\}>100 0 )60",
     r"\g<1>84"),
    (r"(\+ \+ \[trans\.rate\.fader trans\.rate\.fader\] \* Scale )\[0 0 60 36\]",
     r"\g<1>[0 0 84 36]"),
]

MCP_FOLDER_RAISE = """
; THAK: cartelle sollevate (la fascia in basso sta sopra agli altri fondi: dichiarata per prima)
custom mcp.custom.thakDropBg
	set mcp.custom.thakDropBg 				thakDrop{0}>0 - + [0 0 mcp.size{0} thakDrop{0} 0 1 0 1] * Scale [0 360] [0 thakDrop{0}] [0]
	set mcp.custom.thakDropBg.color 		[0 0 0 0 8 5 6 255]
custom mcp.custom.thakRaiseTop
	set mcp.custom.thakRaiseTop 			folderstate==1 + [0 0 mcp.size{0} 0] * Scale [0 0 0 2] [0]
	set mcp.custom.thakRaiseTop.color 		[0 0 0 0 255 236 222 120]
custom mcp.custom.thakRaiseShade
	set mcp.custom.thakRaiseShade 			folderstate==1 + [mcp.size{0} 0 0 0 0 0 0 1] * Scale [-3 0 3 360] [0]
	set mcp.custom.thakRaiseShade.color 	[0 0 0 0 0 0 0 170]
custom mcp.custom.thakRaiseLeft
	set mcp.custom.thakRaiseLeft 			folderstate==1 + [0 0 0 0 0 0 0 1] * Scale [0 0 1 360] [0]
	set mcp.custom.thakRaiseLeft.color 		[0 0 0 0 255 236 222 60]
custom mcp.custom.thakRaiseLit
	set mcp.custom.thakRaiseLit 			folderstate==1 + [0 0 mcp.size{0} 0 0 0 0 1] * Scale [0 0 0 360] [0]
	set mcp.custom.thakRaiseLit.color 		[0 0 0 0 255 255 255 18]

"""


def rtconfig_patch(text: str) -> str:
    """Modifiche al rtconfig del tema di default (oltre ai valori di partenza)."""
    import re
    text, n = re.subn(r"(set mcp\.custom\.mcpNameBg\.color[^\n]*\n)", lambda m: m.group(1) + MCP_NAME_FADE, text, count=1)
    if n != 1:
        raise SystemExit("rtconfig: riga mcp.custom.mcpNameBg.color non trovata")
    if text.count("custom mcp.custom.mcpSelBox") != 1:
        raise SystemExit("rtconfig: riga custom mcp.custom.mcpSelBox non trovata")
    text = text.replace("custom mcp.custom.mcpSelBox", MCP_FOLDER_RAISE + "custom mcp.custom.mcpSelBox", 1)
    text, n = re.subn(r"(set hAfterIndent[^\n]*\n)", lambda m: m.group(1) + MCP_FOLDER_DROP, text, count=1)
    if n != 1:
        raise SystemExit("rtconfig: riga set hAfterIndent non trovata")
    for pat, rp in FOLDER_DROP_PATCHES:
        text, n = re.subn(pat, rp, text, count=1)
        if n != 1:
            raise SystemExit(f"rtconfig: riga per le cartelle sollevate / Rate non trovata: {pat[:50]}")
    for pat, rp in SEL_LABEL_PATCHES:
        text, n = re.subn(pat, rp, text, count=1)
        if n != 1:
            raise SystemExit(f"rtconfig: riga del nome selezionato non trovata: {pat[:50]}")
    if SMART_INDENT_OLD not in text:
        raise SystemExit("rtconfig: riga del rientro delle cartelle non trovata (tema di default cambiato?)")
    text = text.replace(SMART_INDENT_OLD, SMART_INDENT_NEW)
    text = _fx_next_to_recarm(text)
    # parametro nuovo, accanto agli altri delle cartelle
    anchor = "define_parameter tcpfolderIndentSize"
    text = text.replace(anchor,
                        "define_parameter thakSmartIndent				'Thak - Rientro intelligente delle cartelle' 1 0 1\n" + anchor, 1)
    return text


def _mark_layout(name: str, img_dir: str | None, scale: float, color: tuple[int, int, int]) -> str:
    r, g, b = color
    head = f'Layout "{name}"' + (f' "{img_dir}"' if img_dir else "")
    return f"""{head}
drawTcp A {scale}
  set tcp.trackidx.color [{r} {g} {b}]
  set tcp.custom.sectionNumber.color [0 0 0 0 12 7 8 255]
  custom tcp.custom.thakMark
  set tcp.custom.thakMark ?supercollapsedH{{0}} [0] + + [tcp.custom.sectionNumber{{0}} 0 0 h] [tcp.custom.sectionNumber{{2}} 0 0 0] * Scale [-3 0 3 0]
  set tcp.custom.thakMark.color [0 0 0 0 {r} {g} {b} 255]
  front tcp.custom.thakMark
endLayout
"""


def _marks() -> str:
    tono, manca = rgb(T["nebula"]), rgb(T["fault"])
    out = ["", "#>------------------------- THAK: SEGNI SULLE TRACCE ------------------------------",
           "; Layout usati da 'Thak Skin - automatico': uguali al layout A, con il numero della",
           "; traccia e una lama di 3 px in ottone (preset di tono di Thak) o in fuoco (plugin mancante).", ""]
    for nm, c in (("Thak tono", tono), ("Thak mancante", manca)):
        out.append(_mark_layout(nm, None, 1, c))
        out.append(_mark_layout(f"150%_{nm}", "150", 1.5, c))
        out.append(_mark_layout(f"200%_{nm}", "200", 2, c))
    out.append("#<")
    return "\n".join(out) + "\n"


RTCONFIG_EXTRA = _marks()
