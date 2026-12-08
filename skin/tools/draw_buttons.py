"""Pulsanti, manopole e fader della skin Thak, ridisegnati da zero.

Richiesta dell'utente (02/12/2026): "rifai anche i pulsanti di REAPER base, dando priorità a
leggibilità, professionalità e concordanza con la palette di Thak"; "la manopola del fader è troppo grossa".

Regole (THAK-LIBRARY_design.md):
- targhette con il taglio a 45° in alto a sinistra e in basso a destra, niente angoli tondi;
- etichette in Big Shoulders Display maiuscolo (come le scritte di Thak);
- telaio sottile in --line, che si scalda in hover; cremisi = acceso/azione, ottone = solo;
- dettagli piccoli e quieti: un filo di luce in alto, un'ombra di 1 px in basso.

Ogni immagine conserva dimensioni, riquadri (riposo, hover, premuto) e i segni magenta di REAPER.
"""
from __future__ import annotations

import io
import json
import math
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[1]
T = json.loads((ROOT / "palette.json").read_text(encoding="utf-8"))["token"]
FONTS = ROOT / "dist" / "fonts"


def rgb(h: str, a: int = 255) -> tuple[int, int, int, int]:
    h = h.lstrip("#")
    return int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), a


def png(im: Image.Image) -> bytes:
    b = io.BytesIO()
    im.save(b, "PNG", optimize=True)
    return b.getvalue()


def font(size: int, weight: int = 800) -> ImageFont.FreeTypeFont:
    path = FONTS / f"big-shoulders-display-{weight}.ttf"
    if not path.exists():
        import fonts as F  # skin/tools/fonts.py
        F.build()
    return ImageFont.truetype(str(path), size)


def marker_mask(a: np.ndarray) -> np.ndarray:
    pink = (a[..., 0] == 255) & (a[..., 1] == 0) & (a[..., 2] == 255) & (a[..., 3] > 0)
    yel = (a[..., 0] == 255) & (a[..., 1] == 255) & (a[..., 2] == 0) & (a[..., 3] > 0)
    border = np.zeros(pink.shape, bool)
    border[0, :] = border[-1, :] = border[:, 0] = border[:, -1] = True
    return pink | (yel & border)


# ------------------------------------------------------------------ stili
# (fondo alto, fondo basso, telaio, testo) per riposo / hover / premuto
OFF = [
    (T["plate"], "#140B0D", T["line"], T["ash"]),
    ("#24141A", "#170C0F", T["lineHi"], T["bone"]),
    ("#0E0708", "#140B0D", T["lineHi"], T["bone"]),
]
DIM = [  # FX senza effetti: si vede, ma non chiama
    (T["plate"], "#140B0D", T["line"], T["dust"]),
    ("#24141A", "#170C0F", T["lineHi"], T["ash"]),
    ("#0E0708", "#140B0D", T["lineHi"], T["ash"]),
]
FORGE = [  # --g-forge: cremisi forgiato
    ("#F0213B", "#8E0E1E", "#FF4152", T["bone"]),
    ("#FF4152", "#A0101F", "#FF6B78", "#FFFFFF"),
    ("#B50F24", "#7A0C1A", "#FF4152", T["bone"]),
]
# FX più marcato e leggibile (richiesta dell'utente, 02/12/2026): lettere più grandi e chiare,
# telaio cremisi quando sulla traccia ci sono effetti
FX_ON = [
    ("#2C1317", "#170A0D", T["signal"], T["bone"]),
    ("#3A161C", "#1C0B0F", T["signalHi"], "#FFFFFF"),
    ("#12080A", "#1C0B0F", T["signal"], T["bone"]),
]
FX_EMPTY = [
    (T["plate"], "#140B0D", T["lineHi"], "#D9CBC1"),
    ("#24141A", "#170C0F", T["signal"], T["bone"]),
    ("#0E0708", "#140B0D", T["signal"], T["bone"]),
]
FX_BYPASS = [
    (T["plate"], "#140B0D", T["fault"], T["ash"]),
    ("#24141A", "#170C0F", T["fault"], T["bone"]),
    ("#0E0708", "#140B0D", T["fault"], T["bone"]),
]
BRASS = [
    ("#E6C277", "#9C7A3C", "#F2D79A", T["void"]),
    ("#F2D18A", "#AE8946", "#FFE7B5", T["void"]),
    ("#C9A45C", "#856632", "#F2D79A", T["void"]),
]


def cut_poly(x0, y0, x1, y1, c):
    return [(x0 + c, y0), (x1, y0), (x1, y1 - c), (x1 - c, y1), (x0, y1), (x0, y0 + c)]


def plate(im: Image.Image, box, style, k: int):
    """Targhetta con taglio a 45°, gradiente verticale, telaio, filo di luce. box in px finali."""
    x0, y0, x1, y1 = [v * k for v in box]
    w, h = x1 - x0, y1 - y0
    c = max(2 * k, round(min(w, h) * 0.22))
    top, bot, rim, _ = style
    # gradiente
    grad = Image.new("RGBA", im.size, (0, 0, 0, 0))
    ga = np.zeros((im.size[1], im.size[0], 4), np.float32)
    t = np.clip((np.arange(im.size[1]) - y0) / max(1, h), 0, 1)[:, None]
    a_top, a_bot = np.array(rgb(top), np.float32), np.array(rgb(bot), np.float32)
    ga[...] = (a_top + (a_bot - a_top) * t[..., None])
    grad = Image.fromarray(ga.astype(np.uint8), "RGBA")
    mask = Image.new("L", im.size, 0)
    ImageDraw.Draw(mask).polygon(cut_poly(x0, y0, x1 - 1, y1 - 1, c), fill=255)
    im.paste(grad, (0, 0), mask)
    d = ImageDraw.Draw(im)
    d.line(cut_poly(x0, y0, x1 - 1, y1 - 1, c) + [(x0 + c, y0)], fill=rgb(rim), width=k)
    # filo di luce sotto il bordo alto (dettaglio quieto)
    hl = rgb(T["bone"], 34)
    d.line([(x0 + c + k, y0 + k), (x1 - 2 * k, y0 + k)], fill=hl, width=k)


def label(im: Image.Image, box, text, color, size, weight: int = 800):
    x0, y0, x1, y1 = box
    f = font(size, weight)
    d = ImageDraw.Draw(im)
    tb = d.textbbox((0, 0), text, font=f)
    tw, th = tb[2] - tb[0], tb[3] - tb[1]
    d.text((x0 + (x1 - x0 - tw) / 2 - tb[0], y0 + (y1 - y0 - th) / 2 - tb[1]), text, font=f, fill=rgb(color))


def frames_of(a: np.ndarray, inset: int, n: int = 3, full: bool = False):
    H, W = a.shape[:2]
    fw = (W - 2 * inset) // n
    out = []
    for f in range(n):
        x0 = inset + f * fw
        sub = a[:, x0:x0 + fw, 3] > 40
        rows = np.nonzero(sub.sum(1) >= (1 if full else fw * 0.6))[0]
        if len(rows) == 0:
            out.append(None)
            continue
        out.append((x0, int(rows.min()), x0 + fw, int(rows.max()) + 1))
    return out


def button(data: bytes, text: str | None, styles, glyph=None, led: str | None = None, full: bool = False,
           text_k: float = 0.66, weight: int = 800) -> bytes:
    src = Image.open(io.BytesIO(data)).convert("RGBA")
    a = np.asarray(src)
    keep = marker_mask(a)
    if not (a[..., 3][~keep] > 40).any():
        return data                       # immagine vuota nell'originale: resta vuota
    inset = 1 if keep.any() else 0
    W, H = src.size
    k = 4
    big = Image.new("RGBA", (W * k, H * k), (0, 0, 0, 0))
    boxes = frames_of(a, inset, full=full)
    for f, box in enumerate(boxes):
        if box:
            plate(big, box, styles[f], k)
    out = big.resize((W, H), Image.LANCZOS)
    for f, box in enumerate(boxes):
        if not box:
            continue
        x0, y0, x1, y1 = box
        h = y1 - y0
        col = styles[f][3]
        if text:
            label(out, (x0, y0, x1, y1 - max(1, h // 14)), text, col, max(8, round(h * text_k)), weight)
        if glyph:
            glyph(out, box, f)
        if led:
            s = max(2, round(h * 0.14))
            ImageDraw.Draw(out).rectangle([x1 - s - max(2, h // 7), y0 + max(2, h // 7),
                                           x1 - 1 - max(2, h // 7), y0 + max(2, h // 7) + s - 1], fill=rgb(led))
    o = np.asarray(out).copy()
    o[keep] = a[keep]
    return png(Image.fromarray(o, "RGBA"))


# ------------------------------------------------------------------ registrazione
def rec_glyph(on: bool):
    def g(im: Image.Image, box, f):
        x0, y0, x1, y1 = box
        cx, cy = (x0 + x1) / 2, (y0 + y1) / 2 - 0.5
        r = (y1 - y0) * 0.24
        k = 4
        lay = Image.new("RGBA", (im.width * k, im.height * k), (0, 0, 0, 0))
        d = ImageDraw.Draw(lay)
        if on:
            glow = Image.new("RGBA", lay.size, (0, 0, 0, 0))
            ImageDraw.Draw(glow).ellipse([(cx - r * 1.9) * k, (cy - r * 1.9) * k, (cx + r * 1.9) * k, (cy + r * 1.9) * k],
                                         fill=rgb(T["signal"], 120 if f == 1 else 80))
            lay.alpha_composite(glow.filter(ImageFilter.GaussianBlur(r * k * 0.6)))
            d.ellipse([(cx - r) * k, (cy - r) * k, (cx + r) * k, (cy + r) * k],
                      fill=rgb(T["signalHi"] if f == 1 else T["signal"]))
        else:
            d.ellipse([(cx - r) * k, (cy - r) * k, (cx + r) * k, (cy + r) * k],
                      outline=rgb(T["signal"] if f > 0 else "#7A1A24"), width=max(k, round(r * k * 0.32)))
        im.alpha_composite(lay.resize(im.size, Image.LANCZOS))
    return g


def rec_button(data: bytes, on: bool) -> bytes:
    styles = [(T["plate"], "#140B0D", "#5E2026" if on else T["line"], T["ash"]),
              ("#24141A", "#170C0F", T["signal"] if on else T["lineHi"], T["bone"]),
              ("#0E0708", "#140B0D", T["signal"], T["bone"])]
    return button(data, None, styles, glyph=rec_glyph(on))


# ------------------------------------------------------------------ manopole
STEEL = [(0.00, "#F0E6DC"), (0.40, "#9C8A82"), (0.50, "#3A2C2C"), (0.56, "#24181A"),
         (0.66, "#6E5D58"), (1.00, "#BFAEA4")]


def steel_disc(size: int, diameter: float, k: int = 6) -> Image.Image:
    S = size * k
    im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    r = diameter * k / 2
    cx = cy = S / 2
    ys = np.arange(S)
    t = np.clip((ys - (cy - r)) / (2 * r), 0, 1)
    px = [p for p, _ in STEEL]
    cs = np.array([rgb(c)[:3] for _, c in STEEL], np.float32)
    col = np.stack([np.interp(t, px, cs[:, i]) for i in range(3)], -1)
    arr = np.zeros((S, S, 4), np.uint8)
    arr[..., :3] = col[:, None, :].astype(np.uint8)
    arr[..., 3] = 255
    disc = Image.fromarray(arr, "RGBA")
    mask = Image.new("L", (S, S), 0)
    md = ImageDraw.Draw(mask)
    md.ellipse([cx - r, cy - r, cx + r, cy + r], fill=255)
    # ombra sotto il disco
    sh = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    ImageDraw.Draw(sh).ellipse([cx - r, cy - r + k, cx + r, cy + r + k], fill=(0, 0, 0, 150))
    im.alpha_composite(sh.filter(ImageFilter.GaussianBlur(k * 0.8)))
    im.paste(disc, (0, 0), mask)
    d = ImageDraw.Draw(im)
    d.ellipse([cx - r, cy - r, cx + r, cy + r], outline=rgb(T["void"], 220), width=k)
    # cappello scuro al centro: la manopola resta discreta
    r2 = r * 0.62
    d.ellipse([cx - r2, cy - r2, cx + r2, cy + r2], fill=rgb("#1B1113"), outline=rgb("#3A2C2C"), width=k)
    return im.resize((size, size), Image.LANCZOS)


KNOB_DIAMETER = 0.62   # frazione del riquadro (il default di REAPER riempie quasi tutto)


def knob_body(data: bytes) -> bytes:
    src = Image.open(io.BytesIO(data)).convert("RGBA")
    W, H = src.size
    side = min(W, H)
    disc = steel_disc(side, side * KNOB_DIAMETER)
    out = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    out.alpha_composite(disc, ((W - side) // 2, (H - side) // 2))
    a = np.asarray(src)
    keep = marker_mask(a)
    o = np.asarray(out).copy()
    o[keep] = a[keep]
    return png(Image.fromarray(o, "RGBA"))


def knob_stack(data: bytes) -> bytes:
    """Striscia verticale di fotogrammi quadrati con il solo indicatore: si legge l'angolo
    di ogni fotogramma dall'originale e si rimette un trattino cremisi sul disco più piccolo."""
    src = Image.open(io.BytesIO(data)).convert("RGBA")
    W, H = src.size
    n = H // W
    a = np.asarray(src).astype(np.float32)
    out = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    k = 6
    for i in range(n):
        fr = a[i * W:(i + 1) * W]
        al = fr[..., 3]
        ys, xs = np.nonzero(al > 40)
        if len(xs) == 0:
            continue
        cx0 = cy0 = (W - 1) / 2
        mx, my = (xs * al[ys, xs]).sum() / al[ys, xs].sum(), (ys * al[ys, xs]).sum() / al[ys, xs].sum()
        ang = math.atan2(my - cy0, mx - cx0)
        r = W * KNOB_DIAMETER / 2
        lay = Image.new("RGBA", (W * k, W * k), (0, 0, 0, 0))
        d = ImageDraw.Draw(lay)
        c = (W * k / 2, W * k / 2)
        p0 = (c[0] + math.cos(ang) * r * 0.30 * k, c[1] + math.sin(ang) * r * 0.30 * k)
        p1 = (c[0] + math.cos(ang) * r * 0.92 * k, c[1] + math.sin(ang) * r * 0.92 * k)
        d.line([p0, p1], fill=rgb(T["signalHi"]), width=max(k, round(W * 0.09 * k)))
        out.alpha_composite(lay.resize((W, W), Image.LANCZOS), (0, i * W))
    return png(out)


# ------------------------------------------------------------------ fader del mixer
def mixer_thumb(data: bytes) -> bytes:
    """Cappuccio del fader più snello (2/3 dell'originale), acciaio cromato, linea cremisi.
    I segni magenta sulla colonna destra (margini alto/basso) si riscalano in proporzione."""
    src = Image.open(io.BytesIO(data)).convert("RGBA")
    W0, H0 = src.size
    a0 = np.asarray(src)
    pink_col = (a0[:, -1, 0] == 255) & (a0[:, -1, 1] == 0) & (a0[:, -1, 2] == 255)
    top_m = int(np.argmax(~pink_col)) if pink_col[0] else 0
    bot_m = int(np.argmax(~pink_col[::-1])) if pink_col[-1] else 0
    s = 0.70
    W, H = max(10, round((W0 - 1) * s) + 1), max(20, round(H0 * s))
    tm, bm = max(1, round(top_m * s)), max(1, round(bot_m * s))
    k = 6
    im = Image.new("RGBA", (W * k, H * k), (0, 0, 0, 0))
    bw = (W - 1) * k
    y0, y1 = tm * k, (H - max(1, bm // 2)) * k
    # ombra
    sh = Image.new("RGBA", im.size, (0, 0, 0, 0))
    ImageDraw.Draw(sh).rectangle([k, y0 + 2 * k, bw - k, y1], fill=(0, 0, 0, 170))
    im.alpha_composite(sh.filter(ImageFilter.GaussianBlur(k)))
    # corpo in acciaio con taglio a 45°
    body_h = y1 - y0 - 2 * k
    ys = np.arange(H * k)
    t = np.clip((ys - y0) / max(1, body_h), 0, 1)
    px = [p for p, _ in STEEL]
    cs = np.array([rgb(c)[:3] for _, c in STEEL], np.float32)
    col = np.stack([np.interp(t, px, cs[:, i]) for i in range(3)], -1)
    arr = np.zeros((H * k, W * k, 4), np.uint8)
    arr[..., :3] = col[:, None, :].astype(np.uint8)
    arr[..., 3] = 255
    mask = Image.new("L", im.size, 0)
    c = round(bw * 0.18)
    ImageDraw.Draw(mask).polygon(cut_poly(0, y0, bw - 1, y0 + body_h, c), fill=255)
    im.paste(Image.fromarray(arr, "RGBA"), (0, 0), mask)
    d = ImageDraw.Draw(im)
    d.line(cut_poly(0, y0, bw - 1, y0 + body_h, c) + [(c, y0)], fill=rgb(T["void"], 230), width=k)
    # scanalature e linea cremisi al centro
    mid = y0 + body_h / 2
    for dy in (-0.30, -0.18, 0.18, 0.30):
        yy = mid + dy * body_h
        d.line([(bw * 0.22, yy), (bw * 0.78, yy)], fill=rgb(T["void"], 120), width=k)
    d.rectangle([bw * 0.10, mid - k, bw * 0.90, mid + k], fill=rgb(T["signal"]))
    out = im.resize((W, H), Image.LANCZOS)
    o = np.asarray(out).copy()
    pink = np.array([255, 0, 255, 255], np.uint8)
    o[:tm, -1] = pink
    o[H - bm:, -1] = pink
    return png(Image.fromarray(o, "RGBA"))


# ------------------------------------------------------------------ targhetta del nome (TCP)
def label_plate(data: bytes, selected: bool) -> bytes:
    """tcp_labelBlock_bg(_sel): immagine a 9 fette (segni sul bordo). Al posto della pillola
    arrotondata, una targhetta con il taglio a 45° dentro gli angoli fissi; selezionata: cremisi scuro."""
    src = Image.open(io.BytesIO(data)).convert("RGBA")
    a = np.asarray(src)
    keep = marker_mask(a)
    W, H = src.size
    k = 4
    big = Image.new("RGBA", (W * k, H * k), (0, 0, 0, 0))
    if selected:
        style = ("#3A1219", "#24090E", T["signal"], T["bone"])
    else:
        style = ("#120A0B", "#0A0607", "#2A1518", T["bone"])
    plate(big, (1, 1, W - 1, H - 1), style, k)
    out = big.resize((W, H), Image.LANCZOS)
    o = np.asarray(out).copy()
    o[keep] = a[keep]
    return png(Image.fromarray(o, "RGBA"))


# ------------------------------------------------------------------ trasporto
def _poly_glyph(points_fn, color_fn):
    def g(im: Image.Image, box, f):
        x0, y0, x1, y1 = box
        k = 6
        lay = Image.new("RGBA", (im.width * k, im.height * k), (0, 0, 0, 0))
        d = ImageDraw.Draw(lay)
        cx, cy, s = (x0 + x1) / 2, (y0 + y1) / 2, (y1 - y0) * 0.34
        for shape, pts in points_fn(cx, cy, s):
            pts = [(x * k, y * k) for x, y in pts]
            if shape == "poly":
                d.polygon(pts, fill=rgb(color_fn(f)))
            elif shape == "rect":
                (ax, ay), (bx, by) = pts[0], pts[1]
                d.rectangle([min(ax, bx), min(ay, by), max(ax, bx), max(ay, by)], fill=rgb(color_fn(f)))
            elif shape == "dot":
                d.ellipse([pts[0], pts[1]], fill=rgb(color_fn(f)))
            elif shape == "ring":
                d.ellipse([pts[0], pts[1]], outline=rgb(color_fn(f)), width=max(k, round(s * k * 0.28)))
            elif shape == "line":
                d.line(pts, fill=rgb(color_fn(f)), width=max(k, round(s * k * 0.26)), joint="curve")
        im.alpha_composite(lay.resize(im.size, Image.LANCZOS))
    return g


def g_play(cx, cy, s):
    return [("poly", [(cx - s * 0.7, cy - s), (cx + s * 0.95, cy), (cx - s * 0.7, cy + s)])]


def g_stop(cx, cy, s):
    return [("rect", [(cx - s * 0.75, cy - s * 0.75), (cx + s * 0.75, cy + s * 0.75)])]


def g_pause(cx, cy, s):
    return [("rect", [(cx - s * 0.75, cy - s * 0.8), (cx - s * 0.2, cy + s * 0.8)]),
            ("rect", [(cx + s * 0.2, cy - s * 0.8), (cx + s * 0.75, cy + s * 0.8)])]


def g_rec(cx, cy, s):
    return [("dot", [(cx - s * 0.8, cy - s * 0.8), (cx + s * 0.8, cy + s * 0.8)])]


def g_rec_off(cx, cy, s):
    return [("ring", [(cx - s * 0.8, cy - s * 0.8), (cx + s * 0.8, cy + s * 0.8)])]


def g_repeat(cx, cy, s):
    w, h = s * 1.0, s * 0.62
    return [("line", [(cx + w * 0.55, cy - h), (cx - w, cy - h), (cx - w, cy + h * 0.3)]),
            ("line", [(cx - w * 0.55, cy + h), (cx + w, cy + h), (cx + w, cy - h * 0.3)]),
            ("poly", [(cx + w * 0.35, cy - h * 1.6), (cx + w * 0.95, cy - h), (cx + w * 0.35, cy - h * 0.4)]),
            ("poly", [(cx - w * 0.35, cy + h * 1.6), (cx - w * 0.95, cy + h), (cx - w * 0.35, cy + h * 0.4)])]


def g_home(cx, cy, s):
    return [("rect", [(cx - s * 0.95, cy - s * 0.75), (cx - s * 0.7, cy + s * 0.75)]),
            ("poly", [(cx - s * 0.6, cy), (cx + s * 0.15, cy - s * 0.75), (cx + s * 0.15, cy + s * 0.75)]),
            ("poly", [(cx + s * 0.1, cy), (cx + s * 0.85, cy - s * 0.75), (cx + s * 0.85, cy + s * 0.75)])]


def g_end(cx, cy, s):
    return [(sh, [(2 * cx - x, y) for x, y in pts]) for sh, pts in g_home(cx, cy, s)]


def g_prev(cx, cy, s):
    return [("rect", [(cx - s * 0.75, cy - s * 0.75), (cx - s * 0.5, cy + s * 0.75)]),
            ("poly", [(cx - s * 0.4, cy), (cx + s * 0.7, cy - s * 0.75), (cx + s * 0.7, cy + s * 0.75)])]


def g_next(cx, cy, s):
    return [(sh, [(2 * cx - x, y) for x, y in pts]) for sh, pts in g_prev(cx, cy, s)]


def _col(normal, hover, pressed):
    return lambda f: (normal, hover, pressed)[f]


QUIET = _col(T["ash"], T["bone"], T["bone"])
LIT = _col(T["signal"], T["signalHi"], T["signal"])
LIT_STYLE = [(T["plate"], "#140B0D", T["lineHi"], T["bone"]),
             ("#24141A", "#170C0F", T["signal"], T["bone"]),
             ("#0E0708", "#140B0D", T["signal"], T["bone"])]

TRANSPORT = {
    "transport_play_ol.png": (g_play, OFF, QUIET),
    "transport_play_on.png": (g_play, LIT_STYLE, LIT),
    "transport_stop.png": (g_stop, OFF, QUIET),
    "transport_pause.png": (g_pause, OFF, QUIET),
    "transport_pause_on.png": (g_pause, LIT_STYLE, LIT),
    "transport_record_ol.png": (g_rec_off, OFF, _col("#9A1A26", T["signal"], T["signal"])),
    "transport_record_on.png": (g_rec, FORGE, _col(T["bone"], "#FFFFFF", T["bone"])),
    "transport_repeat_off.png": (g_repeat, OFF, QUIET),
    "transport_repeat_on.png": (g_repeat, LIT_STYLE, LIT),
    "transport_home.png": (g_home, OFF, QUIET),
    "transport_end.png": (g_end, OFF, QUIET),
    "transport_previous.png": (g_prev, OFF, QUIET),
    "transport_next.png": (g_next, OFF, QUIET),
}


# ------------------------------------------------------------------ automazione, ROUTE, fase, monitor
# Ridisegnati nello stesso stile (richiesta dell'utente, 02/12/2026): targhetta tagliata, testo in
# Big Shoulders. I modi di automazione restano distinti ma con colori Thak (niente verde acqua né rosa):
# TRIM ferro, READ ottone, WRITE cremisi, TOUCH fuoco, LATCH giallo, PREVIEW cenere.
ENV_MODES = {
    "": ("TRIM", T["ash"]), "read": ("READ", T["nebula"]), "write": ("WRITE", T["signalHi"]),
    "touch": ("TOUCH", T["fault"]), "latch": ("LATCH", T["warn"]), "preview": ("PREV", T["ash"]),
}


def _styled(rim: str, text: str):
    return [(T["plate"], "#140B0D", rim, text),
            ("#24141A", "#170C0F", rim, "#FFFFFF"),
            ("#0E0708", "#140B0D", rim, text)]


def uniform_frames(a: np.ndarray, inset: int, n: int = 3):
    H, W = a.shape[:2]
    fw = (W - 2 * inset) // n
    return [(inset + f * fw, inset, inset + (f + 1) * fw, H - inset) for f in range(n)]


def paint_frames(data: bytes, styles, content, pad: int = 1) -> bytes:
    """Targhette su fotogrammi uniformi; content(im, box, f, color) disegna dentro ogni targhetta."""
    src = Image.open(io.BytesIO(data)).convert("RGBA")
    a = np.asarray(src)
    keep = marker_mask(a)
    if not (a[..., 3][~keep] > 40).any():
        return data
    inset = 1 if keep.any() else 0
    W, H = src.size
    k = 4
    big = Image.new("RGBA", (W * k, H * k), (0, 0, 0, 0))
    boxes = uniform_frames(a, inset)
    for f, (x0, y0, x1, y1) in enumerate(boxes):
        if styles:
            plate(big, (x0 + pad, y0 + pad, x1 - pad, y1 - pad), styles[f], k)
    out = big.resize((W, H), Image.LANCZOS)
    for f, (x0, y0, x1, y1) in enumerate(boxes):
        content(out, (x0 + pad, y0 + pad, x1 - pad, y1 - pad), f, styles[f][3] if styles else None)
    o = np.asarray(out).copy()
    o[keep] = a[keep]
    return png(Image.fromarray(o, "RGBA"))


def _vector(im: Image.Image, box, color, shapes):
    """shapes(x0, y0, x1, y1) -> [(tipo, punti, spessore)] disegnati a 6x e ridotti."""
    k = 6
    lay = Image.new("RGBA", (im.width * k, im.height * k), (0, 0, 0, 0))
    d = ImageDraw.Draw(lay)
    for kind, pts, wd in shapes(*box):
        P = [(q[0] * k, q[1] * k) for q in pts if len(q) == 2]
        if kind == "line":
            d.line(P, fill=rgb(color), width=max(k, round(wd * k)), joint="curve")
        elif kind == "dot":
            (cx, cy), r = pts[0], wd
            d.ellipse([(cx - r) * k, (cy - r) * k, (cx + r) * k, (cy + r) * k], fill=rgb(color))
        elif kind == "ring":
            (cx, cy), r = pts[0], pts[1][0]
            d.ellipse([(cx - r) * k, (cy - r) * k, (cx + r) * k, (cy + r) * k], outline=rgb(color), width=max(k, round(wd * k)))
        elif kind == "poly":
            d.polygon(P, fill=rgb(color))
    im.alpha_composite(lay.resize(im.size, Image.LANCZOS))


def _env_shape(x0, y0, x1, y1):
    w, h = x1 - x0, y1 - y0
    p = [(x0, y1 - h * 0.25), (x0 + w * 0.5, y0 + h * 0.2), (x1, y1 - h * 0.25)]
    t = max(1.0, h / 8)
    return [("line", p, 1.1 * t)] + [("dot", [q], 1.5 * t) for q in p]


def env_button(name: str, data: bytes) -> bytes:
    mode = name.split("_env")[1].replace("_ol.png", "").replace(".png", "").strip("_")
    text, col = ENV_MODES.get(mode, ENV_MODES[""])
    styles = _styled(T["line"] if mode in ("", "preview") else col, col)
    mixer = name.startswith("mcp_")

    def content(im, box, f, c):
        x0, y0, x1, y1 = box
        if mixer:   # nel mixer REAPER lo stringe a 20×22: solo il glifo, il modo si legge dal colore
            w, h = x1 - x0, y1 - y0
            _vector(im, (x0 + w * 0.2, y0 + h * 0.32, x1 - w * 0.2, y1 - h * 0.32), c, _env_shape)
        else:       # glifo a sinistra, nome a destra (misure per 20 px di altezza)
            u = (y1 - y0) / 20
            _vector(im, (x0 + 4 * u, y0 + 6 * u, x0 + 13 * u, y1 - 6 * u), c, _env_shape)
            label(im, (x0 + round(14 * u), y0, x1 - round(2 * u), y1 - 1), text, c, round(12 * u), 800)
    return paint_frames(data, styles, content)


def io_button(name: str, data: bytes) -> bytes:
    base = name.replace("_ol.png", "").replace(".png", "")
    sends, recvs, dis = "_s" in base[6:], "_r" in base[6:], base.endswith("_dis")
    styles = _styled(T["fault"] if dis else T["line"], T["dust"] if dis else T["ash"])
    mixer = name.startswith("mcp_")

    def content(im, box, f, c):
        x0, y0, x1, y1 = box
        d = ImageDraw.Draw(im)
        u = (y1 - y0) / (30 if mixer else 20)
        if mixer:   # solo la freccia (vedi env_button)
            w, h = x1 - x0, y1 - y0
            t = max(1.2, h / 18)
            _vector(im, (x0 + w * 0.2, y0 + h * 0.36, x1 - w * 0.2, y1 - h * 0.36), c,
                    lambda a, b, cc, dd: [("line", [(a, (b + dd) / 2), (cc - (dd - b) * 0.6, (b + dd) / 2)], t),
                                          ("poly", [(cc - (dd - b) * 0.8, b), (cc, (b + dd) / 2), (cc - (dd - b) * 0.8, dd)], 0)])
        else:
            label(im, (x0, y0, x1, y1 - 1), "ROUTE", c, round(11 * u), 800)
        # LED: ottone = mandate, osso = ritorni
        s = max(2, round(2 * u))
        lx = x1 - s - round(2 * u)
        for on, col in ((sends, T["nebula"]), (recvs, T["bone"])):
            if on:
                d.rectangle([lx, y0 + round(2 * u), lx + s - 1, y0 + round(2 * u) + s - 1], fill=rgb(col))
                lx -= s + 1
    return paint_frames(data, styles, content)


def _phase_shape(x0, y0, x1, y1):
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    r = min(x1 - x0, y1 - y0) * 0.3
    return [("ring", [(cx, cy), (r,)], 1.1), ("line", [(cx - r * 1.2, cy + r * 1.2), (cx + r * 1.2, cy - r * 1.2)], 1.1)]


def phase_button(name: str, data: bytes) -> bytes:
    inv = "_inv" in name
    styles = FORGE if inv else OFF
    return paint_frames(data, styles, lambda im, box, f, c: _vector(im, box, c, _phase_shape))


def _speaker(x0, y0, x1, y1):
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    s = min(x1 - x0, y1 - y0) * 0.38
    body = [(cx - s, cy - s * 0.4), (cx - s * 0.4, cy - s * 0.4), (cx + s * 0.25, cy - s),
            (cx + s * 0.25, cy + s), (cx - s * 0.4, cy + s * 0.4), (cx - s, cy + s * 0.4)]
    return [("poly", body, 0), ("line", [(cx + s * 0.6, cy - s * 0.45), (cx + s * 0.85, cy), (cx + s * 0.6, cy + s * 0.45)], 0.9)]


def monitor_button(name: str, data: bytes) -> bytes:
    state = name.rsplit("_", 1)[1][:-4]
    col = {"on": T["bone"], "auto": T["nebula"], "off": T["dust"]}[state]
    cols = [col, "#FFFFFF" if state != "off" else T["ash"], col]
    return paint_frames(data, None, lambda im, box, f, c: _vector(im, box, cols[f], _speaker), pad=0)


# ------------------------------------------------------------------ toolbar
# Icone della toolbar principale (richiesta dell'utente, 02/12/2026: "toolbar Thak"). Il glifo si
# separa dal fondo dell'originale; un fotogramma con fondo pieno è "acceso". Spento: glifo cenere
# (osso al passaggio). Acceso: targhetta tagliata cremisi scuro con telaio cremisi e glifo osso.
TOOLBAR_LIT = [("#3A1218", "#1E0A0D", T["signal"], T["bone"]),
               ("#4A161D", "#250C10", T["signalHi"], "#FFFFFF"),
               ("#3A1218", "#1E0A0D", T["signal"], T["bone"])]
TOOLBAR_NAMES = {
    "new", "load", "save", "projprop", "undo", "redo", "revert", "metro_on", "metro_off",
    "xfade_on", "xfade_off", "group_on", "group_off", "ripple_off", "ripple_one", "ripple_all",
    "envitem_on", "envitem_off", "grid_on", "grid_off", "snap_on", "snap_off", "relsnap_on", "relsnap_off",
    "lock_on", "lock_off", "filter_on", "filter_off", "quant_on", "quant_off", "replacemode",
    "marquee_cursor_selection", "marquee_cursor_selection_on", "marquee_cursor_selection_off",
    "razor_on", "razor_off",
}


def toolbar_icon(data: bytes, name: str = "") -> bytes:
    src = Image.open(io.BytesIO(data)).convert("RGBA")
    a = np.asarray(src).astype(np.float32)
    W, H = src.size
    n = max(1, round(W / H))
    fw = W // n
    k = 4
    big = Image.new("RGBA", (W * k, H * k), (0, 0, 0, 0))
    glyphs, lit = [], []
    for f in range(n):
        fr = a[:, f * fw:(f + 1) * fw]
        al = fr[..., 3] / 255
        lum = fr[..., :3] @ np.array([0.299, 0.587, 0.114], np.float32)
        opaque = al > 0.9
        plated = opaque.mean() > 0.55
        if plated:   # fondo pieno: il glifo è ciò che si stacca dal colore del fondo
            lp = np.median(lum[opaque])
            g = np.clip(np.abs(lum - lp) / 40, 0, 1) * al
        else:
            g = al
        glyphs.append(g)
        lit.append(plated)
    if not any(lit) and name.endswith("_on.png"):   # acceso senza fondo nell'originale (razor, marquee)
        lit = [f < 2 for f in range(n)]
    for f in range(n):
        if lit[f]:
            plate(big, (f * fw + 1, 1, (f + 1) * fw - 1, H - 1), TOOLBAR_LIT[min(f, 2)], k)
    out = np.asarray(big.resize((W, H), Image.LANCZOS)).astype(np.float32)
    for f in range(n):
        col = TOOLBAR_LIT[min(f, 2)][3] if lit[f] else (T["ash"] if f == 0 else T["bone"])
        c = np.array(rgb(col)[:3], np.float32)
        g = glyphs[f][..., None]
        sl = out[:, f * fw:(f + 1) * fw]
        sl[..., :3] = sl[..., :3] * (1 - g) + c * g
        sl[..., 3:] = np.maximum(sl[..., 3:], g * 255)
    return png(Image.fromarray(np.clip(out, 0, 255).astype(np.uint8), "RGBA"))


# ------------------------------------------------------------------ elenco
def draw(name: str, data: bytes) -> bytes | None:
    import re as _re
    if name.startswith("toolbar_") and name[len("toolbar_"):-4] in TOOLBAR_NAMES:
        return toolbar_icon(data, name)
    if _re.fullmatch(r"(track|mcp)_env(_read|_write|_touch|_latch|_preview)?_ol\.png", name):
        return env_button(name, data)
    # routing: l'utente preferisce quello di prima (ricolorato, a strisce): io_button resta inutilizzato
    if name in ("track_phase_norm.png", "track_phase_inv.png", "mcp_phase_norm_ol.png", "mcp_phase_inv.png"):
        return phase_button(name, data)
    if _re.fullmatch(r"(track|mcp)_monitor_(on|off|auto)\.png", name):
        return monitor_button(name, data)
    if name in TRANSPORT:
        fn, styles, colors = TRANSPORT[name]
        return button(data, None, styles, glyph=_poly_glyph(fn, colors), full=True)
    if name == "tcp_labelBlock_bg.png":
        return label_plate(data, False)
    if name == "tcp_labelBlock_bg_sel.png":
        return label_plate(data, True)
    if name in ("track_mute_on.png", "track_mute_on_ol.png"):
        return button(data, "M", FORGE)
    if name in ("track_mute_off.png", "track_mute_off_ol.png"):
        return button(data, "M", OFF)
    if name in ("track_solo_on.png", "track_solo_on_ol.png"):
        return button(data, "S", BRASS)
    if name in ("track_solo_off.png", "track_solo_off_ol.png"):
        return button(data, "S", OFF)
    fx = name.replace("mcp_fx_", "track_fx_")       # stesso pulsante nel pannello e nel mixer
    if fx in ("track_fx_norm.png", "track_fx_norm_ol.png"):
        return button(data, "FX", FX_ON, led=T["signal"], text_k=0.74)
    if fx in ("track_fx_empty.png", "track_fx_empty_ol.png"):
        return button(data, "FX", FX_EMPTY, text_k=0.74)
    if fx in ("track_fx_dis.png", "track_fx_dis_ol.png"):
        return button(data, "FX", FX_BYPASS, led=T["fault"], text_k=0.74)
    if name in ("track_recarm_off_ol.png", "track_recarm_norec_ol.png"):
        return rec_button(data, False)
    if name in ("track_recarm_on_ol.png",):
        return rec_button(data, True)
    if name in ("tcp_vol_knob_small.png", "tcp_pan_knob_small.png"):
        return knob_body(data)
    if name in ("tcp_vol_knob_stack.png", "tcp_pan_knob_stack.png"):
        return knob_stack(data)
    if name == "mcp_volthumb.png" or name == "mcp_volthumbsel.png":
        return mixer_thumb(data)
    return None

# ------------------------------------------------------------------ pulsante Thak per la barra principale
def thak_toolbar_icon(scale: float = 1.0) -> bytes:
    """Icona del pulsante "Thak Skin" (menu della skin) per la barra principale, accanto al rasoio:
    targhetta con il taglio Thak e la T, nei 3 stati (riposo, sopra, premuto) come le altre icone."""
    s = round(30 * scale)
    k = 4
    big = Image.new("L", (s * 3 * k, s * k), 0)
    d = ImageDraw.Draw(big)
    f = font(round(17 * scale * k), 800)
    for i in range(3):
        x0, y0 = i * s * k, 0
        m, c, lw = round(5 * scale * k), round(5 * scale * k), max(k, round(1.6 * scale * k))
        x1, y1, x2, y2 = x0 + m, y0 + m, x0 + s * k - m, y0 + s * k - m
        pts = [(x1 + c, y1), (x2, y1), (x2, y2 - c), (x2 - c, y2), (x1, y2), (x1, y1 + c), (x1 + c, y1)]
        d.line(pts, fill=255, width=lw, joint="curve")
        bb = d.textbbox((0, 0), "T", font=f)
        tw_, th_ = bb[2] - bb[0], bb[3] - bb[1]
        d.text((x0 + (s * k - tw_) / 2 - bb[0], y0 + (s * k - th_) / 2 - bb[1]), "T", font=f, fill=255)
    mask = big.resize((s * 3, s), Image.LANCZOS)
    rgba = Image.new("RGBA", mask.size, (255, 255, 255, 0))
    rgba.putalpha(mask)
    b = io.BytesIO()
    rgba.save(b, "PNG")
    return toolbar_icon(b.getvalue(), "thak_skin.png")

