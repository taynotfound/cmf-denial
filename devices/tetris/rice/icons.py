# icons.py cmf|off: put the look's icons on every app in the grid, as the user.
# Drawn icons (make.py) go to the apps they are named after: system apps by Icon name,
# Android apps by package. Other apps get their own icon turned into a light glyph on
# the look's tile. Run again after any install: tetris-icons.path does that.
# Python's standard library and rsvg-convert only; the phone has no Pillow.
import base64, glob, json, os, re, struct, subprocess, sys, time, zlib

H = os.path.expanduser("~")
R = os.path.join(H, ".local/share/tetris-rice")
A = os.path.join(H, ".local/share/applications")
DRAWN, AUTO, DOTTED = os.path.join(R, "cmf"), os.path.join(R, "auto"), os.path.join(R, "dots")
MARK = "X-Tetris-Rice=true"
TILE = '<rect x="8" y="8" width="240" height="240" rx="60" fill="#161618" stroke="#2c2c30" stroke-width="3"/>'
# Installed but off the grid: bring-up tools, and desktop Firefox (too heavy for this CPU;
# Firefox for Android takes its place and its icon).
HIDE = ("cmake-gui", "qv4l2", "qvidcap", "firefox")
# Icons whose glyph is the white part, on a gradient that the main-colour rule takes for glyph (Steam).
WHITE_GLYPH = ("steam",)
NAMES = {"com.android.settings": "Android settings", "com.android.documentsui": "Android files"}


def read_png(path):
    # 8-bit, non-interlaced PNG to (w, h, flat RGBA list); None for anything else.
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        return None
    pos, idat, plte, trns = 8, b"", None, None
    while pos < len(data):
        n, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + n]
        pos += 12 + n
        if kind == b"IHDR":
            w, h, depth, ctype, _, _, lace = struct.unpack(">IIBBBBB", body)
        elif kind == b"PLTE":
            plte = body
        elif kind == b"tRNS":
            trns = body
        elif kind == b"IDAT":
            idat += body
    if depth != 8 or lace or ctype not in (0, 2, 3, 4, 6):
        return None
    bpp = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[ctype]
    raw, stride, prev, rows = zlib.decompress(idat), w * bpp, bytearray(w * bpp), []
    for y in range(h):
        f, line = raw[y * (stride + 1)], bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - bpp] if i >= bpp else 0
            b, c = prev[i], prev[i - bpp] if i >= bpp else 0
            if f == 1: line[i] = (line[i] + a) & 255
            elif f == 2: line[i] = (line[i] + b) & 255
            elif f == 3: line[i] = (line[i] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c; pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(line); prev = line
    px = []
    for line in rows:
        for x in range(w):
            v = line[x * bpp:(x + 1) * bpp]
            if ctype == 6: px.append(tuple(v))
            elif ctype == 2: px.append((v[0], v[1], v[2], 255))
            elif ctype == 0: px.append((v[0], v[0], v[0], 255))
            elif ctype == 4: px.append((v[0], v[0], v[0], v[1]))
            else:
                k = v[0]
                px.append(tuple(plte[k * 3:k * 3 + 3]) + ((trns[k] if trns and k < len(trns) else 255),))
    return w, h, px


def write_png(w, h, alpha):
    # A light glyph: colour #f2f2f2, alpha from the mask.
    raw = b"".join(b"\0" + bytes(b for a in alpha[y * w:(y + 1) * w] for b in (242, 242, 242, a)) for y in range(h))
    chunk = lambda k, d: struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d) & 0xffffffff)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + \
        chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def glyph_mask(w, h, px):
    # The glyph is what differs from the icon's main colour, less what touches the icon's
    # edge (the corners of a tile around a round logo). Falls back to the outline.
    solid = [i for i, p in enumerate(px) if p[3] >= 128]
    if not solid:
        return None
    xs, ys = [i % w for i in solid], [i // w for i in solid]
    x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys)
    counts = {}
    for i in solid:
        r, g, b, _ = px[i]
        k = (r >> 4, g >> 4, b >> 4); counts[k] = counts.get(k, 0) + 1
    top = max(counts, key=counts.get)
    sel = [px[i] for i in solid if (px[i][0] >> 4, px[i][1] >> 4, px[i][2] >> 4) == top]
    bg = [sum(p[c] for p in sel) / len(sel) for c in range(3)]
    m = []
    for r, g, b, a in px:
        d = ((r - bg[0]) ** 2 + (g - bg[1]) ** 2 + (b - bg[2]) ** 2) ** 0.5
        m.append(int(a * min(1, max(0, (d - 35) / 45))))
    area = (x1 - x0 + 1) * (y1 - y0 + 1)
    edge = [0] * len(m)
    stack = [y * w + x for y in range(y0, y1 + 1) for x in (x0, x1)] + [y * w + x for x in range(x0, x1 + 1) for y in (y0, y1)]
    while stack:
        i = stack.pop()
        if edge[i] or m[i] < 128:
            continue
        edge[i] = 1
        x, y = i % w, i // w
        stack += [j for j, ok in ((i - 1, x > x0), (i + 1, x < x1), (i - w, y > y0), (i + w, y < y1)) if ok]
    inner = [0 if e else v for v, e in zip(m, edge)]
    for cand in (inner, m):
        if sum(v >= 128 for v in cand) > 0.02 * area:
            return cand
    return [p[3] for p in px]


def themed(src, out, white=False):
    # src (PNG or SVG) as a light glyph on the look's tile, at out. white: the glyph is src's white part.
    tmp = out + ".src.png"
    if src.endswith(".svg"):
        subprocess.run(["rsvg-convert", "-w", "192", "-h", "192", "-o", tmp, src], check=True)
        src = tmp
    img = read_png(src)
    if white and img:
        mask = [255 if a >= 64 and min(r, g, b) >= 170 else 0 for r, g, b, a in img[2]]
    else:
        mask = img and glyph_mask(*img)
    if not mask:
        return False
    w, h, _ = img
    on = [i for i, v in enumerate(mask) if v >= 32]
    xs, ys = [i % w for i in on], [i // w for i in on]
    x0, x1, y0, y1 = min(xs), max(xs) + 1, min(ys), max(ys) + 1
    cw, ch = x1 - x0, y1 - y0
    crop = [mask[y * w + x] for y in range(y0, y1) for x in range(x0, x1)]
    s = 132 / max(cw, ch)
    uri = "data:image/png;base64," + base64.b64encode(write_png(cw, ch, crop)).decode()
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="256" height="256" '
           f'viewBox="0 0 256 256">{TILE}<image x="{128 - cw * s / 2:.1f}" y="{128 - ch * s / 2:.1f}" '
           f'width="{cw * s:.1f}" height="{ch * s:.1f}" xlink:href="{uri}"/></svg>')
    open(out + ".svg", "w").write(svg)
    subprocess.run(["rsvg-convert", "-w", "256", "-h", "256", "-o", out, out + ".svg"], check=True)
    os.remove(out + ".svg")
    if os.path.exists(tmp):
        os.remove(tmp)
    return True


def dotify(src, out):
    # src (a 256 px icon on the look's tile) again as dots: the tile, and on it a dot for every
    # grid cell (Settings → Style: bold or fine) that the glyph covers by a fifth or more, in the glyph's colour there.
    img = read_png(src)
    if not img or img[0] != 256 or img[1] != 256:
        return False
    w, _, px = img
    tile = px[128 * w + 20]  # inside the tile's rim, left of any glyph
    cell, first, n, radius = GRIDS[GRID]
    dots = []
    for cy in range(n):
        for cx in range(n):
            ink = []
            for y in range(first + cy * cell, first + (cy + 1) * cell):
                for x in range(first + cx * cell, first + (cx + 1) * cell):
                    r, g, b, a = px[y * w + x]
                    if a >= 128 and ((r - tile[0]) ** 2 + (g - tile[1]) ** 2 + (b - tile[2]) ** 2) ** 0.5 > 60:
                        ink.append((r, g, b))
            if len(ink) * 5 >= cell * cell:  # a fifth: thin strokes stay
                # The brighter half of the ink: anti-aliased edges would dull the colour.
                ink = sorted(ink, key=sum)[len(ink) // 2:]
                c = [sum(p[i] for p in ink) // len(ink) for i in range(3)]
                dots.append(f'<circle cx="{first + (cx + 0.5) * cell}" cy="{first + (cy + 0.5) * cell}" r="{radius}" '
                            f'fill="#{c[0]:02x}{c[1]:02x}{c[2]:02x}"/>')
    if not dots:
        return False
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">{TILE}'
           + "".join(dots) + "</svg>")
    open(out + ".svg", "w").write(svg)
    subprocess.run(["rsvg-convert", "-w", "256", "-h", "256", "-o", out, out + ".svg"], check=True)
    os.remove(out + ".svg")
    return True


# Settings → Style (CMF) → App icon dots: cell size, first pixel, cells across, dot radius.
GRIDS = {"bold": (11, 34, 17, 3.6), "fine": (8, 36, 23, 2.6)}


def dot_icons():
    # Settings → Icons (CMF) → Dot-matrix icons; on unless switched off there.
    try:
        plugins = json.load(open(os.path.join(H, ".config/denial/settings.json"))).get("plugins", {})
    except (OSError, ValueError):
        return True
    grid = plugins.get("tetris_icons.grid")
    return plugins.get("tetris_icons.dots") is not False, grid if grid in GRIDS else "bold"


def theme_icon(name, src):
    # The drawn icon for name, else a themed copy of src (made again when src changes); as dots
    # while dot icons are on.
    base = plain_icon(name, src)
    if not base or not DOTS:
        return base
    # The launcher caches images by path, so a remade icon gets a new name: grid and source time in it.
    out = os.path.join(DOTTED, f"{name}@{GRID}-{int(os.path.getmtime(base))}.png")
    if not os.path.exists(out):
        os.makedirs(DOTTED, exist_ok=True)
        for old in glob.glob(os.path.join(DOTTED, glob.escape(name) + "@*.png")):
            os.remove(old)
        if not dotify(base, out):
            return base
    return out


def plain_icon(name, src):
    drawn = os.path.join(DRAWN, name + ".png")
    if os.path.exists(drawn):
        return drawn
    if not src:
        return None
    out = os.path.join(AUTO, name + ".png")
    if not os.path.exists(out) or os.path.getmtime(out) < os.path.getmtime(src):
        os.makedirs(AUTO, exist_ok=True)
        if not themed(src, out, name in WHITE_GLYPH):
            return None
    return out


def find_icon(name):
    # The largest icon for a theme name in the icon themes and pixmaps.
    if os.path.isabs(name):
        return name if os.path.exists(name) else None
    best = None
    for root in (os.path.join(H, ".local/share/icons"), "/usr/share/icons", "/usr/share/pixmaps"):
        for f in glob.glob(f"{root}/hicolor/*/apps/{name}.*") + glob.glob(f"{root}/{name}.*"):
            if f.endswith(".svg"):
                return f
            m = re.search(r"/(\d+)x\d+/", f)
            size = int(m.group(1)) if m else 48
            if f.endswith(".png") and (not best or size > best[0]):
                best = (size, f)
    return best[1] if best else None


def keys(text):
    return dict(re.findall(r"^([A-Za-z0-9-]+)=(.*)$", text.split("\n[", 1)[0], re.M))


def put(path, text):
    # Write only on change, so this script's own writes end the path unit's loop.
    if os.path.exists(path) and open(path).read() == text:
        return
    open(path + ".tmp", "w").write(text); os.replace(path + ".tmp", path)


def set_key(text, key, value):
    head, sep, rest = text.partition("\n[")
    if re.search(f"^{key}=", head, re.M):
        head = re.sub(f"^{key}=.*$", lambda _: f"{key}={value}", head, count=1, flags=re.M)
    else:
        head = head.rstrip("\n") + f"\n{key}={value}\n"
    return head + sep + rest


def ours(text, name):
    # Marked, or written by the rice.sh before this script (an Icon in R, a hidden tool).
    return MARK in text or f"Icon={R}/" in text or (name in HIDE and "NoDisplay=true" in text)


# Apps this phone builds with its own patches (tools/build-apps.sh): the entry starts that copy.
OWN_BUILD = {"org.denialwm.Settings": "/usr/local/bin/denial-settings"}


def run(look):
    # System apps: a marked copy in ~/.local/share/applications with an absolute Icon path
    # (the launcher caches icons by name). The copy follows the system entry when it changes.
    # /usr/local comes second, so its entry wins over one of the same name, as in XDG_DATA_DIRS.
    for d in sorted(glob.glob("/usr/share/applications/*.desktop")) + sorted(glob.glob("/usr/local/share/applications/*.desktop")):
        base = os.path.basename(d); mine = os.path.join(A, base)
        name = base[:-8]
        if os.path.exists(mine) and not ours(open(mine).read(), name):
            continue  # the user's own entry
        text = open(d).read()
        if name in OWN_BUILD and os.access(OWN_BUILD[name], os.X_OK):
            text = set_key(set_key(text, "Exec", OWN_BUILD[name]), "TryExec", OWN_BUILD[name])
        k = keys(text)
        icon = None
        if look == "cmf" and k.get("NoDisplay") != "true" and k.get("Hidden") != "true" and name not in HIDE:
            icon = theme_icon(k.get("Icon", name), find_icon(k.get("Icon", name)))
        if look == "cmf" and name in HIDE:
            put(mine, set_key(set_key(text, "NoDisplay", "true"), MARK.split("=")[0], "true"))
        elif icon:
            put(mine, set_key(set_key(text, "Icon", icon), MARK.split("=")[0], "true"))
        elif os.path.exists(mine):
            os.remove(mine)
    # Android apps: Droidloom writes these and rewrites them on every install.
    for f in sorted(glob.glob(os.path.join(A, "droidloom-*.desktop"))):
        text = open(f).read(); k = keys(text)
        if k.get("X-Droidloom-Managed") != "true":
            continue
        own = os.path.basename(f)[:-8]  # Droidloom names the icon after the entry
        pkg = k.get("X-Droidloom-Package", "")
        if look == "cmf":
            icon = theme_icon(pkg, find_icon(own))
            new = set_key(text, "Icon", icon) if icon else text
            if pkg in NAMES:
                new = set_key(new, "Name", NAMES[pkg])
        else:
            new = set_key(text, "Icon", own)
            if pkg in NAMES:
                new = set_key(new, "Name", NAMES[pkg].split()[1].capitalize())
        put(f, new)
    # Steam games: Steam writes a shortcut per installed game. It opens in Steam Play (tetris-play),
    # full screen with the on-screen pad, in place of a bare Steam.
    # shortcut: runs only where this script runs (the cmf look's path unit), move it to tetris-play's own unit if needed.
    for f in sorted(glob.glob(os.path.join(A, "*.desktop"))):
        text = open(f).read(); k = keys(text)
        game = re.fullmatch(r"(?:steam|tetris-play) (steam://rungameid/\d+)", k.get("Exec", ""))
        if not game:
            continue
        new = set_key(text, "Exec", f"tetris-play {game.group(1)}")
        own = "steam_icon_" + game.group(1).rsplit("/", 1)[1]  # Steam names the icon after the game
        icon = theme_icon(own, find_icon(own)) if look == "cmf" else None
        put(f, set_key(new, "Icon", icon or own))


look = sys.argv[1] if len(sys.argv) > 1 else "cmf"
assert look in ("cmf", "off"), "usage: icons.py cmf|off"
# Installers write several entries in a row: wait for quiet, then go again while they change.
time.sleep(float(os.environ.get("TETRIS_ICONS_SETTLE", "2")))
DOTS, GRID = dot_icons()
DOTS = DOTS and look == "cmf"
while True:
    start = time.time()
    run(look)
    if all(os.path.getmtime(f) < start for f in glob.glob(os.path.join(A, "*.desktop")) if MARK not in open(f).read()):
        break
    time.sleep(2)
print("icons:", look)
