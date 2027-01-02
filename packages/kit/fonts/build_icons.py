#!/usr/bin/env python3
"""Builds fonts/xtstack-icons.ttf and ../icon_codes_tests.blood for the kit.

The icons are in icon_shapes.json: for each glyph the size of its square view box and the SVG shapes in it, and for each
mascot its body path and its two eyes as lines (top x, top y, foot x, foot y).
Strokes become outlines with skia-pathops (Path.stroke); fills are simplified; the path data is
converted to TrueType quadratic outlines with fontTools; FontBuilder writes the font.

Code points:
  U+E000 + index   one per kit.Glyph variant (index = position in the enum of icons.blood)
  U+E100 + index   mascot body per kit.BotKind (index = position in the enum of bot_icons.blood)
  U+E200 + index   mascot eyes per kit.BotKind (white, drawn over the body)
  U+E300           the amber swoosh of the app mark (drawn in its own colour over AppMark)
  U+E400 + index   one per kit.ViewerGlyph variant
  U+E500 + index   one per kit.ChatGlyph variant

Run with the venv that has fonttools, skia-pathops: python3 build_icons.py
"""
import json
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
SHAPES_PATH = os.path.join(HERE, "icon_shapes.json")
FONT_PATH = os.path.join(HERE, "xtstack-icons.ttf")
CODES_PATH = os.path.join(KIT, "icon_codes_tests.blood")

GLYPH_BASE = 0xE000
BOT_BODY_BASE = 0xE100
BOT_EYES_BASE = 0xE200
ACCENT_CODE = 0xE300
VIEWER_BASE = 0xE400
CHAT_BASE = 0xE500
EM = 1000
EYE_WIDTH = 9.5  # the eyes are 0.095 of the 100 box, as in mascot()


def enum_variants(path, name):
    text = open(path, encoding="utf-8").read()
    m = re.search(r"pub enum " + name + r"\s*\{(.*?)\}", text, re.S)
    if not m:
        raise SystemExit("no enum " + name + " in " + path)
    body = re.sub(r"//[^\n]*", "", m.group(1))
    return [v.strip() for v in body.replace("\n", " ").split(",") if v.strip()]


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


def build_glyph_table(glyph_order_enum, viewer_order, chat_order, bot_order):
    with open(SHAPES_PATH, encoding="utf-8") as f:
        shapes = json.load(f)
    for group, names in (("glyphs", glyph_order_enum), ("viewer", viewer_order), ("chat", chat_order), ("mascots", bot_order)):
        if sorted(shapes[group]) != sorted(names):
            raise SystemExit("the names of " + group + " in icon_shapes.json and the enum of the kit differ")
    glyphs = {}  # code -> (Path, view box size)
    for index, v in enumerate(glyph_order_enum):
        icon = shapes["glyphs"][v]
        pieces = svg_pieces(icon["svg"])
        navy = [p for ink, p in pieces if ink == "navy"]
        accent = [p for ink, p in pieces if ink == "accent"]
        glyphs[GLYPH_BASE + index] = (union_all(navy), icon["view"])
        if accent:
            if v != "AppMark":
                raise SystemExit("unexpected fixed colour in " + v)
            glyphs[ACCENT_CODE] = (union_all(accent), icon["view"])
    for base, group, names in ((VIEWER_BASE, "viewer", viewer_order), (CHAT_BASE, "chat", chat_order)):
        for index, v in enumerate(names):
            icon = shapes[group][v]
            glyphs[base + index] = (union_all([p for _, p in svg_pieces(icon["svg"])]), icon["view"])
    for j, b in enumerate(bot_order):
        mascot = shapes["mascots"][b]
        body_pieces = [p for ink, p in svg_pieces('<path fill="currentColor" d="%s"/>' % mascot["body"])]
        glyphs[BOT_BODY_BASE + j] = (union_all(body_pieces), 100.0)
        glyphs[BOT_EYES_BASE + j] = (eyes_path(mascot["eyes"]), 100.0)
    return glyphs


def main():
    glyph_order_enum = enum_variants(os.path.join(KIT, "icons.blood"), "Glyph")
    bot_order = enum_variants(os.path.join(KIT, "bot_icons.blood"), "BotKind")
    viewer_order = enum_variants(os.path.join(KIT, "icons.blood"), "ViewerGlyph")
    chat_order = enum_variants(os.path.join(KIT, "icons.blood"), "ChatGlyph")
    glyphs = build_glyph_table(glyph_order_enum, viewer_order, chat_order, bot_order)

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