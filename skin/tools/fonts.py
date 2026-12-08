"""Font di Thak per REAPER: converte i .woff di @fontsource in .ttf (REAPER usa i font di
Windows, non può leggere quelli dell'app) e legge il nome di famiglia che Windows (GDI) vede.

Uso: python skin/tools/fonts.py   ->  skin/dist/fonts/*.ttf  e stampa le famiglie
Licenza dei font: SIL Open Font License (inclusa in node_modules/@fontsource/*/LICENSE).
"""
from __future__ import annotations

import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]       # progetto
OUT = ROOT / "skin" / "dist" / "fonts"

# (pacchetto, peso): i pesi usati dalla skin
FONTS = [
    ("big-shoulders-text", 500), ("big-shoulders-text", 600), ("big-shoulders-text", 700),
    ("big-shoulders-display", 700), ("big-shoulders-display", 800),
]


def woff_to_ttf(data: bytes) -> bytes:
    """WOFF 1.0 -> sfnt (TrueType/OpenType). Formato: https://www.w3.org/TR/WOFF/"""
    sig, flavor, length, num_tables = struct.unpack(">4sIIH", data[:14])
    if sig != b"wOFF":
        raise ValueError("non è un file WOFF 1.0")
    entries = []
    for i in range(num_tables):
        tag, off, comp_len, orig_len, checksum = struct.unpack(">4sIIII", data[44 + i * 20:64 + i * 20])
        raw = data[off:off + comp_len]
        table = zlib.decompress(raw) if comp_len < orig_len else raw
        entries.append((tag, checksum, table))
    entries.sort(key=lambda e: e[0])
    # intestazione sfnt
    p = 1
    while p * 2 <= num_tables:
        p *= 2
    search_range = p * 16
    entry_selector = p.bit_length() - 1
    range_shift = num_tables * 16 - search_range
    head = struct.pack(">IHHHH", flavor, num_tables, search_range, entry_selector, range_shift)
    offset = 12 + 16 * num_tables
    dir_bytes, body = b"", b""
    for tag, checksum, table in entries:
        dir_bytes += struct.pack(">4sIII", tag, checksum, offset + len(body), len(table))
        body += table + b"\0" * ((4 - len(table) % 4) % 4)
    return head + dir_bytes + body


def name_table(ttf: bytes) -> dict[int, str]:
    num = struct.unpack(">H", ttf[4:6])[0]
    for i in range(num):
        tag, _, off, ln = struct.unpack(">4sIII", ttf[12 + i * 16:28 + i * 16])
        if tag == b"name":
            t = ttf[off:off + ln]
            _, count, str_off = struct.unpack(">HHH", t[:6])
            names: dict[int, str] = {}
            for k in range(count):
                pid, eid, lid, nid, l2, o2 = struct.unpack(">HHHHHH", t[6 + k * 12:18 + k * 12])
                s = t[str_off + o2:str_off + o2 + l2]
                if pid == 3 and lid == 0x409:
                    names[nid] = s.decode("utf-16-be")
                elif pid == 1 and nid not in names:
                    names[nid] = s.decode("latin-1")
            return names
    return {}


def build() -> list[tuple[Path, dict[int, str]]]:
    OUT.mkdir(parents=True, exist_ok=True)
    res = []
    for pkg, w in FONTS:
        src = ROOT / "node_modules" / "@fontsource" / pkg / "files" / f"{pkg}-latin-{w}-normal.woff"
        ttf = woff_to_ttf(src.read_bytes())
        names = name_table(ttf)
        dst = OUT / f"{pkg}-{w}.ttf"
        dst.write_bytes(ttf)
        res.append((dst, names))
    # per l'installazione dall'app (src-tauri/src/skin.rs): file e nome completo, per il registro di Windows
    righe = (f"{p.name}\t{n.get(4, p.stem)}\n" for p, n in res)
    (OUT / "nomi.txt").write_text("".join(righe), encoding="utf-8", newline="\n")
    lic = ROOT / "node_modules" / "@fontsource" / "big-shoulders-text" / "LICENSE"
    if lic.exists():
        (OUT / "OFL.txt").write_bytes(lic.read_bytes())
    return res


if __name__ == "__main__":
    for path, n in build():
        print(f"{path.name}: famiglia GDI '{n.get(1)}', stile '{n.get(2)}', completo '{n.get(4)}'")
