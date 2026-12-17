#!/usr/bin/env python3
"""Draws the README's charts and infographics as SVG, from ROADMAP-cmf.md, git history and the measurements below.

    python3 docs/media/charts/make.py

Each SVG carries its own light and dark colours (prefers-color-scheme), so one file reads on GitHub in both themes.
Only measured numbers go in; a figure that is expected rather than measured says so in its label.
"""
import datetime as dt
import re
import statistics
import subprocess
from html import escape
from pathlib import Path

HERE = Path(__file__).resolve().parent
TOP = HERE.parents[2]

STYLE = """<style>
  .t1 { fill: #191919; } .t2 { fill: #666666; } .grid { stroke: #e3e3e3; } .track { fill: #e6e6e6; }
  .acc { fill: #f06414; } .accs { stroke: #f06414; } .card { fill: #f6f6f6; stroke: #e3e3e3; }
  .off { fill: #d4d4d4; } .pill { fill: #ececec; } .pilltext { fill: #ffffff; } .arrow { stroke: #8a8a8a; } .arrowhead { fill: #8a8a8a; } .box { fill: #fafafa; stroke: #d0d0d0; } .boxacc { fill: #fff1e8; stroke: #f06414; }
  @media (prefers-color-scheme: dark) {
    .t1 { fill: #efefef; } .t2 { fill: #9c9c9c; } .grid { stroke: #2c2c2c; } .track { fill: #2a2a2a; }
    .acc { fill: #ff6a13; } .accs { stroke: #ff6a13; } .card { fill: #161616; stroke: #2c2c2c; }
    .off { fill: #3a3a3a; } .pill { fill: #2a2a2a; } .pilltext { fill: #111111; } .arrow { stroke: #7a7a7a; } .arrowhead { fill: #7a7a7a; } .box { fill: #141414; stroke: #333333; } .boxacc { fill: #2a1608; stroke: #ff6a13; }
  }
  text { font-family: ui-sans-serif, -apple-system, "Segoe UI", Roboto, Helvetica, Arial, sans-serif; }
  .mono { font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace; }
</style>"""


def svg(name, w, h, body, title):
    out = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" role="img" '
           f'aria-label="{escape(title)}"><title>{escape(title)}</title>{STYLE}{body}</svg>\n')
    (HERE / name).write_text(out)


def text(x, y, s, cls="t1", size=14, anchor="start", weight=400, extra=""):
    return (f'<text x="{x}" y="{y}" class="{cls}" font-size="{size}" text-anchor="{anchor}" '
            f'font-weight="{weight}" {extra}>{escape(str(s))}</text>')


def bar(x, y, w, h, cls):
    """A horizontal bar, 4 px rounded at its data end, square at the baseline."""
    if w <= 0:
        return ""
    r = min(4, w, h / 2)
    return (f'<path class="{cls}" d="M{x},{y} h{w - r} a{r},{r} 0 0 1 {r},{r} v{h - 2 * r} '
            f'a{r},{r} 0 0 1 -{r},{r} h-{w - r} z"/>')


def roadmap():
    rows = []
    for line in (TOP / "ROADMAP-cmf.md").read_text().splitlines():
        m = re.match(r"\|\s*([^|]+?)\s*\|\s*(\d+)\s*\|\s*(\d+)\s*\|", line)
        if m:
            rows.append((m[1], int(m[2]), int(m[3])))
    assert sum(r[1] for r in rows) == 100, "the score's weights add up to 100"
    return rows


def history():
    """(time, percent) for each change of the score in ROADMAP-cmf.md."""
    log = subprocess.run(["git", "-C", TOP, "log", "--reverse", "--format=%H %aI", "--", "ROADMAP-cmf.md"],
                         capture_output=True, text=True, check=True).stdout.split("\n")
    out = []
    for line in filter(None, log):
        h, when = line.split()
        body = subprocess.run(["git", "-C", TOP, "show", f"{h}:ROADMAP-cmf.md"], capture_output=True, text=True).stdout
        m = re.search(r"\*\*(\d+) % under Denial", body)
        if m and (not out or out[-1][1] != int(m[1])):
            out.append((dt.datetime.fromisoformat(when), int(m[1])))
    return out


def hero(rows, commits, images, days, patches):
    done = sum(r[2] for r in rows)
    w, h = 920, 330
    b = [text(0, 112, f"{done} %", "acc", 100, weight=700),
         text(4, 150, "of the phone works under Denial", "t1", 22, weight=600),
         text(4, 176, f"{len(rows)} areas, credited only when seen working", "t2", 15)]
    # 100 points as a dot matrix, filled area by area.
    x0, y0, step = 528, 40, 20
    for k in range(100):
        cx, cy = x0 + (k % 20) * step, y0 + (k // 20) * step
        b.append(f'<circle cx="{cx}" cy="{cy}" r="7.5" class="{"acc" if k < done else "off"}"/>')
    b.append(text(x0 - 8, y0 + 5 * step + 6, "one dot per point of 100 · orange: working", "t2", 13))
    stats = [(f"{days} days", "first commit to now"), (f"{commits}", "commits"), (f"{images}", "kernel test images"),
             (f"{patches}", "kernel and DT patches")]
    for i, (big, small) in enumerate(stats):
        x = i * 232
        b.append(f'<rect x="{x}" y="226" width="216" height="78" rx="10" class="card"/>')
        b.append(text(x + 20, 266, big, "t1", 30, weight=700))
        b.append(text(x + 20, 290, small, "t2", 14))
    svg("hero.svg", w, h, "".join(b), f"{done} % of the CMF Phone 1 works under Denial")


def score(rows):
    rows = sorted(rows, key=lambda r: (-r[1], -r[2]))
    left, width, rh = 330, 520, 30
    h = 60 + rh * len(rows) + 20
    b = [text(0, 24, "Score per area", "t1", 18, weight=700),
         text(0, 46, "bar length: the area's weight · orange: points seen working", "t2", 13)]
    unit = width / max(r[1] for r in rows)
    for i, (area, weight, got) in enumerate(rows):
        y = 64 + i * rh
        b.append(text(left - 14, y + 15, area, "t1", 13.5, "end"))
        b.append(bar(left, y, weight * unit, 18, "track"))
        b.append(bar(left, y, got * unit, 18, "acc"))
        b.append(text(left + weight * unit + 10, y + 14, f"{got} / {weight}", "mono t2", 12.5))
    svg("score.svg", 920, h, "".join(b), "Score per area")


def progress(points):
    w, h, l, r, t, btm = 920, 320, 56, 30, 60, 50
    t0, t1 = points[0][0], max(points[-1][0], points[0][0] + dt.timedelta(hours=1))
    span = (t1 - t0).total_seconds()
    X = lambda when: l + (when - t0).total_seconds() / span * (w - l - r)
    Y = lambda p: t + (100 - p) / 100 * (h - t - btm)
    b = [text(0, 24, "Progress", "t1", 18, weight=700),
         text(0, 46, "score after each change to the roadmap, in percent", "t2", 13)]
    for p in (0, 25, 50, 75, 100):
        b.append(f'<line x1="{l}" x2="{w - r}" y1="{Y(p)}" y2="{Y(p)}" class="grid" stroke-width="1"/>')
        b.append(text(l - 10, Y(p) + 4, p, "t2", 12, "end"))
    day = dt.datetime.combine(t0.date() + dt.timedelta(days=1), dt.time(), t0.tzinfo)
    while day < t1:
        b.append(f'<line x1="{X(day)}" x2="{X(day)}" y1="{t}" y2="{h - btm}" class="grid" stroke-width="1"/>')
        day += dt.timedelta(days=1)
    day = t0.date()
    while day <= t1.date():
        a = max(t0, dt.datetime.combine(day, dt.time(), t0.tzinfo))
        e = min(t1, dt.datetime.combine(day + dt.timedelta(days=1), dt.time(), t0.tzinfo))
        b.append(text((X(a) + X(e)) / 2, h - btm + 22, day.strftime("%a %d %b"), "t2", 12, "middle"))
        day += dt.timedelta(days=1)
    d = f"M{X(points[0][0])},{Y(points[0][1])}"
    for when, p in points[1:]:
        d += f" H{X(when)} V{Y(p)}"
    d += f" H{X(t1)}"
    b.append(f'<path d="{d}" fill="none" class="accs" stroke-width="2.5" stroke-linejoin="round"/>')
    for when, p in (points[0], points[-1]):
        b.append(f'<circle cx="{X(when)}" cy="{Y(p)}" r="5" class="acc"/>')
    b.append(text(X(points[0][0]) + 10, Y(points[0][1]) - 8, f"{points[0][1]} %", "t1", 14, weight=600))
    b.append(text(X(points[-1][0]) - 10, Y(points[-1][1]) - 12, f"{points[-1][1]} %", "t1", 14, "end", 600))
    svg("progress.svg", w, h, "".join(b), "Score over time")


def power():
    # PORTING-cmf.md, phase 3 table (tetris-0053, battery, 2026-12-15).
    states = [("Awake, screen on, Denial idle", 134), ("Asleep: logind suspend, as Denial does it", 79),
              ("Asleep: rtcwake -m freeze", 69)]
    left, width, rh = 300, 420, 54
    h = 70 + rh * len(states) + 30
    b = [text(0, 24, "Battery drain", "t1", 18, weight=700),
         text(0, 46, "average current, measured on battery · hours from a full 5000 mAh battery", "t2", 13)]
    unit = width / 140
    for i, (what, ma) in enumerate(states):
        y = 70 + i * rh
        b.append(text(left - 14, y + 19, what, "t1", 13.5, "end"))
        b.append(bar(left, y, ma * unit, 26, "acc"))
        b.append(text(left + ma * unit + 12, y + 18, f"{ma} mA", "t1", 14, weight=600))
        b.append(text(left + ma * unit + 80, y + 18, f"≈ {5000 / ma:.0f} h", "t2", 13))
    b.append(text(0, h - 8, "Sleep halves the drain. The floor is the next target: the SoC does not reach its deep "
                  "idle state yet.", "t2", 12.5))
    svg("power.svg", 920, h, "".join(b), "Battery drain awake and asleep")


def night():
    ev = []
    for line in (HERE / "night-2026-12-16.tsv").read_text().splitlines():
        if line and not line.startswith("#"):
            t, kind = line.split("\t")
            ev.append((float(t), kind))
    start = dt.datetime(2026, 12, 16, 1, 0, tzinfo=dt.timezone(dt.timedelta(hours=1))).timestamp()
    end = start + 5 * 3600
    sleeps, entry = [], None
    for t, kind in ev:
        if kind != "exit":
            entry = t
        elif entry is not None:
            sleeps.append((entry, t))
            entry = None
    asleep = sum(b - a for a, b in sleeps)
    share = asleep / (end - start) * 100
    gaps = [b[0] - a[1] for a, b in zip(sleeps, sleeps[1:])]
    w, l, r = 920, 0, 0
    X = lambda t: l + (t - start) / (end - start) * (w - l - r)
    b = [text(0, 24, "One night on battery", "t1", 18, weight=700),
         text(0, 46, "2026-12-16, 01:00 to 06:00, screen off · from the kernel's suspend entries and exits", "t2", 13),
         f'<rect x="{l}" y="70" width="{w - l - r}" height="44" class="off"/>']
    for a, e in sleeps:
        b.append(f'<rect x="{X(a):.2f}" y="70" width="{max(0.8, X(e) - X(a)):.2f}" height="44" class="acc"/>')
    for hour in range(5):
        x = X(start + hour * 3600)
        b.append(text(x, 134, f"0{hour + 1}:00", "t2", 12, "start" if hour == 0 else "middle"))
    b.append(text(w, 134, "06:00", "t2", 12, "end"))
    b.append(f'<rect x="0" y="152" width="14" height="14" rx="3" class="acc"/>' + text(22, 164, "asleep", "t1", 13))
    b.append(f'<rect x="90" y="152" width="14" height="14" rx="3" class="off"/>' + text(112, 164, "awake", "t1", 13))
    stats = [(f"{share:.0f} %", "of the night asleep"), (f"{len(sleeps)}", "wakes in five hours"),
             (f"{statistics.median([e - a for a, e in sleeps]):.0f} s", "median sleep before a wake"),
             (f"{statistics.median(gaps):.0f} s", "awake after each wake")]
    for i, (big, small) in enumerate(stats):
        x = i * 232
        b.append(f'<rect x="{x}" y="186" width="216" height="74" rx="10" class="card"/>')
        b.append(text(x + 16, 222, big, "t1", 26, weight=700))
        b.append(text(x + 16, 246, small, "t2", 12.5))
    b.append(text(0, 290, "Fix (denial-cmf patch 0006): after a wake nobody asked for, sleep again after 15 s. "
                  "Expected about 89 % asleep; not measured yet.", "t2", 12.5))
    svg("night.svg", w, 300, "".join(b), f"One night on battery: {share:.0f} % asleep")


def architecture(patches):
    w, h = 920, 520
    b = [text(0, 24, "What runs on the phone", "t1", 18, weight=700),
         text(0, 46, "orange: written or patched in this repository", "t2", 13)]

    def box(x, y, bw, bh, title, sub, ours=False):
        b.append(f'<rect x="{x}" y="{y}" width="{bw}" height="{bh}" rx="10" class="{"boxacc" if ours else "box"}" '
                 'stroke-width="1.5"/>')
        b.append(text(x + 14, y + 25, title, "t1", 14.5, weight=650))
        for i, line in enumerate(sub):
            b.append(text(x + 14, y + 45 + i * 17, line, "t2", 12))

    box(0, 66, 290, 92, "Denial shell", ["deniald compositor, Flutter UI", "6 patches: denial-cmf"], True)
    box(305, 66, 300, 92, "Apps for the port", ["Contacts, Clock, Camera, Weather, Notes,", "Settings: Style, Power, Privacy (CMF)"], True)
    box(620, 66, 300, 92, "Android apps", ["Droidloom container", "GPS through tetris-dmail"], True)
    box(0, 172, 920, 76, "Arch Linux ARM · systemd · phonewave services",
        ["tetris-modem, tetris-dmail, t2-speechd, tetris-privacy, tetris-watch, tetris-lmk, cmf-bluetooth …"], True)
    box(0, 262, 920, 76, "Linux 7.3: linux-perpetua (Denial's kernel) + the MT6878 series",
        [f"+ {patches} patches (cmf-mainline's MT6878 base and ours): Panthor GPU, display, UFS, Wi-Fi, BT, modem, audio"], True)
    box(0, 352, 445, 76, "Boot shim on boot_a", ["LK hands over; modem reservations checked"], True)
    box(475, 352, 445, 76, "Stock bootloader (LK, preloader)", ["never written: no fastboot boot, flash only"])
    box(0, 442, 920, 70, "CMF Phone 1 · MediaTek Dimensity 7300 (MT6878) · Mali-G615 MC2 · 8 GB · UFS",
        ["MT6375 charger and gauge, MT6685 PMIC and RTC, connsys Wi-Fi/BT with MT6637 GNSS, modem (CCCI)"])
    svg("architecture.svg", w, h, "".join(b), "Software stack on the CMF Phone 1")


# 5x7 dot-matrix glyphs for the banner, one string per row.
GLYPHS = {
    "C": [".###.", "#...#", "#....", "#....", "#....", "#...#", ".###."],
    "M": ["#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#"],
    "F": ["#####", "#....", "#....", "####.", "#....", "#....", "#...."],
    "D": ["####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####."],
    "E": ["#####", "#....", "#....", "####.", "#....", "#....", "#####"],
    "N": ["#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#"],
    "I": ["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "#####"],
    "A": [".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
    "L": ["#....", "#....", "#....", "#....", "#....", "#....", "#####"],
    "-": [".....", ".....", ".....", ".###.", ".....", ".....", "....."],
}


def dots(word, x, y, pitch, r, cls):
    out = []
    for ch in word:
        for row, line in enumerate(GLYPHS[ch]):
            for col, on in enumerate(line):
                if on == "#":
                    out.append(f'<circle cx="{x + col * pitch:.1f}" cy="{y + row * pitch:.1f}" r="{r}" class="{cls}"/>')
        x += 6 * pitch
    return "".join(out)


def banner():
    """The README's banner: its own dark background, so it reads the same in both GitHub themes."""
    import base64, io
    from PIL import Image, ImageDraw
    w, h = 1280, 440
    shot = Image.open(HERE.parent / "screens" / "home.jpg").convert("RGB").resize((216, 480), Image.LANCZOS)
    buf = io.BytesIO()
    shot.save(buf, "JPEG", quality=82)
    data = base64.b64encode(buf.getvalue()).decode()
    b = ['<rect width="1280" height="440" fill="#0b0b0b"/>',
         '<defs><radialGradient id="glow" cx="0.78" cy="0.5" r="0.55">'
         '<stop offset="0" stop-color="#ff6a13" stop-opacity="0.30"/>'
         '<stop offset="1" stop-color="#ff6a13" stop-opacity="0"/></radialGradient>'
         '<pattern id="grid" width="16" height="16" patternUnits="userSpaceOnUse">'
         '<circle cx="8" cy="8" r="1.1" fill="#ffffff" fill-opacity="0.07"/></pattern>'
         '<clipPath id="screen"><rect x="924" y="40" width="216" height="360" rx="22"/></clipPath></defs>',
         '<rect width="1280" height="440" fill="url(#grid)"/>',
         '<rect width="1280" height="440" fill="url(#glow)"/>']
    b.append(dots("CMF", 74, 70, 17, 6, "bw"))
    b.append(dots("DENIAL", 74, 210, 17, 6, "bo"))
    b.append('<text x="68" y="364" class="bt" font-size="26" font-weight="600">Denial on the Nothing CMF Phone 1</text>')
    b.append('<text x="68" y="396" class="bs" font-size="17">Linux 7.3 (perpetua) · Arch Linux ARM · MediaTek Dimensity 7300 · Mali-G615</text>')
    # A phone: the home screen as it looks on the device, top 3/4 shown.
    b.append('<rect x="912" y="28" width="240" height="410" rx="34" fill="#1a1a1a" stroke="#333" stroke-width="2"/>')
    b.append(f'<image x="924" y="40" width="216" height="480" clip-path="url(#screen)" '
             f'href="data:image/jpeg;base64,{data}"/>')
    b.append('<circle cx="1032" cy="54" r="5" fill="#000"/>')
    b.append('<rect x="0" y="436" width="1280" height="4" fill="#ff6a13"/>')
    style = ('<style>.bw{fill:#f2f2f2}.bo{fill:#ff6a13}.bt{fill:#f2f2f2}.bs{fill:#9c9c9c}'
             'text{font-family:ui-sans-serif,-apple-system,"Segoe UI",Roboto,Helvetica,Arial,sans-serif}</style>')
    (HERE / "banner.svg").write_text(
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" role="img" '
        f'aria-label="cmf-denial: Denial on the Nothing CMF Phone 1"><title>cmf-denial</title>{style}{"".join(b)}</svg>\n')


def flow(name, title, sub, rows, edges, h):
    """Boxes at fixed positions and arrows between them. rows: {key: (x, y, w, title, line, ours)}."""
    b = [text(0, 24, title, "t1", 18, weight=700), text(0, 46, sub, "t2", 13),
         '<defs><marker id="ah" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" '
         'orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" class="arrowhead"/></marker></defs>']
    bh = 62
    for x, y, w, t, line, ours in rows.values():
        b.append(f'<rect x="{x}" y="{y}" width="{w}" height="{bh}" rx="10" class="{"boxacc" if ours else "box"}" '
                 'stroke-width="1.5"/>')
        b.append(text(x + w / 2, y + 26, t, "t1", 14, "middle", 650))
        b.append(text(x + w / 2, y + 46, line, "t2", 11.5, "middle"))
    for a, z, label in edges:
        ax, ay, aw, *_ = rows[a]
        zx, zy, zw, *_ = rows[z]
        if ay == zy:
            x1, y1, x2, y2 = ax + aw, ay + bh / 2, zx - 2, zy + bh / 2
            d = f"M{x1},{y1} H{x2}"
            lx, ly = (x1 + x2) / 2, y1 - 8
        else:
            x1, y1 = ax + aw / 2, ay + bh
            x2, y2 = zx + zw / 2, zy - 2
            d = f"M{x1},{y1} V{(y1 + y2) / 2} H{x2} V{y2}"
            lx, ly = x2 + 8, (y1 + y2) / 2 - 6
        b.append(f'<path d="{d}" fill="none" class="arrow" stroke-width="1.6" marker-end="url(#ah)"/>')
        if label:
            b.append(text(lx, ly, label, "t2", 11, "middle" if ay == zy else "start"))
    svg(name, 920, h, "".join(b), title)


def flows():
    w, g = 136, 20
    x = lambda i: i * (w + g)
    flow("boot.svg", "Boot", "the stock bootloader cannot fastboot boot, so every kernel is flashed to boot_a",
         {"pl": (x(0), 70, w, "Preloader", "stock", False), "lk": (x(1), 70, w, "LK", "stock bootloader", False),
          "sh": (x(2), 70, w, "Boot shim", "checks LK's handover", True),
          "k": (x(3), 70, w, "Linux 7.3", "perpetua + ours", True),
          "sd": (x(4), 70, w, "systemd", "Arch Linux ARM", True), "d": (x(5), 70, w, "Denial", "shell and apps", True),
          "m": (x(3), 182, w, "tetris-modem", "CCCI fs and RPC", True),
          "a": (x(5), 182, w, "Droidloom", "Android apps", True)},
         [("pl", "lk", ""), ("lk", "sh", ""), ("sh", "k", ""), ("k", "sd", ""), ("sd", "d", ""),
          ("sd", "m", ""), ("sd", "a", "")], 260)
    w, g = 160, 30
    x = lambda i: i * (w + g)
    flow("location.svg", "Location", "Android apps get the phone's GPS over the D-Bus interface Denial's own phones use",
         {"g": (x(0), 70, w, "GNSS engine", "mnld, MT6637 L1 + L5", False),
          "l": (x(1), 70, w, "tetris-dmail", "NMEA in, D-Bus out", True),
          "dd": (x(2), 70, w, "droidloom-devices", "polls and starts it", False),
          "h": (x(3), 70, w, "Android GNSS HAL", "in the container", False),
          "app": (x(4), 70, w, "Maps app", "e.g. Vela Maps", False),
          "gc": (x(1), 182, w, "GeoClue", "NMEA source", False),
          "la": (x(2), 182, w, "Linux apps", "weather, clock", False)},
         [("g", "l", ""), ("l", "dd", ""), ("dd", "h", ""), ("h", "app", ""),
          ("g", "gc", "NMEA"), ("gc", "la", "")], 260)


def cards(name, title, sub, items, cols, ch, h=None):
    """A grid of cards: (heading, [lines], ours, pill) each; pill is None or (text, filled)."""
    gap = 16
    cw = (918 - gap * (cols - 1)) / cols
    rows = (len(items) + cols - 1) // cols
    h = h or 66 + rows * (ch + gap)
    b = [text(0, 24, title, "t1", 18, weight=700), text(0, 46, sub, "t2", 13)]
    for k, (head, lines, ours, pill) in enumerate(items):
        x, y = 1 + (k % cols) * (cw + gap), 66 + (k // cols) * (ch + gap)
        b.append(f'<rect x="{x:.1f}" y="{y}" width="{cw:.1f}" height="{ch}" rx="12" '
                 f'class="{"boxacc" if ours else "box"}" stroke-width="1.5"/>')
        b.append(text(x + 18, y + 32, head, "t1", 16 if cols < 4 else 14.5, weight=700))
        if pill:
            label, filled = pill
            pw = 22 + len(label) * 6.6
            b.append(f'<rect x="{x + cw - pw - 14:.1f}" y="{y + 16}" width="{pw:.1f}" height="22" rx="11" '
                     f'class="{"acc" if filled else "pill"}"/>')
            b.append(text(x + cw - 14 - pw / 2, y + 31, label, "pilltext" if filled else "t2", 12, "middle", 650))
        for i, line in enumerate(lines):
            b.append(text(x + 18, y + 56 + i * 19, line, "t2", 13))
    svg(name, 920, h, "".join(b), title)


def bottom():
    cards("tracks.svg", "Three tracks", "how this port reaches an official Denial image",
          [("A · Fast proof", ["cmf-mainline's kernel (Linux 7.2)", "+ Arch Linux ARM + Denial",
                               "first boot, 2026-12-13"], True, ("done", True)),
           ("B · Real port", ["tetris in linux-perpetua 7.3", "and phonewave, Denial's own image",
                              "what runs on the phone today"], True, ("done", True)),
           ("C · Upstream", ["Pull requests to perpetua and phonewave", "CMF Phone 1 in Denial's",
                             "Install table"], False, ("next", False))], 3, 112)
    w, g = 160, 30
    x = lambda i: i * (w + g)
    flow("pipeline.svg", "From source to phone", "two pipelines, one per layer; the phone pulls Denial like any other pacman package",
         {"k1": (x(0), 70, w, "linux-perpetua", "Linux 7.3", False),
          "k2": (x(1), 70, w, "devices/tetris", "kernel + DT patches", True),
          "k3": (x(2), 70, w, "build-kernel.sh", "Image, DTB, shim", True),
          "k4": (x(3), 70, w, "boot_a", "signed boot image", True),
          "ph": (x(4), 126, w, "CMF Phone 1", "Arch Linux ARM", False),
          "d1": (x(0), 182, w, "Denial upstream", "denialwm release", False),
          "d2": (x(1), 182, w, "denial-cmf", "our 6 patches", True),
          "d3": (x(2), 182, w, "GitHub CI", "builds every day", True),
          "d4": (x(3), 182, w, "pacman repo", "denial-repo release", True)},
         [("k1", "k2", ""), ("k2", "k3", ""), ("k3", "k4", ""), ("d1", "d2", ""), ("d2", "d3", ""),
          ("d3", "d4", "")], 270)
    # Both pipelines end in the phone: short brackets from the right edge, not elbows across the boxes.
    f = HERE / "pipeline.svg"; t = f.read_text()
    r, m = x(3) + w, x(4)
    br = "".join(f'<path d="M{r} {y} H{r + 14} V{ty} H{m - 2}" fill="none" class="arrow" stroke-width="1.6" '
                 f'marker-end="url(#ah)"/>' for y, ty in ((101, 148), (213, 166)))
    f.write_text(t.replace("</svg>", br + "</svg>"))
    cards("repomap.svg", "Where things are", "the repository at a glance",
          [("PORTING-cmf.md", ["every test image and its result,", "the blocker and the next step"], True, None),
           ("ROADMAP-cmf.md", ["what is left,", "with the score"], True, None),
           ("devices/tetris/", ["kernel patches, rootfs overlay,", "one folder per app or service"], True, None),
           ("denial-cmf/", ["our Denial build:", "patches, build.sh, repo key"], True, None),
           ("tools/", ["build, flash and", "install scripts"], False, None),
           ("docs/", ["research, boot chain,", "port plan, media"], False, None),
           ("demo-edit/", ["the demo videos and", "their Three.js renderer"], False, None),
           ("AGENTS.md", ["rules for anyone,", "human or agent"], False, None)], 4, 104)
    cards("credits.svg", "Built on", "none of this works without them",
          [("cmf-mainline", ["rajmahavir: the kernel,", "display, modem, sensors"], False, None),
           ("MT6878-Mainline", ["the SoC's clocks, DT", "and base support"], False, None),
           ("Titan 2 port", ["Serlk: same SoC,", "GNSS and modem tools"], False, None),
           ("postmarketOS", ["BotchedRPR, xxxvik-xakerxxx:", "the first CMF port"], False, None),
           ("Denial", ["Doctor Logix and contributors:", "the shell, perpetua, phonewave"], True, None),
           ("Arch Linux ARM", ["the base system", "under everything"], False, None)], 3, 92)


def main():
    rows = roadmap()
    commits = subprocess.run(["git", "-C", TOP, "rev-list", "--count", "HEAD"], capture_output=True, text=True,
                             check=True).stdout.strip()
    porting = (TOP / "PORTING-cmf.md").read_text()
    images = max(int(n) for n in re.findall(r"`tetris-(0\d{3})`", porting))
    first = subprocess.run(["git", "-C", TOP, "log", "--reverse", "--format=%aI"], capture_output=True, text=True,
                           check=True).stdout.split()[0]
    days = (dt.date.today() - dt.date.fromisoformat(first[:10])).days + 1
    patches = len(list((TOP / "devices/tetris/perpetua/patches").glob("*.patch")))
    hero(rows, commits, images, days, patches)
    score(rows)
    progress(history())
    power()
    night()
    architecture(patches)
    flows()
    banner()
    bottom()


if __name__ == "__main__":
    main()
