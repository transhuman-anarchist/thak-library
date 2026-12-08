"""Parti della console di Thak Show, rese come immagini (show/jsfx/thak_console/*.png).

Richiesta dell'utente (07/12/2026): "voglio che sembri una console reale, rendi tutto più realistico,
tridimensionale e usa anche fader riprendendo la grafica di thak skin". Un JSFX disegna solo rettangoli,
linee e archi: per la luce, le ombre morbide, il metallo spazzolato e la zigrinatura servono immagini,
come nei plugin professionali. Le rende questo script (in alta risoluzione, poi ridotte con LANCZOS);
il JSFX le incolla con gfx_blit (thak_ui.jsfx-inc).

Tutte a 2x: un punto della finestra = 2 pixel (nitide sugli schermi HiDPI, ridotte sugli altri).
Colori della skin (palette.json), rossi spenti come chiesto ("spegnendo un po' quei rossi molto accesi"):
il cremisi pieno resta solo per le spie accese.

    python skin/tools/draw_console.py
"""
from __future__ import annotations

import math
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "show" / "jsfx" / "thak_console"
K = 4            # sovracampionamento
RNG = np.random.default_rng(7)   # rumore sempre uguale: i PNG non cambiano a ogni build

# acciaio del cappuccio del fader della skin (draw_buttons.STEEL)
STEEL = [(0.00, "#F0E6DC"), (0.40, "#9C8A82"), (0.50, "#3A2C2C"), (0.56, "#24181A"),
         (0.66, "#6E5D58"), (1.00, "#BFAEA4")]


def hexrgb(h: str) -> np.ndarray:
    h = h.lstrip("#")
    return np.array([int(h[i:i + 2], 16) for i in (0, 2, 4)], np.float32)


def ramp(t: np.ndarray, stops) -> np.ndarray:
    px = [p for p, _ in stops]
    cs = np.array([hexrgb(c) for _, c in stops])
    return np.stack([np.interp(t, px, cs[:, i]) for i in range(3)], -1)


def rgba(arr3: np.ndarray, alpha: np.ndarray | float = 255) -> Image.Image:
    a = np.zeros(arr3.shape[:2] + (4,), np.uint8)
    a[..., :3] = np.clip(arr3, 0, 255)
    a[..., 3] = np.clip(alpha, 0, 255)
    return Image.fromarray(a, "RGBA")


def down(im: Image.Image, k: int = K) -> Image.Image:
    return im.resize((im.width // k, im.height // k), Image.LANCZOS)


def cut_poly(x0, y0, x1, y1, c):
    return [(x0 + c, y0), (x1, y0), (x1, y1 - c), (x1 - c, y1), (x0, y1), (x0, y0 + c)]


def shadow(size, poly_or_ellipse, blur, alpha=170, dy=0, ellipse=False):
    sh = Image.new("RGBA", size, (0, 0, 0, 0))
    d = ImageDraw.Draw(sh)
    if ellipse:
        x0, y0, x1, y1 = poly_or_ellipse
        d.ellipse([x0, y0 + dy, x1, y1 + dy], fill=(0, 0, 0, alpha))
    else:
        d.polygon([(x, y + dy) for x, y in poly_or_ellipse], fill=(0, 0, 0, alpha))
    return sh.filter(ImageFilter.GaussianBlur(blur))


# ------------------------------------------------------------------ manopola
def knob(frames: int = 65, cell: int = 104, diam: int = 76) -> Image.Image:
    """Striscia verticale di fotogrammi: gonna zigrinata nera, cappello antracite spazzolato a cerchi,
    indice osso inciso. La luce resta ferma (in alto a sinistra), girano zigrinatura e indice."""
    S = cell * K
    c = S / 2
    R = diam * K / 2
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32)
    dx, dy = xx - c, yy - c
    rr = np.hypot(dx, dy)
    ang = np.arctan2(dy, dx)
    # luce: dall'alto a sinistra
    lx, ly = -0.55, -0.83
    base = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    base.alpha_composite(shadow((S, S), [c - R, c - R, c + R, c + R], 3.2 * K, 200, 2.6 * K, ellipse=True))
    strip = Image.new("RGBA", (cell, cell * frames), (0, 0, 0, 0))
    skirt = rr <= R
    capR = R * 0.70
    cap = rr <= capR
    # normale della gonna (tronco di cono): più luce verso la luce
    nd = (dx * lx + dy * ly) / np.maximum(rr, 1)
    for i in range(frames):
        a = -0.75 * math.pi + 1.5 * math.pi * i / (frames - 1)   # 0 in alto, senso orario
        rot = ang - (a - math.pi / 2)
        # gonna: nero anodizzato con 36 creste
        ridge = 0.5 + 0.5 * np.cos(rot * 36)
        sk = 34 + 26 * nd + 18 * (ridge - 0.5) * (rr > capR + 2 * K)
        sk = np.stack([sk * 1.04, sk * 0.95, sk * 0.97], -1)
        # cappello: antracite con spazzolatura a cerchi e riflesso conico
        brushed = RNG.normal(0, 1, (S, S)).astype(np.float32)
        brushed = np.asarray(Image.fromarray(np.clip(brushed * 40 + 128, 0, 255).astype(np.uint8)).filter(
            ImageFilter.GaussianBlur(0.6 * K)), np.float32) - 128
        cone = 0.5 + 0.5 * np.cos(2 * (ang - math.atan2(ly, lx)))
        cv = 52 + 36 * cone + 0.10 * brushed + 22 * (-(dy / max(capR, 1)) * 0.5)
        capc = np.stack([cv * 1.03, cv * 0.97, cv * 0.98], -1)
        col = np.where(cap[..., None], capc, sk)
        alpha = np.where(skirt, 255, 0).astype(np.float32)
        im = base.copy()
        im.alpha_composite(rgba(col, alpha))
        d = ImageDraw.Draw(im)
        # filo di luce sul bordo del cappello e della gonna, ombra sul lato in basso
        d.arc([c - capR, c - capR, c + capR, c + capR], 200, 340, fill=(255, 245, 235, 70), width=int(0.8 * K))
        d.arc([c - capR, c - capR, c + capR, c + capR], 20, 160, fill=(0, 0, 0, 150), width=int(0.8 * K))
        d.ellipse([c - R, c - R, c + R, c + R], outline=(0, 0, 0, 230), width=int(0.7 * K))
        d.arc([c - R + K, c - R + K, c + R - K, c + R - K], 200, 320, fill=(255, 240, 230, 45), width=int(0.6 * K))
        # indice: solco scuro con filo osso, dal centro al bordo del cappello e sulla gonna
        ux, uy = math.sin(a), -math.cos(a)
        p0 = (c + ux * capR * 0.30, c + uy * capR * 0.30)
        p1 = (c + ux * (R - 2.5 * K), c + uy * (R - 2.5 * K))
        d.line([p0, p1], fill=(0, 0, 0, 200), width=int(3.4 * K))
        d.line([p0, p1], fill=(242, 234, 226, 255), width=int(2.0 * K))
        strip.alpha_composite(down(im), (0, i * cell))
    return strip


# ------------------------------------------------------------------ cappuccio del fader
def fader_cap(w: int = 56, h: int = 92) -> Image.Image:
    """Come il cappuccio del mixer della skin (acciaio, taglio a 45°, linea al centro), ma in 3D:
    faccia superiore spazzolata, fianchi in ombra, ombra morbida sul fondo. Margine per l'ombra."""
    m = 10
    W, H = (w + 2 * m) * K, (h + 2 * m) * K
    im = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    x0, y0, x1, y1 = m * K, m * K, (m + w) * K, (m + h) * K
    c = int(w * 0.16 * K)
    poly = cut_poly(x0, y0, x1, y1, c)
    im.alpha_composite(shadow((W, H), poly, 3 * K, 210, 4 * K))
    ys = np.arange(H, dtype=np.float32)
    t = np.clip((ys - y0) / (y1 - y0), 0, 1)
    col = ramp(t, STEEL)[:, None, :].repeat(W, 1)
    # spazzolatura orizzontale
    n = RNG.normal(0, 1, (H, 1)).astype(np.float32) * 6 + RNG.normal(0, 1, (H, W)).astype(np.float32) * 2
    col = col + n[..., None]
    # fianchi più scuri (smusso)
    xs = np.arange(W, dtype=np.float32)
    edge = np.clip(np.minimum(xs - x0, x1 - xs) / (5 * K), 0, 1)
    col = col * (0.55 + 0.45 * edge)[None, :, None]
    mask = Image.new("L", (W, H), 0)
    ImageDraw.Draw(mask).polygon(poly, fill=255)
    body = rgba(col)
    im.paste(body, (0, 0), mask)
    d = ImageDraw.Draw(im)
    d.line(poly + [poly[0]], fill=(8, 5, 6, 235), width=int(1.0 * K))
    d.line([(x0 + c + K, y0 + K), (x1 - 2 * K, y0 + K)], fill=(255, 250, 244, 140), width=int(0.8 * K))
    # scanalature e linea di lettura cremisi (spenta)
    mid = (y0 + y1) / 2
    for f in (-0.32, -0.22, 0.22, 0.32):
        yy = mid + f * (y1 - y0)
        d.line([(x0 + 0.2 * (x1 - x0), yy), (x1 - 0.2 * (x1 - x0), yy)], fill=(0, 0, 0, 140), width=int(1.2 * K))
        d.line([(x0 + 0.2 * (x1 - x0), yy + 1.2 * K), (x1 - 0.2 * (x1 - x0), yy + 1.2 * K)], fill=(255, 245, 235, 60), width=int(0.6 * K))
    d.rectangle([x0 + 0.08 * (x1 - x0), mid - 1.4 * K, x1 - 0.08 * (x1 - x0), mid + 1.4 * K], fill=(182, 36, 52, 255))
    return down(im)


# ------------------------------------------------------------------ tasti
# (alto, basso, telaio, filo di luce) — tasti della skin, con il cremisi spento
TASTI = {
    "spento": ("#3A2C30", "#1A1214", "#050304", 60),
    "sopra": ("#4A3A3F", "#22181B", "#050304", 80),
    "premuto": ("#160E10", "#2A1F22", "#050304", 0),
    "acceso": ("#A52234", "#5A0E19", "#1A0406", 90),
    "acceso_sopra": ("#B82B3E", "#68111D", "#1A0406", 110),
    "ottone": ("#D9B66C", "#8C6A32", "#2A1C08", 120),
    "pericolo": ("#A85A1C", "#5A2C0A", "#1A0C02", 90),
}


def tasto(stile: str, w: int = 160, h: int = 64) -> Image.Image:
    """Targhetta con il taglio, in 3D: faccia convessa (luce in alto, ombra in basso), smusso chiaro
    in alto e scuro in basso, filo di luce. Si usa in 3 fette (bordi fissi, centro stirato)."""
    top, bot, rim, hl = TASTI[stile]
    W, H = w * K, h * K
    im = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    c = int(10 * K)
    poly = cut_poly(0, 0, W - 1, H - 1, c)
    t = np.linspace(0, 1, H, dtype=np.float32)
    # faccia convessa: più luce nel terzo alto, poi scende
    tt = np.clip(t * 1.1 - 0.05, 0, 1) ** 0.8
    col = hexrgb(top)[None, :] + (hexrgb(bot) - hexrgb(top))[None, :] * tt[:, None]
    col = col[:, None, :].repeat(W, 1)
    n = RNG.normal(0, 1, (H, W)).astype(np.float32) * 1.6
    col = col + n[..., None]
    mask = Image.new("L", (W, H), 0)
    ImageDraw.Draw(mask).polygon(poly, fill=255)
    im.paste(rgba(col), (0, 0), mask)
    d = ImageDraw.Draw(im)
    if stile != "premuto":
        # smusso: due fili chiari in alto, due scuri in basso
        d.line(cut_poly(2 * K, 2 * K, W - 2 * K, H - 2 * K, c - K)[0:2], fill=(255, 245, 235, hl), width=int(1.2 * K))
        d.line([(2 * K, c + K), (c + K, 2 * K)], fill=(255, 245, 235, hl // 2), width=int(1.0 * K))
        d.line([(2 * K, H - 3 * K), (W - c - K, H - 3 * K)], fill=(0, 0, 0, 110), width=int(1.4 * K))
    else:
        d.line([(c, 2 * K), (W - 2 * K, 2 * K)], fill=(0, 0, 0, 160), width=int(2.0 * K))
    d.line(poly + [poly[0]], fill=tuple(int(v) for v in hexrgb(rim)) + (255,), width=int(1.0 * K))
    return down(im)


# ------------------------------------------------------------------ LED
def led(colore: str | None, size: int = 36) -> Image.Image:
    """LED in una ghiera nera: spento = vetro scuro; acceso = colore, alone e riflesso."""
    S = size * K
    c = S / 2
    im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    r_ring, r_led = 7.5 * K, 5.2 * K
    if colore:
        glow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
        g = hexrgb(colore)
        ImageDraw.Draw(glow).ellipse([c - 13 * K, c - 13 * K, c + 13 * K, c + 13 * K], fill=(int(g[0]), int(g[1]), int(g[2]), 110))
        im.alpha_composite(glow.filter(ImageFilter.GaussianBlur(4 * K)))
    d = ImageDraw.Draw(im)
    d.ellipse([c - r_ring, c - r_ring + K, c + r_ring, c + r_ring + K], fill=(0, 0, 0, 160))
    d.ellipse([c - r_ring, c - r_ring, c + r_ring, c + r_ring], fill=(18, 13, 14, 255), outline=(70, 60, 62, 255), width=int(0.6 * K))
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32)
    rr = np.hypot(xx - c, yy - c)
    t = np.clip(np.hypot(xx - (c - 1.5 * K), yy - (c - 1.8 * K)) / r_led, 0, 1)
    if colore:
        g = hexrgb(colore)
        col = g[None, None, :] * (1.15 - 0.45 * t[..., None]) + 60 * (1 - t[..., None]) ** 3
    else:
        col = np.stack([40 - 18 * t, 22 - 12 * t, 24 - 12 * t], -1)
    im.alpha_composite(rgba(col, np.where(rr <= r_led, 255, 0)))
    d = ImageDraw.Draw(im)
    d.ellipse([c - 2.8 * K, c - 3.6 * K, c - 0.4 * K, c - 1.6 * K], fill=(255, 255, 255, 150 if colore else 40))
    return down(im)


# ------------------------------------------------------------------ vite e metallo
def vite(size: int = 28) -> Image.Image:
    """Vite a testa esagonale incassata (angoli delle piastre)."""
    S = size * K
    c = S / 2
    im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    R = 9 * K
    d.ellipse([c - R - K, c - R - K, c + R + K, c + R + K], fill=(4, 3, 3, 255))
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32)
    rr = np.hypot(xx - c, yy - c)
    t = np.clip(((yy - (c - R)) / (2 * R)), 0, 1)
    col = ramp(t, [(0, "#B8ABA4"), (0.45, "#6E625E"), (0.55, "#3A3030"), (1, "#8C807A")])
    im.alpha_composite(rgba(col, np.where(rr <= R, 255, 0)))
    d = ImageDraw.Draw(im)
    hexr = 4.2 * K
    pts = [(c + hexr * math.cos(math.pi / 6 + i * math.pi / 3), c + hexr * math.sin(math.pi / 6 + i * math.pi / 3)) for i in range(6)]
    d.polygon(pts, fill=(14, 10, 10, 255))
    d.line(pts[3:6], fill=(255, 245, 235, 70), width=int(0.6 * K))
    d.ellipse([c - R, c - R, c + R, c + R], outline=(0, 0, 0, 200), width=int(0.6 * K))
    return down(im)


def metallo(size: int = 512) -> Image.Image:
    """Piastra in alluminio anodizzato scuro, spazzolato in orizzontale (si ripete senza giunte)."""
    S = size
    rows = RNG.normal(0, 1, (S, 1)).astype(np.float32)
    rows = np.convolve(np.concatenate([rows[-8:, 0], rows[:, 0], rows[:8, 0]]), np.ones(5) / 5, "same")[8:-8][:, None]
    streak = RNG.normal(0, 1, (S, S)).astype(np.float32)
    # strisce lunghe: rumore sfocato solo in orizzontale (con giro, per ripetersi)
    big = np.concatenate([streak, streak, streak], 1)
    kern = np.ones(61, np.float32) / 61
    streak = np.apply_along_axis(lambda r: np.convolve(r, kern, "same"), 1, big)[:, S:2 * S]
    v = 30 + rows * 1.8 + streak * 9 + RNG.normal(0, 1, (S, S)).astype(np.float32) * 1.2
    col = np.stack([v * 1.06, v * 0.92, v * 0.95], -1)
    return rgba(col)


def build() -> list[Path]:
    OUT.mkdir(parents=True, exist_ok=True)
    parti = {
        "manopola.png": knob(),
        "cappuccio.png": fader_cap(),
        "vite.png": vite(),
        "metallo.png": metallo(),
        "led_spento.png": led(None),
        "led_rosso.png": led("#E03A4C"),
        "led_ottone.png": led("#E6C277"),
    }
    # tasti: una striscia verticale, nell'ordine di thak_ui.jsfx-inc (TU_T_*)
    ordine = ["spento", "sopra", "premuto", "acceso", "acceso_sopra", "ottone", "pericolo"]
    strip = Image.new("RGBA", (160, 64 * len(ordine)), (0, 0, 0, 0))
    for i, s in enumerate(ordine):
        strip.alpha_composite(tasto(s), (0, i * 64))
    parti["tasti.png"] = strip
    fatti = []
    for nome, im in parti.items():
        p = OUT / nome
        im.save(p, "PNG", optimize=True)
        fatti.append(p)
    return fatti


if __name__ == "__main__":
    for p in build():
        print(p.relative_to(ROOT), Image.open(p).size, p.stat().st_size)
