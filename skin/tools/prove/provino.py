"""Thak Skin — provini delle immagini del tema, per guardarle prima di REAPER.

Uso:
  python skin/tools/prove/provino.py foglio <cartella_immagini> <uscita.png> "track_mute*" "toolbar_*" ...
      foglio di miniature (fondo scuro Thak) con il nome sotto ogni immagine
  python skin/tools/prove/provino.py zoom <uscita.png> img1.png img2.png ...
      immagini affiancate e ingrandite 6x, pixel netti
  python skin/tools/prove/provino.py ascii img.png ...
      mappa in caratteri: M magenta, Y giallo (segni di REAPER), . trasparente, # chiaro, + scuro

Per avere le immagini generate: scompattare skin/dist/Thak.ReaperThemeZip in una cartella di prova.
"""
import glob
import os
import sys

from PIL import Image, ImageDraw

BG = (17, 10, 11, 255)


def foglio(src, out, pats):
    files = sorted(set(f for p in pats for f in glob.glob(os.path.join(src, p))))
    cols, cw, ch = 6, 200, 90
    rows = max(1, (len(files) + cols - 1) // cols)
    sheet = Image.new("RGBA", (cols * cw, rows * ch), BG)
    d = ImageDraw.Draw(sheet)
    for i, f in enumerate(files):
        im = Image.open(f).convert("RGBA")
        s = min(3, (cw - 8) / im.width, 70 / im.height)
        big = im.resize((max(1, int(im.width * s)), max(1, int(im.height * s))), Image.NEAREST)
        x, y = (i % cols) * cw, (i // cols) * ch
        sheet.alpha_composite(big, (x + 4, y + 4))
        d.text((x + 4, y + 76), os.path.basename(f)[:30], fill=(200, 180, 170))
    sheet.save(out)
    print(f"{out}: {len(files)} immagini")


def zoom(out, files, z=6):
    ims = [Image.open(f).convert("RGBA") for f in files]
    W = sum(i.width * z + 20 for i in ims) + 10
    H = max(i.height * z for i in ims) + 20
    sheet = Image.new("RGBA", (W, H), BG)
    x = 10
    for im in ims:
        big = im.resize((im.width * z, im.height * z), Image.NEAREST)
        sheet.alpha_composite(big, (x, 10))
        x += big.width + 20
    sheet.save(out)
    print(out)


def ascii_map(files):
    for n in files:
        im = Image.open(n).convert("RGBA")
        px = im.load()
        print(n, im.size)
        for y in range(im.height):
            row = ""
            for x in range(im.width):
                r, g, b, a = px[x, y]
                if (r, g, b) == (255, 0, 255) and a == 255:
                    row += "M"
                elif (r, g, b) == (255, 255, 0):
                    row += "Y"
                elif a < 20:
                    row += "."
                else:
                    row += "#" if r + g + b > 380 else "+"
            print(row)


if __name__ == "__main__":
    cmd, args = sys.argv[1], sys.argv[2:]
    if cmd == "foglio":
        foglio(args[0], args[1], args[2:])
    elif cmd == "zoom":
        zoom(args[0], args[1:])
    elif cmd == "ascii":
        ascii_map(args)
    else:
        raise SystemExit(__doc__)
