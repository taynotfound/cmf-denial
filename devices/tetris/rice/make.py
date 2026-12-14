# The still wallpaper and the app icons of the black and orange look.
# usage: python3 -I make.py OUTDIR (writes OUTDIR/cmf/{tetris-dots.png,icons/}, OUTDIR/sheet.png)
# Needs Pillow and rsvg-convert.
import math, os, subprocess, sys
from PIL import Image, ImageDraw, ImageFilter

OUT = os.path.abspath(sys.argv[1])
W, H = 1080, 2398

def wall_cmf(path):
    # Near-black, a dot grid, and a faint warm glow low on the left.
    img = Image.new("RGB", (W, H), (8, 8, 9))
    glow = Image.new("L", (W, H), 0)
    ImageDraw.Draw(glow).ellipse((-500, 1500, 700, 2700), fill=255)
    glow = glow.filter(ImageFilter.GaussianBlur(260))
    warm = Image.new("RGB", (W, H), (70, 24, 4))
    img = Image.composite(warm, img, glow)
    d = ImageDraw.Draw(img)
    pitch = 36
    for y in range(pitch // 2, H, pitch):
        for x in range(pitch // 2, W, pitch):
            g = glow.getpixel((x, y)) / 255
            c = (int(46 + 190 * g), int(46 + 50 * g), int(50 - 30 * g))
            r = 1.7 + 0.9 * g
            d.ellipse((x - r, y - r, x + r, y + r), fill=c)
    img.save(path, optimize=True)

# Glyphs in a 256 box, drawn as strokes; "{g}" is the glyph colour, "{a}" the accent,
# "{t}" the tile. Keys are the Icon names of system apps and the package names of Android apps.
GLYPHS = {
    "org.denialwm.Calls": '<path d="M86 58h26l16 40-21 15a118 118 0 0 0 56 56l15-21 40 16v26a20 20 0 0 1-21 20A150 150 0 0 1 66 79a20 20 0 0 1 20-21z" fill="none" stroke="{g}" stroke-width="13" stroke-linejoin="round"/>',
    "org.denialwm.Messages": '<path d="M70 66h116a22 22 0 0 1 22 22v62a22 22 0 0 1-22 22h-60l-36 30v-30h-20a22 22 0 0 1-22-22v-62a22 22 0 0 1 22-22z" fill="none" stroke="{g}" stroke-width="13" stroke-linejoin="round"/><circle cx="98" cy="119" r="9" fill="{g}"/><circle cx="128" cy="119" r="9" fill="{g}"/><circle cx="158" cy="119" r="9" fill="{a}"/>',
    "kitty": '<path d="M70 92l40 36-40 36" fill="none" stroke="{g}" stroke-width="14" stroke-linecap="round" stroke-linejoin="round"/><path d="M130 170h58" stroke="{a}" stroke-width="14" stroke-linecap="round"/>',
    "org.denialwm.Camera": '<rect x="52" y="82" width="152" height="112" rx="24" fill="none" stroke="{g}" stroke-width="13"/><path d="M96 82l12-20h40l12 20" fill="none" stroke="{g}" stroke-width="13" stroke-linejoin="round"/><circle cx="128" cy="138" r="30" fill="none" stroke="{g}" stroke-width="13"/><circle cx="182" cy="106" r="8" fill="{a}"/>',
    "org.denialwm.Settings": '<path d="M60 84h136M60 128h136M60 172h136" stroke="{g}" stroke-width="13" stroke-linecap="round"/><circle cx="160" cy="84" r="17" fill="{t}" stroke="{g}" stroke-width="13"/><circle cx="96" cy="128" r="17" fill="{t}" stroke="{a}" stroke-width="13"/><circle cx="148" cy="172" r="17" fill="{t}" stroke="{g}" stroke-width="13"/>',
    "org.denialwm.Sensors": '<path d="M52 136h36l18-46 28 92 22-62 12 16h36" fill="none" stroke="{g}" stroke-width="13" stroke-linecap="round" stroke-linejoin="round"/><circle cx="204" cy="136" r="10" fill="{a}"/>',
    "io.bassi.Amberol": '<path d="M106 178V82l74-18v98" fill="none" stroke="{g}" stroke-width="13" stroke-linejoin="round" stroke-linecap="round"/><ellipse cx="88" cy="180" rx="22" ry="17" fill="{g}"/><ellipse cx="162" cy="164" rx="22" ry="17" fill="{a}"/>',
    "firefox": '<circle cx="128" cy="128" r="68" fill="none" stroke="{g}" stroke-width="13"/><ellipse cx="128" cy="128" rx="28" ry="68" fill="none" stroke="{g}" stroke-width="13"/><path d="M62 128h132" stroke="{a}" stroke-width="13" stroke-linecap="round"/>',
    "org.gnome.Nautilus": '<path d="M56 86a16 16 0 0 1 16-16h34l18 18h60a16 16 0 0 1 16 16v74a16 16 0 0 1-16 16H72a16 16 0 0 1-16-16z" fill="none" stroke="{g}" stroke-width="13" stroke-linejoin="round"/><path d="M58 118h140" stroke="{a}" stroke-width="13"/>',
    "htop": '<path d="M76 186v-40M110 186V98M144 186v-62M178 186V74" stroke="{g}" stroke-width="18" stroke-linecap="round"/><path d="M178 186V74" stroke="{a}" stroke-width="18" stroke-linecap="round"/>',
    # Android apps under Droidloom.
    "com.android.settings": '<path d="M178.3 108.3L196.7 114.3L196.7 141.7L178.3 147.7L177.5 149.6L186.2 166.9L166.9 186.2L149.6 177.5L147.7 178.3L141.7 196.7L114.3 196.7L108.3 178.3L106.4 177.5L89.1 186.2L69.8 166.9L78.5 149.6L77.7 147.7L59.3 141.7L59.3 114.3L77.7 108.3L78.5 106.4L69.8 89.1L89.1 69.8L106.4 78.5L108.3 77.7L114.3 59.3L141.7 59.3L147.7 77.7L149.6 78.5L166.9 69.8L186.2 89.1L177.5 106.4Z" fill="none" stroke="{g}" stroke-width="12" stroke-linejoin="round"/><circle cx="128" cy="128" r="22" fill="none" stroke="{a}" stroke-width="12"/>',
    "com.android.documentsui": '<path d="M56 86a16 16 0 0 1 16-16h34l18 18h60a16 16 0 0 1 16 16v74a16 16 0 0 1-16 16H72a16 16 0 0 1-16-16z" fill="none" stroke="{g}" stroke-width="13" stroke-linejoin="round"/><circle cx="128" cy="140" r="12" fill="{a}"/>',
    "com.aurora.store": '<path d="M66 98h124l-10 102H76z" fill="none" stroke="{g}" stroke-width="13" stroke-linejoin="round"/><path d="M102 98V86a26 26 0 0 1 52 0v12" fill="none" stroke="{g}" stroke-width="13"/><path d="M128 124v44M110 152l18 18 18-18" fill="none" stroke="{a}" stroke-width="13" stroke-linecap="round" stroke-linejoin="round"/>',
    "com.android.vending": '<rect x="64" y="64" width="54" height="54" rx="15" fill="none" stroke="{g}" stroke-width="13"/><rect x="138" y="64" width="54" height="54" rx="15" fill="none" stroke="{g}" stroke-width="13"/><rect x="64" y="138" width="54" height="54" rx="15" fill="none" stroke="{g}" stroke-width="13"/><rect x="138" y="138" width="54" height="54" rx="15" fill="{a}"/>',
    "com.x8bit.bitwarden": '<path d="M128 56l64 24v46c0 38-28 64-64 78-36-14-64-40-64-78V80z" fill="none" stroke="{g}" stroke-width="13" stroke-linejoin="round"/><circle cx="128" cy="116" r="13" fill="{a}"/><path d="M128 124v32" stroke="{a}" stroke-width="13" stroke-linecap="round"/>',
    "com.discord": '<path d="M62 152v-24a66 66 0 0 1 132 0v24" fill="none" stroke="{g}" stroke-width="13"/><rect x="54" y="140" width="34" height="54" rx="15" fill="{g}"/><rect x="168" y="140" width="34" height="54" rx="15" fill="{g}"/><path d="M185 196c0 14-14 22-34 22" fill="none" stroke="{a}" stroke-width="11" stroke-linecap="round"/>',
    "org.telegram.messenger": '<path d="M56 124L198 66L170 192L120 154L102 186L98 140Z" fill="none" stroke="{g}" stroke-width="13" stroke-linejoin="round"/><path d="M98 140L176 92" stroke="{a}" stroke-width="13" stroke-linecap="round"/>',
    "org.thoughtcrime.securesms": '<circle cx="128" cy="128" r="76" fill="none" stroke="{a}" stroke-width="9" stroke-dasharray="21 11"/><path d="M128 78a50 50 0 1 1-25 93l-29 8 8-28a50 50 0 0 1 46-73z" fill="none" stroke="{g}" stroke-width="13" stroke-linejoin="round"/>',
    "com.whatsapp": '<path d="M128 58a70 70 0 1 1-34 131l-38 10 10-37A70 70 0 0 1 128 58z" fill="none" stroke="{g}" stroke-width="13" stroke-linejoin="round"/><path transform="translate(68 70) scale(.42)" d="M86 58h26l16 40-21 15a118 118 0 0 0 56 56l15-21 40 16v26a20 20 0 0 1-21 20A150 150 0 0 1 66 79a20 20 0 0 1 20-21z" fill="{a}"/>',
    "com.zhiliaoapp.musically": '<g transform="translate(-7 -5)"><path d="M140 60v100a30 30 0 1 1-30-30M140 64c6 24 22 38 46 40" fill="none" stroke="{a}" stroke-width="14" stroke-linecap="round" stroke-linejoin="round"/></g><path d="M140 60v100a30 30 0 1 1-30-30M140 64c6 24 22 38 46 40" fill="none" stroke="{g}" stroke-width="14" stroke-linecap="round" stroke-linejoin="round"/>',
    "de.commerzbanking.mobil": '<path d="M128 64L198 186H58Z" fill="none" stroke="{g}" stroke-width="13" stroke-linejoin="round"/><path d="M128 116L158 168H98Z" fill="{a}" stroke="{a}" stroke-width="6" stroke-linejoin="round"/>',
    "com.commerzbank.photoTAN": ''.join(f'<circle cx="{88 + 40 * (k % 3)}" cy="{88 + 40 * (k // 3)}" r="13" fill="{{{"a" if k == 2 else "g"}}}"/>' for k in range(9)),
    "com.dkbcodefactory.banking": '<rect x="52" y="78" width="152" height="100" rx="18" fill="none" stroke="{g}" stroke-width="13"/><rect x="76" y="104" width="34" height="26" rx="6" fill="{a}"/><path d="M78 154h42M136 154h20" stroke="{g}" stroke-width="11" stroke-linecap="round"/>',
    "com.bunq.android": ''.join(f'<path d="M{68 + 30 * k} 78v100" stroke="{{{"a" if k == 2 else "g"}}}" stroke-width="15" stroke-linecap="round"/>' for k in range(5)),
    "app.morphe.manager": '<g transform="rotate(-45 128 128)"><rect x="50" y="94" width="156" height="68" rx="34" fill="none" stroke="{g}" stroke-width="13"/><path d="M128 100v56" stroke="{g}" stroke-width="13"/><rect x="66" y="110" width="52" height="36" rx="18" fill="{a}"/></g>',
    "com.google.android.youtube": '<rect x="50" y="74" width="156" height="108" rx="34" fill="none" stroke="{g}" stroke-width="13"/><path d="M114 102l44 26-44 26z" fill="{a}" stroke="{a}" stroke-width="6" stroke-linejoin="round"/>',
    "com.google.android.apps.youtube.music": '<circle cx="128" cy="128" r="72" fill="none" stroke="{g}" stroke-width="13"/><circle cx="128" cy="128" r="42" fill="none" stroke="{g}" stroke-width="9"/><path d="M116 108l34 20-34 20z" fill="{a}" stroke="{a}" stroke-width="5" stroke-linejoin="round"/>',
}
# Other names of the same apps: Morphe renames the packages it patches; Firefox for Android
# takes desktop Firefox's icon.
ALIASES = {
    "app.morphe.android.youtube": "com.google.android.youtube",
    "app.morphe.android.apps.youtube.music": "com.google.android.apps.youtube.music",
    "org.mozilla.firefox": "firefox",
}

LOOKS = {
    # tile, its fill, glyph, accent
    "cmf": dict(tile='<rect x="8" y="8" width="240" height="240" rx="60" fill="#161618" stroke="#2c2c30" stroke-width="3"/>',
                t="#161618", g="#f2f2f2", a="#ff6a1a"),
}

def centred(glyph, tmp):
    # Shift the glyph so its drawn outline sits in the middle of the tile.
    open(tmp + ".svg", "w").write(f'<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">{glyph}</svg>')
    subprocess.run(["rsvg-convert", "-o", tmp + ".png", tmp + ".svg"], check=True)
    x0, y0, x1, y1 = Image.open(tmp + ".png").getchannel("A").getbbox()
    dx, dy = 128 - (x0 + x1) / 2, 128 - (y0 + y1) / 2
    return f'<g transform="translate({dx:.1f} {dy:.1f})">{glyph}</g>'

def icons(look, cfg):
    d = os.path.join(OUT, look, "icons"); os.makedirs(d, exist_ok=True)
    for name, glyph in GLYPHS.items():
        g = centred(glyph.format(g=cfg["g"], a=cfg["a"], t=cfg["t"]), os.path.join(OUT, "tmp-glyph"))
        svg = f'<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">{cfg["tile"]}{g}</svg>'
        open(os.path.join(d, name + ".svg"), "w").write(svg)
        subprocess.run(["rsvg-convert", "-w", "256", "-h", "256", "-o", os.path.join(d, name + ".png"), os.path.join(d, name + ".svg")], check=True)
    for alias, name in ALIASES.items():
        for ext in (".svg", ".png"):
            open(os.path.join(d, alias + ext), "wb").write(open(os.path.join(d, name + ext), "rb").read())

for look, cfg in LOOKS.items():
    icons(look, cfg)
os.makedirs(os.path.join(OUT, "cmf"), exist_ok=True)
wall_cmf(os.path.join(OUT, "cmf", "tetris-dots.png"))

os.remove(os.path.join(OUT, "tmp-glyph.svg")); os.remove(os.path.join(OUT, "tmp-glyph.png"))
# Contact sheet to check the icons by eye.
sheet = Image.new("RGB", (8 * 140 + 20, (len(GLYPHS) + 7) // 8 * 150 + 20), (40, 40, 44))
for k, name in enumerate(GLYPHS):
    im = Image.open(os.path.join(OUT, "cmf", "icons", name + ".png")).convert("RGBA").resize((128, 128), Image.LANCZOS)
    sheet.paste(im, (16 + k % 8 * 140, 16 + k // 8 * 150), im)
sheet.save(os.path.join(OUT, "sheet.png"))
print("ok")
