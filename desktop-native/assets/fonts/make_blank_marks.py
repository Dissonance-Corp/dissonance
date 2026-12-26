"""Builds blank-marks.ttf: an empty, zero-width glyph for every generic
combining diacritic (the blocks in `theme::MARK_BLOCKS`).

egui draws a box for a character no font has. Last in the fallback chain,
this font makes the marks Inter can't draw (Zalgo text in nicknames) vanish
instead. Run with fontTools installed:

    python make_blank_marks.py
"""

from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

BLOCKS = [
    (0x0300, 0x036F),
    (0x0483, 0x0489),
    (0x1AB0, 0x1AFF),
    (0x1DC0, 0x1DFF),
    (0x20D0, 0x20FF),
    (0xFE20, 0xFE2F),
]

fb = FontBuilder(1000, isTTF=True)
fb.setupGlyphOrder([".notdef", "blank"])
fb.setupCharacterMap({c: "blank" for a, b in BLOCKS for c in range(a, b + 1)})
empty = TTGlyphPen(None).glyph()
fb.setupGlyf({".notdef": empty, "blank": empty})
fb.setupHorizontalMetrics({".notdef": (0, 0), "blank": (0, 0)})
fb.setupHorizontalHeader(ascent=800, descent=-200)
fb.setupNameTable({"familyName": "Dissonance Blank Marks", "styleName": "Regular"})
fb.setupOS2(sTypoAscender=800, sTypoDescender=-200, usWinAscent=800, usWinDescent=200)
fb.setupPost()
fb.save(str(Path(__file__).with_name("blank-marks.ttf")))
