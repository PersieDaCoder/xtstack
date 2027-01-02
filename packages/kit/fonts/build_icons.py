#!/usr/bin/env python3
"""Builds fonts/xtstack-icons.ttf and ../icon_codes_tests.blood for the kit.

The icons are read from the Rust sources of the app with regular expressions (no Rust toolchain):
  crates/xtstack-kit/src/icons.rs      carbon(...) / glyph(...) / Icon { ... } statics
  crates/xtstack-kit/src/bot_icons.rs  the six mascot body paths and the eyes of figure()
  rune-kit-core/src/tokens/glyphs.rs   LOCK, CHEVRON_DOWN and CHECK_SMALL
Strokes become outlines with skia-pathops (Path.stroke); fills are simplified; the path data is
converted to TrueType quadratic outlines with fontTools; FontBuilder writes the font.

Code points:
  U+E000 + index   one per kit.Glyph variant (index = position in the enum of icons.blood)
  U+E100 + index   mascot body per kit.BotKind (index = position in the enum of bot_icons.blood)
  U+E200 + index   mascot eyes per kit.BotKind (white, drawn over the body)
  U+E300           the amber swoosh of the app mark (drawn in its own colour over AppMark)
  U+E400 + index   one per kit.ViewerGlyph variant, from rune's glyphs.rs and diff/view/chrome.rs

Run with the venv that has fonttools, skia-pathops: python3 build_icons.py
"""
import os
import re

import pathops
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.svgLib.path import parse_path
from fontTools.ttLib import TTFont

HERE = os.path.dirname(os.path.abspath(__file__))
KIT = os.path.dirname(HERE)
RUST_KIT = os.environ.get("XT_RUST_KIT", "/Users/persiedacoder/coding/xtstack/crates/xtstack-kit/src")
RUNE_GLYPHS = os.environ.get(
    "XT_RUNE_GLYPHS",
    os.path.expanduser("~/.cargo/git/checkouts/rune-c9b805e9ed8a3730/fe9b5cf/crates/rune-kit-core/src/tokens/glyphs.rs"),
)
FONT_PATH = os.path.join(HERE, "xtstack-icons.ttf")
CODES_PATH = os.path.join(KIT, "icon_codes_tests.blood")

GLYPH_BASE = 0xE000
BOT_BODY_BASE = 0xE100
BOT_EYES_BASE = 0xE200
ACCENT_CODE = 0xE300
VIEWER_BASE = 0xE400
# The expand buttons of rune's diff viewer, beside its token glyphs.
RUNE_DIFF = os.path.join(os.path.dirname(os.path.dirname(RUNE_GLYPHS)), "diff", "view", "chrome.rs")
# kit.ViewerGlyph variant -> Rust static.
VIEWER_SOURCES = {
    "Folder": "FOLDER", "FolderOpen": "FOLDER_OPEN", "File": "FILE", "FileCode": "FILE_CODE",
    "FileText": "FILE_TEXT", "FileImage": "FILE_IMAGE", "ChevronRight": "CHEVRON_RIGHT",
    "TriangleDown": "TRIANGLE_DOWN", "TriangleRight": "TRIANGLE_RIGHT", "ExpandUp": "EXPAND_UP",
    "ExpandDown": "EXPAND_DOWN", "ExpandAll": "EXPAND_ALL", "ChevronLeft": "CHEVRON_LEFT",
}
EM = 1000
EYE_WIDTH = 9.5  # the eyes are 0.095 of the 100 box, as in mascot()

# kit.Glyph variant -> Rust static (icons.rs, or glyphs.rs for LOCK and CHEVRON_DOWN).
GLYPH_SOURCES = {
    "Home": "HOME", "Work": "WORK", "PullRequest": "PRS", "Sprint": "SPRINT", "Query": "QUERY",
    "Settings": "SETTINGS", "Expand": "EXPAND", "Collapse": "COLLAPSE", "Back": "BACK",
    "Filter": "FILTER", "Columns": "COLUMNS", "Plus": "PLUS", "AzureDevOps": "AZURE_DEVOPS",
    "GitHub": "GITHUB", "GitLab": "GITLAB", "Jira": "JIRA", "Close": "CLOSE", "Sync": "SYNC",
    "Bug": "BUG", "Story": "STORY", "Task": "TASK", "Feature": "FEATURE", "Epic": "EPIC",
    "Issue": "ISSUE", "Test": "TEST", "StatusNew": "STATUS_NEW", "StatusActive": "STATUS_ACTIVE",
    "StatusResolved": "STATUS_RESOLVED", "StatusClosed": "STATUS_CLOSED",
    "StatusRemoved": "STATUS_REMOVED", "Auto": "AUTO", "Draft": "DRAFT", "Comment": "COMMENT",
    "Bell": "BELL", "Warning": "WARNING", "Search": "SEARCH", "Board": "BOARD", "Repos": "REPOS",
    "Grid": "GRID", "Page": "PAGE", "People": "PEOPLE", "Keys": "KEYS", "AppMark": "XT_MARK",
    "Lock": "LOCK", "ChevronDown": "CHEVRON_DOWN", "Check": "CHECK_SMALL",
    "DialogClose": "RUNE_CLOSE",  # the cross of Rune's dialogs and notices, smaller than CLOSE
}

ICON_RE = re.compile(
    r'static\s+(\w+)\s*:\s*Icon\s*=\s*(?:'
    r'(carbon|glyph)\(\s*"([^"]+)"\s*,\s*r(#+)"(.*?)"\4\s*,?\s*\)'
    r'|Icon\s*\{\s*name:\s*"([^"]+)"\s*,\s*view:\s*([\d.]+)\s*,\s*body:\s*r(#+)"(.*?)"\8\s*,?\s*\}'
    r')\s*;',
    re.S,
)
VIEW_OF_HELPER = {"carbon": 32.0, "glyph": 16.0}


def enum_variants(path, name):
    text = open(path, encoding="utf-8").read()
    m = re.search(r"pub enum " + name + r"\s*\{(.*?)\}", text, re.S)
    if not m:
        raise SystemExit("no enum " + name + " in " + path)
    body = re.sub(r"//[^\n]*", "", m.group(1))
    return [v.strip() for v in body.replace("\n", " ").split(",") if v.strip()]


def joined(text):
    """The source with each named body constant and each concat! of raw strings written out."""
    page = re.search(r'const PAGE: &str = (r#".*?"#);', text, re.S)
    if page:
        text = re.sub(r"body: PAGE\b", lambda _: "body: " + page.group(1), text)

    def one(m):
        parts = re.findall(r'r#"(.*?)"#', m.group(1), re.S)
        return 'body: r#"' + "".join(parts) + '"#'

    return re.sub(r"body:\s*concat!\((.*?)\)\s*,?\s*\}", lambda m: one(m) + " }", text, flags=re.S)


def read_icons(path):
    """Rust static name -> (view, svg body)."""
    text = joined(open(path, encoding="utf-8").read())
    out = {}
    for m in ICON_RE.finditer(text):
        if m.group(2):
            out[m.group(1)] = (VIEW_OF_HELPER[m.group(2)], m.group(5))
        else:
            out[m.group(1)] = (float(m.group(7)), m.group(9))
    return out


def read_bot_consts(path):
    text = open(path, encoding="utf-8").read()
    consts = {}
    for m in re.finditer(r'const\s+(\w+)\s*:\s*&str\s*=\s*"((?:[^"\\]|\\.)*)";', text, re.S):
        # a backslash at the end of a line continues the literal and drops the indent of the next line
        consts[m.group(1)] = re.sub(r"\\\n\s*", "", m.group(2))
    return consts


def read_bot_figures(path, bot_order):
    """BotKind name -> (body const name, [eye, eye]); an eye is (top_x, top_y, foot_x, foot_y)."""
    text = open(path, encoding="utf-8").read()
    figures = {}
    pattern = re.compile(
        r"^\s*((?:BotKind::\w+)(?:\s*\|\s*BotKind::\w+)*)\s*=>\s*\((\w+),\s*\[(.*?)\]\),?\s*$", re.M
    )
    for m in pattern.finditer(text):
        names = re.findall(r"BotKind::(\w+)", m.group(1))
        eyes = [
            tuple(float(x) for x in e)
            for e in re.findall(r"\(\[([\d.]+),\s*([\d.]+)\],\s*\[([\d.]+),\s*([\d.]+)\]\)", m.group(3))
        ]
        if len(eyes) != 2:
            raise SystemExit("figure() arm without two eyes: " + m.group(0))
        for n in names:
            figures[n] = (m.group(2), eyes)
    missing = [b for b in bot_order if b not in figures]
    if missing:
        raise SystemExit("figure() has no arm for " + ", ".join(missing))
    return figures


def attrs_of(tag):
    return dict(re.findall(r'([\w-]+)="([^"]*)"', tag))


def rect_d(x, y, w, h, rx):
    if rx <= 0:
        return "M%g %gH%gV%gH%gZ" % (x, y, x + w, y + h, x)
    return (
        "M%g %gH%gA%g %g 0 0 1 %g %gV%gA%g %g 0 0 1 %g %gH%gA%g %g 0 0 1 %g %gV%gA%g %g 0 0 1 %g %gZ"
        % (x + rx, y, x + w - rx, rx, rx, x + w, y + rx, y + h - rx, rx, rx,
           x + w - rx, y + h, x + rx, rx, rx, x, y + h - rx, y + rx, rx, rx, x + rx, y)
    )


def circle_d(cx, cy, r):
    return "M%g %gA%g %g 0 1 0 %g %gA%g %g 0 1 0 %g %gZ" % (cx - r, cy, r, r, cx + r, cy, r, r, cx - r, cy)


def path_from_d(d, even_odd=False):
    p = pathops.Path()
    parse_path(d, p.getPen())
    p.fillType = pathops.FillType.EVEN_ODD if even_odd else pathops.FillType.WINDING
    return p


CAPS = {"butt": pathops.LineCap.BUTT_CAP, "round": pathops.LineCap.ROUND_CAP,
        "square": pathops.LineCap.SQUARE_CAP}
JOINS = {"miter": pathops.LineJoin.MITER_JOIN, "round": pathops.LineJoin.ROUND_JOIN,
         "bevel": pathops.LineJoin.BEVEL_JOIN}


def moved(p, dx, dy):
    if dx == 0 and dy == 0:
        return p
    return p.transform(1, 0, 0, 1, dx, dy)  # a new path: p stays as it is


def svg_pieces(body):
    """[(ink, Path)] for one SVG body; ink is 'navy' (currentColor) or 'accent' (a fixed colour)."""
    pieces = []
    dx, dy = 0.0, 0.0
    for tag in re.finditer(r"<(/?g|path|rect|circle)\b([^>]*)>", body):
        kind, rest = tag.group(1), tag.group(2)
        if kind == "g":
            t = re.search(r"translate\(\s*([-\d.]+)[ ,]+([-\d.]+)\s*\)", rest)
            dx, dy = (float(t.group(1)), float(t.group(2))) if t else (0.0, 0.0)
            continue
        if kind == "/g":
            dx, dy = 0.0, 0.0
            continue
        a = attrs_of(rest)
        if kind == "path":
            d = a["d"]
        elif kind == "rect":
            d = rect_d(float(a["x"]), float(a["y"]), float(a["width"]), float(a["height"]),
                       float(a.get("rx", 0)))
        else:
            d = circle_d(float(a["cx"]), float(a["cy"]), float(a["r"]))
        stroke = a.get("stroke")
        fill = a.get("fill", "none" if stroke else "currentColor")
        if fill != "none":
            ink = "navy" if fill == "currentColor" else "accent"
            shape = path_from_d(d, even_odd=a.get("fill-rule") == "evenodd")
            shape.simplify(fix_winding=True)  # in place
            pieces.append((ink, moved(shape, dx, dy)))
        if stroke and stroke != "none":
            ink = "navy" if stroke == "currentColor" else "accent"
            outline = path_from_d(d)
            # Path.stroke and Path.simplify work in place and return None
            outline.stroke(
                float(a.get("stroke-width", 1)),
                CAPS[a.get("stroke-linecap", "butt")],
                JOINS[a.get("stroke-linejoin", "miter")],
                4.0,
            )
            outline.convertConicsToQuads()  # round caps and joins are conics
            outline.simplify(fix_winding=True)
            pieces.append((ink, moved(outline, dx, dy)))
    return pieces


def union_all(paths):
    """The union of the shapes; an empty list gives an empty path."""
    if not paths:
        return pathops.Path()
    out = paths[0]
    for p in paths[1:]:
        out = pathops.op(out, p, pathops.PathOp.UNION, fix_winding=True, keep_starting_points=False)
    return out


def eyes_path(eyes):
    parts = []
    for (tx, ty, fx, fy) in eyes:
        p = pathops.Path()
        pen = p.getPen()
        pen.moveTo((tx, ty))
        pen.lineTo((fx, fy))
        pen.endPath()
        p.stroke(EYE_WIDTH, pathops.LineCap.ROUND_CAP, pathops.LineJoin.ROUND_JOIN, 4.0)
        p.convertConicsToQuads()
        p.simplify(fix_winding=True)
        parts.append(p)
    return union_all(parts)


def draw_glyph(path, view, pen):
    s = EM / view
    # SVG y points down, the font's y points up: flip within the em box
    tp = TransformPen(Cu2QuPen(pen, max_err=0.4, reverse_direction=False), (s, 0, 0, -s, 0, EM))
    path.draw(tp)


def build_glyph_table(glyph_order_enum, bot_order):
    # Both files have a PLUS, a CLOSE and a WARNING. The icons of the app win.
    rune = read_icons(RUNE_GLYPHS)
    icons = dict(rune, RUNE_CLOSE=rune["CLOSE"])
    icons.update(read_icons(os.path.join(RUST_KIT, "icons.rs")))
    consts = read_bot_consts(os.path.join(RUST_KIT, "bot_icons.rs"))
    figures = read_bot_figures(os.path.join(RUST_KIT, "bot_icons.rs"), bot_order)
    glyphs = {}  # code -> (Path, view box size)
    for index, v in enumerate(glyph_order_enum):
        rust = GLYPH_SOURCES[v]
        if rust not in icons:
            raise SystemExit("icon " + rust + " not found in the Rust sources")
        view, body = icons[rust]
        pieces = svg_pieces(body)
        navy = [p for ink, p in pieces if ink == "navy"]
        accent = [p for ink, p in pieces if ink == "accent"]
        glyphs[GLYPH_BASE + index] = (union_all(navy), view)
        if accent:
            if v != "AppMark":
                raise SystemExit("unexpected fixed colour in " + v)
            glyphs[ACCENT_CODE] = (union_all(accent), view)
    viewer = read_icons(RUNE_GLYPHS)
    viewer.update(read_icons(RUNE_DIFF))
    for index, v in enumerate(enum_variants(os.path.join(KIT, "icons.blood"), "ViewerGlyph")):
        view, body = viewer[VIEWER_SOURCES[v]]
        glyphs[VIEWER_BASE + index] = (union_all([p for _, p in svg_pieces(body)]), view)
    for j, b in enumerate(bot_order):
        shape_name, eyes = figures[b]
        if shape_name not in consts:
            raise SystemExit("mascot body " + shape_name + " not found")
        body_pieces = [p for ink, p in svg_pieces('<path fill="currentColor" d="%s"/>' % consts[shape_name])]
        glyphs[BOT_BODY_BASE + j] = (union_all(body_pieces), 100.0)
        glyphs[BOT_EYES_BASE + j] = (eyes_path(eyes), 100.0)
    return glyphs


def main():
    glyph_order_enum = enum_variants(os.path.join(KIT, "icons.blood"), "Glyph")
    bot_order = enum_variants(os.path.join(KIT, "bot_icons.blood"), "BotKind")
    if sorted(glyph_order_enum) != sorted(GLYPH_SOURCES):
        raise SystemExit("Glyph enum and GLYPH_SOURCES differ")
    glyphs = build_glyph_table(glyph_order_enum, bot_order)

    names = {code: "uni%04X" % code for code in glyphs}
    order = [".notdef"] + [names[c] for c in sorted(glyphs)]
    glyph_set = {".notdef": TTGlyphPen(None).glyph()}
    for code in sorted(glyphs):
        path, view = glyphs[code]
        pen = TTGlyphPen(None)
        draw_glyph(path, view, pen)
        glyph_set[names[code]] = pen.glyph()

    fb = FontBuilder(EM, isTTF=True)
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap({code: names[code] for code in glyphs})
    fb.setupGlyf(glyph_set)
    glyf = fb.font["glyf"]
    metrics = {}
    for n in order:
        g = glyf[n]
        g.recalcBounds(glyf)
        lsb = g.xMin if g.numberOfContours else 0
        metrics[n] = (EM, lsb)
    fb.setupHorizontalMetrics(metrics)
    fb.setupHorizontalHeader(ascent=EM, descent=0, lineGap=0)
    fb.setupNameTable({"familyName": "XTStack Icons", "styleName": "Regular"})
    fb.setupOS2(sTypoAscender=EM, sTypoDescender=0, sTypoLineGap=0, usWinAscent=EM, usWinDescent=0,
                sxHeight=EM // 2, sCapHeight=EM, fsType=0)
    fb.setupPost()
    fb.setupMaxp()
    fb.save(FONT_PATH)

    cmap = TTFont(FONT_PATH).getBestCmap()
    if set(cmap) != set(glyphs):
        raise SystemExit("cmap does not match the glyphs built")
    write_codes(sorted(cmap))
    print("font: %s (%d glyphs)" % (FONT_PATH, len(glyphs)))
    print("codes: %s (%d code points)" % (CODES_PATH, len(cmap)))


def write_codes(codes):
    lines = [
        "/// GENERATED by packages/kit/fonts/build_icons.py from the icon sources of the app. Do not edit.",
        "namespace kit",
        "",
        "/// The code points that have a glyph in the icon font, read from its cmap: the glyphs of the",
        "/// enum, the mascot bodies and eyes, and the app mark accent.",
        "fn icon_font_codepoints() -> Vec<u32> {",
        "    let out: Vec<u32> = Vec.new()",
    ]
    for c in codes:
        lines.append("    out.push(0x%04Xu32)" % c)
    lines += ["    out", "}", ""]
    with open(CODES_PATH, "w", encoding="utf-8") as f:
        f.write("\n".join(lines))


if __name__ == "__main__":
    main()