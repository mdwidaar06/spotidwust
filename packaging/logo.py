#!/usr/bin/env python3
"""Makes every icon file of the app from the logo drawings.

    python3 packaging/logo.py

The drawings are crates/app/assets/logos/groove-light.svg, and
groove-light-small.svg for sizes of 40 px and below, which has heavier strokes
so they stay clear when small. Written to crates/app/assets:
    icon-256.png, icon-64.png                 window and tray
    tray-mac.png                              the menu bar, one colour: the mark alone
    icon.ico                                  16 20 24 32 40 48 64 256
    icon.icns                                 16 to 1024
and to packaging/windows:
    installer-header.bmp (150x57), installer-sidebar.bmp (164x314)

Needs Python with Pillow, and Node with Playwright (Chromium), which renders the SVGs.
"""
import io, json, os, re, struct, subprocess, tempfile
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ASSETS = os.path.join(ROOT, "crates", "app", "assets")
WINDOWS = os.path.join(ROOT, "packaging", "windows")
LOGO = os.path.join(ASSETS, "logos", "groove-light.svg")
LOGO_SMALL = os.path.join(ASSETS, "logos", "groove-light-small.svg")
INK, PAPER = "#1b1a1f", "#ebe5d9"  # installer bitmaps

# ------------------------------------------------------------------ the drawing
SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256, 512, 1024)
SMALL = 40  # up to this size the small drawing is used
MARK_PX = 36

def mark_svg():
    """The two S-shaped strokes of the small drawing alone, in black, on a
    transparent picture: macOS colours a template image by its alpha only."""
    with open(LOGO_SMALL) as f:
        strokes = re.findall(r'<path\b[^>]*stroke="url\([^>]*/>', f.read())
    assert len(strokes) == 2, strokes
    strokes = [re.sub(r'stroke="url\([^"]*\)"', 'stroke="#000"', p) for p in strokes]
    # The strokes reach x 210 to 814 and y 110 to 914 on the 1024 grid: a square around them.
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="100 100 824 824">\n'
            + "\n".join(strokes) + "\n</svg>\n")

# ------------------------------------------------------------------ pictures

# ------------------------------------------------------------------ pictures
RENDER_JS = r"""
const { chromium } = require('playwright');
const fs = require('fs');
(async () => {
  const jobs = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
  const browser = await chromium.launch();
  const page = await (await browser.newContext({ deviceScaleFactor: 1 })).newPage();
  for (const j of jobs) {
    await page.setViewportSize({ width: j.w, height: j.h });
    await page.setContent(j.html);
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: j.out, omitBackground: !!j.transparent });
  }
  await browser.close();
})();
"""

def data_uri(path, mime):
    import base64
    return f"data:{mime};base64," + base64.b64encode(open(path, "rb").read()).decode()

def chromium(jobs):
    """jobs: [{html, out, w, h, transparent}] -> PNG files."""
    with tempfile.TemporaryDirectory() as t:
        open(os.path.join(t, "render.js"), "w").write(RENDER_JS)
        json.dump(jobs, open(os.path.join(t, "jobs.json"), "w"))
        env = dict(os.environ)
        if "NODE_PATH" not in env:
            try:  # lets require('playwright') resolve from the temp folder too
                p = subprocess.check_output(["node", "-e", "process.stdout.write(require.resolve('playwright'))"],
                                            cwd=ROOT, text=True)
                env["NODE_PATH"] = os.path.dirname(os.path.dirname(p))
            except Exception:
                pass
        subprocess.check_call(["node", os.path.join(t, "render.js"), os.path.join(t, "jobs.json")], env=env)

def svg_job(svg_path, px, out):
    html = (f'<html><body style="margin:0;background:transparent"><img src="{data_uri(svg_path, "image/svg+xml")}" '
            f'style="display:block;width:{px}px;height:{px}px"></body></html>')
    return dict(html=html, out=out, w=px, h=px, transparent=True)

def pictures(tmp):
    """size -> picture, each drawn from the SVG for its size."""
    jobs = [svg_job(LOGO_SMALL if n <= SMALL else LOGO, n, os.path.join(tmp, f"{n}.png")) for n in SIZES]
    mark = os.path.join(tmp, "mark.svg")
    with open(mark, "w") as f:
        f.write(mark_svg())
    jobs.append(svg_job(mark, MARK_PX, os.path.join(tmp, "mark.png")))
    chromium(jobs)
    return {n: Image.open(os.path.join(tmp, f"{n}.png")).convert("RGBA").copy() for n in SIZES}

# ------------------------------------------------------------------ ICO
def png_bytes(im):
    b = io.BytesIO(); im.save(b, "PNG", optimize=True); return b.getvalue()

def dib_bytes(im):
    """32-bit BGRA DIB with an AND mask, the form every Windows version reads."""
    w, h = im.size
    head = struct.pack("<IiiHHIIiiII", 40, w, h * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    xor = im.transpose(Image.FLIP_TOP_BOTTOM).tobytes("raw", "BGRA")
    row = ((w + 31) // 32) * 4
    a = im.getchannel("A").transpose(Image.FLIP_TOP_BOTTOM)
    mask = bytearray()
    px = a.load()
    for y in range(h):
        bits = bytearray(row)
        for x in range(w):
            if px[x, y] == 0:
                bits[x // 8] |= 0x80 >> (x % 8)
        mask += bits
    return head + xor + bytes(mask)

def write_ico(path, images):
    sizes = sorted(images)
    blobs = [png_bytes(images[n]) if n >= 256 else dib_bytes(images[n]) for n in sizes]
    out = struct.pack("<HHH", 0, 1, len(sizes))
    off = 6 + 16 * len(sizes)
    for n, b in zip(sizes, blobs):
        out += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(b), off)
        off += len(b)
    open(path, "wb").write(out + b"".join(blobs))

def read_ico(path):
    d = open(path, "rb").read()
    _, kind, count = struct.unpack("<HHH", d[:6])
    assert kind == 1
    got = []
    for i in range(count):
        w, h, _, _, planes, bpp, size, off = struct.unpack("<BBBBHHII", d[6 + 16 * i: 22 + 16 * i])
        blob = d[off:off + size]
        assert len(blob) == size
        if blob[:8] == b"\x89PNG\r\n\x1a\n":
            im = Image.open(io.BytesIO(blob)); assert im.size == (w or 256, h or 256)
        else:
            hs, bw, bh, _, bb = struct.unpack("<IiiHH", blob[:16]); assert (hs, bw, bh, bb) == (40, w, 2 * h, 32)
        got.append(w or 256)
    return got

# ------------------------------------------------------------------ ICNS
def icns_rle(chan):
    """The run-length scheme of is32/il32: one channel at a time."""
    out, i, n = bytearray(), 0, len(chan)
    while i < n:
        run = 1
        while i + run < n and run < 130 and chan[i + run] == chan[i]:
            run += 1
        if run >= 3:
            out += bytes((run + 125, chan[i])); i += run
            continue
        j = i
        while j < n and j - i < 128:
            if j + 2 < n and chan[j] == chan[j + 1] == chan[j + 2]:
                break
            j += 1
        out += bytes((j - i - 1,)) + chan[i:j]; i = j
    return bytes(out)

def icns_unrle(data, count):
    out, i = bytearray(), 0
    while len(out) < count:
        c = data[i]; i += 1
        if c < 128:
            out += data[i:i + c + 1]; i += c + 1
        else:
            out += bytes((data[i],)) * (c - 125); i += 1
    assert len(out) == count and i == len(data)
    return bytes(out)

def write_icns(path, images):
    def flat(im):  # legacy entries keep colour under an 8-bit mask: use straight RGB
        r, g, b, a = im.split()
        return b"".join(icns_rle(c.tobytes()) for c in (r, g, b)), a.tobytes()
    entries = []
    for typ, mask, n in ((b"is32", b"s8mk", 16), (b"il32", b"l8mk", 32)):
        rgb, a = flat(images[n])
        entries += [(typ, rgb), (mask, a)]
    for typ, n in ((b"ic11", 32), (b"ic12", 64), (b"ic07", 128), (b"ic13", 256), (b"ic08", 256),
                   (b"ic14", 512), (b"ic09", 512), (b"ic10", 1024)):
        entries.append((typ, png_bytes(images[n])))
    body = b"".join(t + struct.pack(">I", len(b) + 8) + b for t, b in entries)
    open(path, "wb").write(b"icns" + struct.pack(">I", len(body) + 8) + body)

ICNS_PNG = {b"ic11": 32, b"ic12": 64, b"ic07": 128, b"ic13": 256, b"ic08": 256, b"ic14": 512, b"ic09": 512, b"ic10": 1024}

def read_icns(path, images=None):
    """Parses the file back; with `images`, also checks every entry pixel for pixel."""
    d = open(path, "rb").read()
    assert d[:4] == b"icns" and struct.unpack(">I", d[4:8])[0] == len(d)
    o, got, parts = 8, [], {}
    while o < len(d):
        t, l = struct.unpack(">4sI", d[o:o + 8]); parts[t] = d[o + 8:o + l]; o += l
    assert o == len(d)
    for t, n in ICNS_PNG.items():
        im = Image.open(io.BytesIO(parts[t])).convert("RGBA"); assert im.size == (n, n), t
        if images: assert im.tobytes() == images[n].tobytes(), t
        got.append((t.decode(), n))
    for typ, mask, n in ((b"is32", b"s8mk", 16), (b"il32", b"l8mk", 32)):
        raw = icns_unrle(parts[typ], 3 * n * n); assert len(parts[mask]) == n * n
        if images:
            r, g, b, a = images[n].split()
            assert raw == r.tobytes() + g.tobytes() + b.tobytes() and parts[mask] == a.tobytes(), typ
        got.append((typ.decode() + "+" + mask.decode(), n))
    return got

# ------------------------------------------------------------------ installer bitmaps
def installer_jobs(images, tmp):
    face = ""
    for weight, name in ((400, "GoogleSans-Regular.ttf"), (700, "GoogleSans-Bold.ttf")):
        f = os.path.join(ASSETS, "fonts", name)
        face += f'@font-face{{font-family:"Brand";font-weight:{weight};src:url({data_uri(f, "font/ttf")})}}'
    def uri(n):
        p = os.path.join(tmp, f"u{n}.png"); images[n].save(p); return data_uri(p, "image/png")
    base = (f'<style>{face}*{{margin:0;padding:0;box-sizing:border-box}}'
            f'body{{font-family:"Brand","Segoe UI",sans-serif;-webkit-font-smoothing:antialiased}}</style>')
    header = (f'<html>{base}<body style="width:150px;height:57px;background:#fff;position:relative">'
              f'<img src="{uri(40)}" style="position:absolute;left:10px;top:8px;width:40px;height:40px">'
              f'<div style="position:absolute;left:59px;top:17px;font-weight:700;font-size:16px;line-height:22px;'
              f'letter-spacing:.1px;color:{INK}">Spotidwid</div></body></html>')
    big = images[256].resize((96, 96), Image.LANCZOS); bp = os.path.join(tmp, "u96.png"); big.save(bp)
    sidebar = (f'<html>{base}<body style="width:164px;height:314px;background:#121115;position:relative;text-align:center;color:{PAPER}">'
               f'<img src="{data_uri(bp, "image/png")}" style="position:absolute;left:34px;top:56px;width:96px;height:96px">'
               f'<div style="position:absolute;left:0;width:164px;top:170px;font-weight:700;font-size:21px;line-height:26px">Spotidwid</div>'
               f'<div style="position:absolute;left:0;width:164px;top:203px;font-size:12px;line-height:17px;opacity:.72">A fast, beautiful<br>Spotify player</div>'
               f'</body></html>')
    return [dict(html=header, out=os.path.join(tmp, "header.png"), w=150, h=57),
            dict(html=sidebar, out=os.path.join(tmp, "sidebar.png"), w=164, h=314)]

def save_bmp(png, path, size):
    im = Image.open(png).convert("RGB"); assert im.size == size
    im.save(path, "BMP", dpi=(96, 96))
    d = open(path, "rb").read()
    assert d[:2] == b"BM" and struct.unpack("<iiHH", d[18:30]) == (size[0], size[1], 1, 24)

# ------------------------------------------------------------------ all of it
def main():
    with tempfile.TemporaryDirectory() as tmp:
        images = pictures(tmp)
        for n in (256, 64):
            images[n].save(os.path.join(ASSETS, f"icon-{n}.png"), optimize=True)
        Image.open(os.path.join(tmp, "mark.png")).convert("RGBA").save(os.path.join(ASSETS, "tray-mac.png"), optimize=True)
        ico, icns = os.path.join(ASSETS, "icon.ico"), os.path.join(ASSETS, "icon.icns")
        write_ico(ico, {n: images[n] for n in (16, 20, 24, 32, 40, 48, 64, 256)})
        write_icns(icns, images)
        chromium(installer_jobs(images, tmp))
        save_bmp(os.path.join(tmp, "header.png"), os.path.join(WINDOWS, "installer-header.bmp"), (150, 57))
        save_bmp(os.path.join(tmp, "sidebar.png"), os.path.join(WINDOWS, "installer-sidebar.bmp"), (164, 314))
        print("icon.ico: ", read_ico(ico))
        print("icon.icns:", read_icns(icns, images))

if __name__ == "__main__":
    main()
