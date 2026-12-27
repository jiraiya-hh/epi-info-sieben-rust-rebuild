#!/usr/bin/env python3
"""Draw the pictures of the manual and the guide with the program's own icons.

Run it after a change: python3 docs/pictures/make.py
Each picture has its own light background, so it also reads on a dark page.
"""
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent
ICONS = HERE.parents[1] / "crates/epi-ui/assets/icons"
BLUE, ORANGE, TEAL, GREEN = "#1F4F9A", "#D05A22", "#1E7F8C", "#3E8E41"
INK, QUIET = "#1B2330", "#5A6475"


def icon(name, x, y, size=40, colour=BLUE):
    """An icon with its middle at x, y."""
    svg = (ICONS / f"{name}.svg").read_text()
    inner = " ".join(re.search(r"<svg[^>]*>(.*)</svg>", svg, re.S).group(1).split())
    return (
        f'<g transform="translate({x - size / 2} {y - size / 2}) scale({size / 24})" fill="none" '
        f'stroke="{colour}" stroke-width="{min(2, 60 / size):.2f}" stroke-linecap="round" '
        f'stroke-linejoin="round">{inner}</g>'
    )


def tile(name, x, y, colour):
    """An icon in white on a coloured disc, as on the start window."""
    return f'<circle cx="{x}" cy="{y}" r="32" fill="{colour}"/>' + icon(name, x, y, 34, "#fff")


def text(words, x, y, size=16, bold=False, colour=INK, anchor="middle"):
    weight = ' font-weight="700"' if bold else ""
    return (
        f'<text x="{x}" y="{y}" font-size="{size}"{weight} fill="{colour}" '
        f'text-anchor="{anchor}">{words}</text>'
    )


def arrow(x1, x2, y):
    """A line from x1 to x2 with its head at x2."""
    back = -9 if x2 > x1 else 9
    return (
        f'<path d="M{x1} {y}H{x2}m{back} -7l{-back} 7l{back} 7" fill="none" stroke="{QUIET}" '
        'stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/>'
    )


def carried(name, x1, x2, y):
    """An arrow that carries something."""
    middle = (x1 + x2) / 2
    disc = f'<circle cx="{middle}" cy="{y}" r="25" fill="#F4F7FB"/>'
    return arrow(x1, x2, y) + disc + icon(name, middle, y, 32, ORANGE)


def save(name, height, says, parts):
    (HERE / f"{name}.svg").write_text(
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 760 {height}" width="760" '
        f'height="{height}" role="img" aria-label="{says}" '
        'font-family="\'Noto Sans\', \'Segoe UI\', system-ui, sans-serif">\n'
        "<!-- made by make.py; icons: Lucide, ISC licence -->\n"
        f'<rect width="760" height="{height}" rx="12" fill="#F4F7FB"/>\n' + "\n".join(parts) + "\n</svg>\n"
    )


def work():
    steps = [
        ("forms", BLUE, "Ask", "Create Forms"),
        ("enter", ORANGE, "Record", "Enter Data"),
        ("wifi", TEAL, "Bring together", "Share"),
        ("classic", BLUE, "Find out", "Classic Analysis"),
        ("dashboard", GREEN, "Show", "Dashboard, Maps"),
    ]
    parts = []
    for i, (name, colour, title, tool) in enumerate(steps):
        x = 80 + i * 150
        parts += [tile(name, x, 52, colour), text(title, x, 112, bold=True), text(tool, x, 134, 14, colour=QUIET)]
        if i:
            parts.append(arrow(x - 108, x - 44, 52))
    save("work", 154, "Ask, record, bring together, find out, show", parts)


def ways():
    rows = [
        ("laptop", "wifi", "Computers, same Wi-Fi"),
        ("laptop", "file-lock", "Computers, far away"),
        ("smartphone", "wifi", "Phones, same Wi-Fi"),
        ("smartphone", "file-lock", "Phones, far away"),
    ]
    parts = [icon("laptop", 650, 165, 110), text("The base", 650, 245, 18, True), text("all the records", 650, 267, 14, colour=QUIET)]
    for i, (device, carrier, label) in enumerate(rows):
        y = 48 + i * 78
        parts += [text(label, 28, y + 6, anchor="start"), icon(device, 258, y, 44), carried(carrier, 300, 520, y)]
    parts.append(f'<path d="M545 30v270" stroke="{QUIET}" stroke-width="2" stroke-dasharray="2 7" stroke-linecap="round"/>')
    save("ways", 330, "Computers and phones send records to the base, over Wi-Fi or in a locked file", parts)


def files():
    parts = [
        icon("laptop", 90, 140, 90), text("The base", 90, 212, 18, True),
        icon("laptop", 640, 120, 70), icon("smartphone", 706, 148, 44), text("The others", 662, 212, 18, True),
    ]
    rows = [
        ("forms", True, "1. The form, once"),
        ("file-lock", False, "2. The records, locked"),
        ("file-check", True, "3. The receipt"),
    ]
    for i, (name, outward, label) in enumerate(rows):
        y = 58 + i * 82
        ends = (170, 560) if outward else (560, 170)
        parts += [carried(name, *ends, y), text(label, 365, y + 40, 15)]
    save("files", 278, "The form goes to the others, the locked records come back, then the receipt goes out", parts)


def day():
    parts = [
        icon("laptop", 50, 60, 48), carried("wifi", 84, 172, 60), icon("smartphone", 200, 60, 44),
        text("Morning", 125, 122, bold=True), text("the phone takes the form", 125, 144, 14, colour=QUIET),
        icon("smartphone", 350, 60, 44), icon("pencil", 402, 60, 32, ORANGE),
        text("All day", 378, 122, bold=True), text("no network needed", 378, 144, 14, colour=QUIET),
        icon("smartphone", 556, 60, 44), carried("wifi", 584, 672, 60), icon("laptop", 708, 60, 48),
        text("Evening", 632, 122, bold=True), text("the phone sends the records", 632, 144, 14, colour=QUIET),
        f'<path d="M253 34v100M503 34v100" stroke="{QUIET}" stroke-width="1" opacity=".4"/>',
    ]
    save("day", 166, "Morning: the phone takes the form. All day: no network needed. Evening: it sends the records", parts)


def table(title, x, y, widths, rows, shades=None):
    """A small table; its first column is the key. shades: (row, column) -> colour."""
    parts = [text(title, x, y - 12, bold=True, anchor="start")]
    wide, high = sum(widths), 30
    parts.append(f'<rect x="{x}" y="{y}" width="{wide}" height="{high * len(rows)}" rx="6" fill="#fff" stroke="#C9D2E0"/>')
    parts.append(f'<rect x="{x + 1}" y="{y + 1}" width="{widths[0]}" height="{high * len(rows) - 2}" rx="5" fill="#FBE6DB"/>')
    for (row, column), colour in (shades or {}).items():
        left = x + sum(widths[:column])
        parts.append(
            f'<rect x="{left + 2}" y="{y + high * row + 2}" width="{widths[column] - 4}" '
            f'height="{high - 4}" rx="4" fill="{colour}"/>'
        )
    for i, row in enumerate(rows):
        if i:
            parts.append(f'<path d="M{x} {y + high * i}h{wide}" stroke="#C9D2E0"/>')
        left = x
        for cell, width in zip(row, widths):
            parts.append(text(cell, left + 9, y + high * i + 20, 14, bold=i == 0, anchor="start"))
            left += width
    return parts


def key():
    parts = table("Patients", 24, 44, [62, 50], [("ID", "Age"), ("A01", "34"), ("A02", "7"), ("A03", "52")])
    parts += [text("+", 160, 112, 28, True, QUIET)]
    parts += table("Laboratory", 186, 44, [62, 90], [("ID", "Test"), ("A01", "Positive"), ("A01", "Negative"), ("A02", "Negative")])
    parts += [icon("link", 384, 80, 34, ORANGE), arrow(356, 412, 112)]
    parts += table("Linked by ID", 436, 44, [62, 60, 100], [
        ("ID", "Age", "Test"), ("A01", "34", "Positive"), ("A01", "34", "Negative"), ("A02", "7", "Negative"), ("A03", "52", "missing"),
    ])
    parts += [text("One patient, one ID", 24, 186, 14, colour=QUIET, anchor="start"),
              text("One patient, many tests", 186, 186, 14, colour=QUIET, anchor="start")]
    save("key", 214, "Patients and laboratory results are linked by the ID they share", parts)


# the first, second and third batch keep their colour from picture to picture
BATCH = ["#D6E6FB", "#D9F0DC", "#FFF0C2"]


def number():
    before = [("Item", "Qty", "Expiry"), ("ORS", "1000", "May 2028"), ("ORS", "14", "Jan 2027"), ("ORS", "680", "Oct 2027"), ("Zinc", "90", "Apr 2027")]
    after = [("Item", "Qty", "Expiry", "Batch"), ("ORS", "14", "Jan 2027", "1"), ("ORS", "680", "Oct 2027", "2"), ("ORS", "1000", "May 2028", "3"), ("Zinc", "90", "Apr 2027", "1")]
    parts = table("As it came", 24, 44, [60, 62, 96], before)
    parts += [arrow(262, 362, 119), text("sort, then", 310, 92, 14, colour=QUIET), text("number", 310, 109, 14, colour=QUIET)]
    parts += table("Numbered within each item", 384, 44, [60, 62, 96, 70], after, {(i + 1, 3): BATCH[b] for i, b in enumerate([0, 1, 2, 0])})
    save("number", 214, "The rows are sorted by date and numbered 1, 2, 3 within each item", parts)


def turn():
    long = [("Item", "Batch", "Qty"), ("ORS", "1", "14"), ("ORS", "2", "680"), ("ORS", "3", "1000"), ("Zinc", "1", "90")]
    wide = [("Item", "Qty_1", "Qty_2", "Qty_3"), ("ORS", "14", "680", "1000"), ("Zinc", "90", "", "")]
    parts = table("Long: one row per batch", 24, 44, [60, 70, 62], long, {(i + 1, c): BATCH[b] for i, b in enumerate([0, 1, 2, 0]) for c in (1, 2)})
    parts += [text("RESHAPE WIDE", 324, 78, 14, True), arrow(244, 404, 92), text("RESHAPE LONG", 324, 142, 14, True), arrow(404, 244, 156)]
    parts += table("Wide: one row per item", 432, 74, [60, 74, 74, 74], wide, {(r, c + 1): BATCH[c] for r in (0, 1, 2) for c in range(3) if wide[r][c + 1]})
    save("turn", 214, "Reshape wide turns the numbered rows into columns; reshape long turns them back", parts)


def beside():
    quantities = [("Item", "Qty_1", "Qty_2"), ("ORS", "14", "680"), ("Zinc", "90", "")]
    dates = [("Item", "Expiry_1", "Expiry_2"), ("ORS", "Jan 2027", "Oct 2027"), ("Zinc", "Apr 2027", "")]
    both = [("Item", "Qty_1", "Expiry_1", "Qty_2", "Expiry_2"), ("ORS", "14", "Jan 2027", "680", "Oct 2027"), ("Zinc", "90", "Apr 2027", "", "")]
    pairs = {(r, c): BATCH[c - 1] for r in range(3) for c in (1, 2) if quantities[r][c]}
    parts = table("Quantities", 24, 40, [56, 66, 66], quantities, pairs)
    parts += table("Dates", 24, 172, [56, 86, 86], dates, pairs)
    parts += [icon("link", 306, 124, 32, ORANGE), arrow(274, 340, 154)]
    parts += table("Side by side, linked by Item", 364, 109, [56, 66, 90, 66, 90], both, {(r, c): BATCH[(c - 1) // 2] for r in range(3) for c in range(1, 5) if both[r][c]})
    save("beside", 286, "Quantities and dates are put side by side, linked by the item", parts)


for draw in (work, ways, files, day, key, number, turn, beside):
    draw()
