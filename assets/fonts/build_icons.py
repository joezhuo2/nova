import copy
import json
import math
import pathlib
import sys
import urllib.request

from fontTools import subset
from fontTools.pens.recordingPen import RecordingPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.svgLib.path import parse_path
from fontTools.ttLib import TTFont

HERE = pathlib.Path(__file__).resolve().parent
CACHE = HERE.parents[1] / "target" / "fluent"
BASE = "https://raw.githubusercontent.com/microsoft/fluentui-system-icons/main/"

SCALE = 1.2
DISC = (0xEA3B, "DOT", 0.465)
FEATHER = (0xF8F0, "FEATHER", 1.4)
FEATHER_LINES = [
    "M14.086 18.412A2 2 0 0 1 12.67 19H5v-7.672a2 2 0 0 1 .586-1.414L11.75 3.75a6 6 0 1 1 8.49 8.49z",
    "M16 8 2 22",
    "M17.488 15H9",
]

ICONS = [
    (0xE700, "MENU", "navigation"),
    (0xE709, "SHIP", "airplane"),
    (0xE70B, "memory NOTES", "note"),
    (0xE70D, "CHEVRON_DOWN", "chevron_down"),
    (0xE70E, "CHEVRON_UP", "chevron_up"),
    (0xE70F, "EDIT", "edit"),
    (0xE710, "ADD", "add"),
    (0xE711, "CROSS", "dismiss"),
    (0xE712, "MORE", "more_horizontal"),
    (0xE713, "GEAR", "settings"),
    (0xE718, "PIN", "pin", 1.3),
    (0xE71A, "STOP_ICON", "stop"),
    (0xE71B, "PLUG", "link"),
    (0xE720, "MIC", "mic"),
    (0xE721, "FIND", "search"),
    (0xE724, "MESSAGE", "send"),
    (0xE72C, "REFRESH", "arrow_clockwise", 1.4),
    (0xE72E, "LOCK", "lock_closed"),
    (0xE738, "REMOVE", "subtract"),
    (0xE73E, "CHECK", "checkmark", 0.97),
    (0xE74D, "DELETE", "delete"),
    (0xE74E, "SAVE", "save"),
    (0xE753, "CLOUD", "cloud"),
    (0xE756, "TERMINAL", "window_console"),
    (0xE76B, "CHEVRON_LEFT", "chevron_left"),
    (0xE76C, "CHEVRON_RIGHT", "chevron_right"),
    (0xE768, "RESUME", "play"),
    (0xE769, "PAUSE", "pause"),
    (0xE774, "GLOBE", "globe"),
    (0xE77B, "LOGIN", "person"),
    (0xE783, "Status::Error", "error_circle"),
    (0xE7A7, "REWIND", "arrow_undo"),
    (0xE7BE, "ROLE", "hat_graduation"),
    (0xE7BA, "MAX_WARNING", "warning"),
    (0xE7C1, "GOAL", "flag"),
    (0xE823, "CLOCK", "clock"),
    (0xE838, "EXPLORE", "folder_open"),
    (0xE842, "PINNED", "pin"),
    (0xE890, "VIEW", "eye"),
    (0xE895, "Status::Working", "arrow_sync", 1.07),
    (0xE896, "EXPORT", "arrow_download"),
    (0xE897, "ASK", "question"),
    (0xE898, "TO_TOP", "arrow_upload"),
    (0xE8A5, "LOG", "document"),
    (0xE8A7, "OPEN", "open"),
    (0xE8AB, "HANDOFF", "arrow_swap"),
    (0xE8B7, "FOLDER_ICON", "folder"),
    (0xE8BB, "CLOSE", "dismiss", 1.67),
    (0xE8BD, "Status::Waiting", "chat"),
    (0xE8BE, "LEAF", "leaf_one"),
    (0xE8C8, "COPY", "copy", 1.05),
    (0xE8EA, "PHONE", "phone"),
    (0xE8F2, "CHATS", "chat_multiple"),
    (0xE8F4, "NEW_FOLDER", "folder_add"),
    (0xE90A, "COMMENTS", "comment"),
    (0xE90C, "TOGGLE", "panel_left"),
    (0xE90F, "REPAIR", "wrench"),
    (0xE91B, "PICTURE", "image"),
    (0xE921, "MINIMIZE", "subtract", 1.4),
    (0xE922, "MAXIMIZE", "square", 1.4),
    (0xE923, "RESTORE", "square_multiple", 1.25),
    (0xE930, "ALWAYS_ICON", "checkmark_circle"),
    (0xE943, "CODE", "code", 1.0),
    (0xE945, "BOLT", "flash"),
    (0xE95E, "HEALTH", "heart_pulse"),
    (0xE9D2, "CHART", "data_area"),
    (0xE9D9, "ACTIVITY", "pulse"),
    (0xEA18, "SHIELD", "shield"),
    (0xEA3A, "RING", "circle"),
    (0xEA80, "IDEAS", "lightbulb"),
    (0xEA86, "PUZZLE", "puzzle_piece"),
    (0xEA8F, "NEEDS", "alert"),
    (0xEB3C, "RULER", "ruler"),
    (0xEB9F, "IMAGE", "image"),
    (0xEBE8, "BUG", "bug"),
    (0xEC4A, "SPEED", "top_speed"),
    (0xED15, "FEEDBACK", "person_feedback"),
    (0xED1A, "HIDE", "eye_off"),
    (0xF003, "BRANCH", "branch_fork"),
]


def fetch(name):
    CACHE.mkdir(parents=True, exist_ok=True)
    path = CACHE / pathlib.Path(name).name
    if not path.exists():
        path.write_bytes(urllib.request.urlopen(BASE + name).read())
    return path


def feather(upem):
    unit, half = upem / 24 * 1.08, FEATHER[2] / 2
    pen = TTGlyphPen(None)
    for line in FEATHER_LINES:
        path = RecordingPen()
        parse_path(line, path)
        points = []
        for step, args in path.value:
            if step == "curveTo":
                points += [tuple((1 - t) ** 3 * p + 3 * (1 - t) ** 2 * t * q + 3 * (1 - t) * t * t * r + t ** 3 * e for p, q, r, e in zip(points[-1], *args)) for t in (k / 6 for k in range(1, 7))]
            elif step == "closePath":
                points.append(points[0])
            elif args:
                points.append(args[0])
        for (ax, ay), (bx, by) in zip(points, points[1:]):
            far = math.hypot(bx - ax, by - ay)
            if far < 0.01:
                continue
            turn = math.atan2(by - ay, bx - ax)
            ends = [(x + half * math.cos(turn + side + math.pi / 6 * k), y + half * math.sin(turn + side + math.pi / 6 * k)) for x, y, side in ((bx, by, -math.pi / 2), (ax, ay, math.pi / 2)) for k in range(7)]
            ends = [(round(upem / 2 + (x - 12) * unit), round(upem / 2 - (y - 12) * unit)) for x, y in ends]
            pen.moveTo(ends[0])
            for end in ends[1:]:
                pen.lineTo(end)
            pen.closePath()
    return pen.glyph()


def main():
    ttf = fetch("fonts/FluentSystemIcons-Regular.ttf")
    names = json.loads(fetch("fonts/FluentSystemIcons-Regular.json").read_text())
    wanted = {cp: names[f"ic_fluent_{icon}_20_regular"] for cp, _, icon, *_ in ICONS}

    font = TTFont(ttf)
    options = subset.Options()
    options.layout_features = []
    options.name_IDs = []
    options.notdef_outline = True
    options.glyph_names = False
    sub = subset.Subsetter(options)
    sub.populate(unicodes=set(wanted.values()))
    sub.subset(font)

    source = font.getBestCmap()
    upem = font["head"].unitsPerEm
    glyf = font["glyf"]
    cmap = {}
    for cp, _, icon, *extra in ICONS:
        name = f"icon{cp:04X}"
        glyph = copy.deepcopy(glyf[source[wanted[cp]]])
        glyph.recalcBounds(glyf)
        scale = extra[0] if extra else SCALE
        cx, cy = (glyph.xMin + glyph.xMax) / 2, (glyph.yMin + glyph.yMax) / 2
        glyph.coordinates.translate((-cx, -cy))
        glyph.coordinates.scale((scale, scale))
        glyph.coordinates.translate((upem / 2, upem / 2))
        glyph.recalcBounds(glyf)
        glyf[name] = glyph
        font["hmtx"][name] = (upem, glyph.xMin)
        cmap[cp] = name

    pen = TTGlyphPen(None)
    radius = DISC[2] * upem / math.cos(math.pi / 8)
    pen.qCurveTo(*[(upem / 2 + radius * math.cos(math.pi / 8 * (2 * k + 1)), upem / 2 + radius * math.sin(math.pi / 8 * (2 * k + 1))) for k in range(8)], None)
    pen.closePath()
    glyf["disc"] = pen.glyph()
    glyf["disc"].recalcBounds(glyf)
    font["hmtx"]["disc"] = (upem, glyf["disc"].xMin)
    cmap[DISC[0]] = "disc"

    glyf["feather"] = feather(upem)
    glyf["feather"].recalcBounds(glyf)
    font["hmtx"]["feather"] = (upem, glyf["feather"].xMin)
    cmap[FEATHER[0]] = "feather"

    for table in font["cmap"].tables:
        table.cmap = dict(cmap) if table.isUnicode() else {}
    font["cmap"].tables = [t for t in font["cmap"].tables if t.cmap]
    sub = subset.Subsetter(options)
    sub.populate(unicodes=set(cmap))
    sub.subset(font)

    for tag in ("GSUB", "GPOS", "GDEF", "DSIG", "kern"):
        if tag in font:
            del font[tag]

    font["hhea"].ascent, font["hhea"].descent, font["hhea"].lineGap = upem, 0, 0
    os2 = font["OS/2"]
    os2.sTypoAscender, os2.sTypoDescender, os2.sTypoLineGap = upem, 0, 0
    os2.usWinAscent, os2.usWinDescent = upem, 0
    os2.fsSelection &= ~(1 << 7)

    font["name"].names = []
    for platform, enc, lang in ((3, 1, 0x409), (1, 0, 0)):
        for name_id, text in ((1, "Nova Icons"), (2, "Regular"), (3, "Nova Icons"), (4, "Nova Icons"), (6, "NovaIcons-Regular")):
            font["name"].setName(text, name_id, platform, enc, lang)

    font.save(HERE / "NovaIcons.ttf")


if __name__ == "__main__":
    sys.exit(main())
