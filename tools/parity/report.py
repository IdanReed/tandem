#!/usr/bin/env python3
"""T5 parity: compare screenshot sets.

    report.py diff A B [--json FILE] [--files F ...]   run-to-run determinism (same app twice)
    report.py html --upstream U [--ours O] --screens S --out R

`diff` matches files by name and counts differing pixels (only the named
files with --files). `html` writes R/index.html (side by side, in
screens.json order), R/summary.json and, for every pair that exists on both
sides, R/pairs/<id>.png: upstream | ours | diff in one image, which is what
the reviewer agent reads (tools/parity/compare.md). Images of different
heights are diffed row-aligned (see aligned_diff).

Verdicts, per pair (and per file in `diff`):

    identical       every pixel equal
    near_identical  no channel differs by more than TOLERANCE
    match           the visible differences (channel delta > TOLERANCE) are
                    strokes at most MAX_STROKE px thick (a 3x3 erosion of the
                    mask is empty) covering at most MAX_AREA_PCT of the image:
                    anti-aliasing, hairlines and sub-3 px offsets
    different       anything else of the same size
    size_differs    different sizes (reported with row-alignment stats)
"""

from __future__ import annotations

import argparse
import difflib
import html
import json
import os
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

# A channel difference above this counts as "visibly different"; below it is
# anti-aliasing noise. Exact counts are reported too.
TOLERANCE = 24
# `match`: visible differences no thicker than this (px) ...
MAX_STROKE = 2
# ... over at most this share of the image (%).
MAX_AREA_PCT = 0.5

MATCHING = ("identical", "near_identical", "match")


def max_channel_diff(a: Image.Image, b: Image.Image) -> Image.Image:
    """Per pixel, the largest of the R, G, B differences ("L" image)."""
    r, g, bl = ImageChops.difference(a.convert("RGB"), b.convert("RGB")).split()
    return ImageChops.lighter(ImageChops.lighter(r, g), bl)


def visible_mask(a: Image.Image, b: Image.Image) -> Image.Image:
    return max_channel_diff(a, b).point(lambda v: 255 if v > TOLERANCE else 0)


def compare(a: Image.Image, b: Image.Image) -> dict:
    if a.size != b.size:
        return {"same_size": False, "size_a": list(a.size), "size_b": list(b.size),
                "verdict": "size_differs"}
    m = max_channel_diff(a, b)
    hist = m.histogram()
    total = a.size[0] * a.size[1]
    exact = total - hist[0]
    visible = sum(hist[TOLERANCE + 1:])
    mask = m.point(lambda v: 255 if v > TOLERANCE else 0)
    # Pixels whose whole (2k+1)^2 neighbourhood differs visibly: a blob
    # thicker than MAX_STROKE survives the erosion.
    solid = mask.filter(ImageFilter.MinFilter(2 * (MAX_STROKE // 2) + 1)).histogram()[255] if visible else 0
    pct = 100 * visible / total
    if exact == 0:
        verdict = "identical"
    elif visible == 0:
        verdict = "near_identical"
    elif solid == 0 and pct <= MAX_AREA_PCT:
        verdict = "match"
    else:
        verdict = "different"
    return {
        "same_size": True,
        "verdict": verdict,
        "pixels": total,
        "differing": exact,
        "visibly_differing": visible,
        "visible_pct": round(pct, 3),
        "solid": solid,
        "bbox": list(m.getbbox()) if exact else None,
        "visible_bbox": list(mask.getbbox()) if visible else None,
    }


def diff_image(a: Image.Image, b: Image.Image) -> Image.Image:
    """a faded to light grey, with pixels that differ visibly in red."""
    base = a.convert("L").point(lambda v: 150 + v * 105 // 255).convert("RGB")
    red = Image.new("RGB", a.size, (220, 0, 0))
    return Image.composite(red, base, visible_mask(a, b))


def _row_signatures(img: Image.Image) -> list[bytes]:
    """One coarse signature per row: 8 px wide boxes, 8 grey levels, so
    anti-aliasing rarely splits otherwise equal rows."""
    w, h = img.size
    small = img.convert("L").resize((max(1, w // 8), h), Image.Resampling.BOX)
    q = small.point(lambda v: v // 32).tobytes()
    sw = small.size[0]
    return [q[i * sw:(i + 1) * sw] for i in range(h)]


def align_rows(a: Image.Image, b: Image.Image) -> list[tuple[int | None, int | None]]:
    """Pairs the rows of a and b (difflib over row signatures). Equal and
    replaced runs pair top-aligned; a longer replaced run's extra rows, and
    inserted or deleted runs, pair with None."""
    sa, sb = _row_signatures(a), _row_signatures(b)
    # Blank rows (one grey level across) can't anchor a match, only extend
    # one, so equal content lines up rather than equal gaps.
    def blank(sig: bytes) -> bool:
        return sig.count(sig[:1]) == len(sig)

    out: list[tuple[int | None, int | None]] = []
    for op, i1, i2, j1, j2 in difflib.SequenceMatcher(blank, sa, sb, autojunk=False).get_opcodes():
        n = max(i2 - i1, j2 - j1)
        for k in range(n):
            ia = i1 + k if i1 + k < i2 else None
            jb = j1 + k if j1 + k < j2 else None
            out.append((ia, jb))
    return out


def aligned_diff(a: Image.Image, b: Image.Image) -> tuple[Image.Image, Image.Image, Image.Image, dict]:
    """For images of different heights (stitched pages): the rows of both
    re-spaced so equal content lines up, and a diff of the paired rows.
    Rows only upstream has are tinted orange in the diff, rows only ours has
    blue; paired rows are diffed as diff_image does. Returns (a', b', diff,
    stats)."""
    a, b = a.convert("RGB"), b.convert("RGB")
    w = max(a.size[0], b.size[0])
    pairs = align_rows(a, b)
    gap = (128, 128, 128)
    a2 = Image.new("RGB", (w, len(pairs)), gap)
    b2 = Image.new("RGB", (w, len(pairs)), gap)
    # Paste runs of consecutive rows at once.
    def paste_runs(src: Image.Image, dst: Image.Image, idx: list[int | None]) -> None:
        y = 0
        while y < len(idx):
            if idx[y] is None:
                y += 1
                continue
            start = y
            while y + 1 < len(idx) and idx[y + 1] is not None and idx[y + 1] == idx[y] + 1:
                y += 1
            dst.paste(src.crop((0, idx[start], src.size[0], idx[y] + 1)), (0, start))
            y += 1
    paste_runs(a, a2, [p[0] for p in pairs])
    paste_runs(b, b2, [p[1] for p in pairs])
    d = diff_image(a2, b2)
    only_a = [y for y, p in enumerate(pairs) if p[1] is None]
    only_b = [y for y, p in enumerate(pairs) if p[0] is None]
    draw = ImageDraw.Draw(d)
    for ys, colour in ((only_a, (255, 150, 0)), (only_b, (40, 110, 255))):
        for y in ys:
            draw.line([(0, y), (w - 1, y)], fill=colour)
    paired = [y for y, p in enumerate(pairs) if p[0] is not None and p[1] is not None]
    rowmask = visible_mask(a2, b2).resize((1, len(pairs)), Image.Resampling.BOX).tobytes()
    stats = {
        "rows_a": a.size[1],
        "rows_b": b.size[1],
        "paired_rows": len(paired),
        "paired_rows_visibly_differing": sum(1 for y in paired if rowmask[y]),
        "rows_only_a": len(only_a),
        "rows_only_b": len(only_b),
    }
    return a2, b2, d, stats


def pngs(d: Path) -> dict[str, Path]:
    return {p.name: p for p in sorted(d.glob("*.png"))}


def cmd_diff(args: argparse.Namespace) -> int:
    a, b = pngs(Path(args.a)), pngs(Path(args.b))
    names = sorted(set(a) | set(b))
    if args.files is not None:
        names = [n for n in names if n in set(args.files)]
    rows, counts = [], {"identical": 0, "near_identical": 0, "match": 0, "different": 0}
    for name in names:
        if name not in a or name not in b:
            rows.append({"file": name, "status": "only in " + ("B" if name in b else "A")})
            counts["different"] += 1
            continue
        ia, ib = Image.open(a[name]), Image.open(b[name])
        c = compare(ia, ib)
        v = c["verdict"] if c["verdict"] != "size_differs" else "different"
        counts[v] += 1
        if v != "identical":
            rows.append({"file": name, "status": v, **c})
    summary = {"a": str(args.a), "b": str(args.b), "compared": len(names), **counts, "details": rows}
    for side, key in ((args.a, "apk_a"), (args.b, "apk_b")):
        m = Path(side) / "manifest.json"
        if m.exists():
            summary[key] = json.loads(m.read_text()).get("apk_sha256")
    if summary.get("apk_a") and summary.get("apk_b"):
        summary["same_apk"] = summary["apk_a"] == summary["apk_b"]
    kind = "determinism" if summary.get("same_apk", True) else "change diff (different APKs)"
    print(f"{kind}: {len(names)} compared: {counts['identical']} identical, "
          f"{counts['near_identical']} near-identical (no channel delta > {TOLERANCE}), "
          f"{counts['match']} match, {counts['different']} different ({args.a} vs {args.b})")
    for r in rows:
        extra = ""
        if r.get("same_size"):
            extra = f" {r['differing']} px ({r['visibly_differing']} visible) bbox {r['bbox']}"
        elif "size_a" in r:
            extra = f" size {r['size_a']} vs {r['size_b']}"
        print(f"  {r['file']}: {r['status']}{extra}")
    if args.json:
        Path(args.json).write_text(json.dumps(summary, indent=2) + "\n")
    return 0


def label(img: Image.Image, text: str) -> Image.Image:
    bar = 44
    out = Image.new("RGB", (img.size[0], img.size[1] + bar), (255, 255, 255))
    out.paste(img, (0, bar))
    ImageDraw.Draw(out).text((10, 8), text, fill=(0, 0, 0), font_size=28)
    return out


def side_by_side(images: list[Image.Image], gap: int = 16) -> Image.Image:
    w = sum(i.size[0] for i in images) + gap * (len(images) - 1)
    h = max(i.size[1] for i in images)
    out = Image.new("RGB", (w, h), (128, 128, 128))
    x = 0
    for i in images:
        out.paste(i, (x, 0))
        x += i.size[0] + gap
    return out


def load_manifest(d: Path | None) -> dict:
    if d and (d / "manifest.json").exists():
        return json.loads((d / "manifest.json").read_text())
    return {"shots": []}


CSS = """
:root { --bg:#fafafa; --fg:#1b1b1b; --muted:#666; --card:#fff; --line:#ddd;
        --bad:#c62828; --ok:#2e7d32; --warn:#a15c00; }
@media (prefers-color-scheme: dark) {
  :root { --bg:#151515; --fg:#eee; --muted:#aaa; --card:#1f1f1f; --line:#333;
          --bad:#ef5350; --ok:#66bb6a; --warn:#ffb74d; } }
body { background:var(--bg); color:var(--fg); font:14px/1.4 system-ui, sans-serif;
       margin:0 auto; padding:16px; max-width:1600px; }
h1 { font-size:20px; } h2 { font-size:16px; margin:32px 0 8px; }
.meta, .muted { color:var(--muted); }
section.shot { background:var(--card); border:1px solid var(--line); border-radius:8px;
               padding:12px; margin:12px 0; }
.row { display:flex; gap:12px; flex-wrap:wrap; align-items:flex-start; }
figure { margin:0; flex:1 1 300px; max-width:420px; }
figure img { width:100%; height:auto; border:1px solid var(--line); }
figcaption { font-size:12px; color:var(--muted); }
.missing { border:1px dashed var(--line); padding:24px; text-align:center;
           color:var(--muted); border-radius:6px; }
.bad { color:var(--bad); } .ok { color:var(--ok); } .warn { color:var(--warn); }
code { font-size:12px; }
nav a { margin-right:10px; white-space:nowrap; }
label { cursor:pointer; }
body.only-diff section.same { display:none; }
"""


def cmd_html(args: argparse.Namespace) -> int:
    spec = json.loads(Path(args.screens).read_text())
    up_dir = Path(args.upstream)
    ours_dir = Path(args.ours) if args.ours and Path(args.ours).is_dir() else None
    out = Path(args.out)
    (out / "pairs").mkdir(parents=True, exist_ok=True)
    (out / "diff").mkdir(parents=True, exist_ok=True)
    up_m, ours_m = load_manifest(up_dir), load_manifest(ours_dir)
    up = {s["id"]: s for s in up_m["shots"]}
    ours = {s["id"]: s for s in ours_m["shots"]}
    order = {s["id"]: i for i, s in enumerate(spec["screens"])}
    ids = sorted(set(up) | set(ours),
                 key=lambda i: (order.get((up.get(i) or ours[i])["screen"], 1e9), i))

    def rel(p: Path) -> str:
        return os.path.relpath(p, out)

    def fig(side: str, shot: dict | None, d: Path | None) -> str:
        if shot is None or d is None:
            return f'<figure><div class="missing">{side}: not captured</div></figure>'
        if shot.get("absent"):
            return f'<figure><div class="missing">{side}: card absent ({html.escape(shot["note"])})</div></figure>'
        src = rel(d / shot["file"])
        return (f'<figure><a href="{src}"><img loading="lazy" src="{src}" alt="{side} {shot["id"]}"></a>'
                f'<figcaption>{side} · {shot["size"][0]}×{shot["size"][1]}'
                f'{"" if shot.get("settled", True) else " · <span class=warn>unsettled</span>"}'
                f'</figcaption></figure>')

    verdicts = ("identical", "near_identical", "match", "different", "size_differs")
    stats = {"pairs": 0, **{v: 0 for v in verdicts}, "one_side": 0}
    by_kind: dict[str, dict[str, int]] = {}
    details = []
    sections, current_screen = [], None
    for shot_id in ids:
        u, o = up.get(shot_id), ours.get(shot_id)
        s = u or o
        if s["screen"] != current_screen:
            current_screen = s["screen"]
            sections.append(f'<h2 id="{html.escape(current_screen)}">{html.escape(current_screen)}</h2>'
                            f'<p class="muted">{html.escape(s.get("describe", ""))} '
                            f'<code>{html.escape(json.dumps(s.get("state", {})))}</code></p>')
        verdict, cls, extra = "", "", ""
        both = u and o and not u.get("absent") and not o.get("absent")
        if both:
            stats["pairs"] += 1
            iu, io = Image.open(up_dir / u["file"]), Image.open(ours_dir / o["file"])
            c = compare(iu, io)
            v = c["verdict"]
            stats[v] += 1
            k = by_kind.setdefault(s.get("kind", "?"), {"pairs": 0, **{x: 0 for x in verdicts}})
            k["pairs"] += 1
            k[v] += 1
            if v in MATCHING:
                cls = "same"
            if v == "identical":
                verdict = '<span class="ok">pixel-identical</span>'
            elif c.get("same_size"):
                verdict = (f'<span class="{"ok" if v in MATCHING else "bad"}">{v.replace("_", "-")}: '
                           f'{c["visible_pct"]}% of pixels differ visibly</span>')
                dimg = diff_image(iu, io)
                dimg.save(out / "diff" / f"{shot_id}.png")
                extra = fig("diff", {"id": shot_id, "file": f"{shot_id}.png",
                                     "size": list(dimg.size)}, out / "diff")
                side_by_side([label(iu, "upstream"), label(io, "ours"), label(dimg, "diff")]).save(
                    out / "pairs" / f"{shot_id}.png")
            else:
                ua, ob, dimg, rows = aligned_diff(iu, io)
                c["rows"] = rows
                verdict = (f'<span class="bad">size differs: {c["size_a"]} vs {c["size_b"]}; '
                           f'row-aligned: {rows["paired_rows"]} rows paired '
                           f'({rows["paired_rows_visibly_differing"]} differ visibly), '
                           f'{rows["rows_only_a"]} only upstream, {rows["rows_only_b"]} only ours</span>')
                dimg.save(out / "diff" / f"{shot_id}.png")
                extra = fig("aligned diff", {"id": shot_id, "file": f"{shot_id}.png",
                                             "size": list(dimg.size)}, out / "diff")
                side_by_side([label(ua, "upstream (row-aligned)"), label(ob, "ours (row-aligned)"),
                              label(dimg, "diff: orange only upstream, blue only ours")]).save(
                    out / "pairs" / f"{shot_id}.png")
            details.append({"id": shot_id, "kind": s.get("kind"), **c})
        elif u and o:
            stats["one_side"] += int(bool(u.get("absent")) != bool(o.get("absent")))
            verdict = ('<span class="bad">shown by one app only</span>'
                       if bool(u.get("absent")) != bool(o.get("absent")) else "absent in both")
            cls = "" if bool(u.get("absent")) != bool(o.get("absent")) else "same"
        elif ours_dir:
            stats["one_side"] += 1
            verdict = '<span class="warn">captured on one side only</span>'
        sections.append(
            f'<section class="shot {cls}" id="{html.escape(shot_id)}"><div><b>{html.escape(shot_id)}</b> '
            f'{verdict}</div><div class="row">{fig("upstream", u, up_dir)}'
            f'{fig("ours", o, ours_dir)}{extra}</div></section>')

    screens_nav = " ".join(f'<a href="#{html.escape(s["id"])}">{html.escape(s["id"])}</a>'
                           for s in spec["screens"] if s["id"] in {x["screen"] for x in up.values()} |
                           {x["screen"] for x in ours.values()})
    ds = up_m.get("dataset") or ours_m.get("dataset") or {}
    dev = up_m.get("device", {})
    plain = f"{len(up)} upstream shots, {len(ours)} ours"
    summary = plain
    if ours_dir:
        matching = sum(stats[v] for v in MATCHING)
        plain += (f' · {stats["pairs"]} pairs: {matching} matching ({stats["identical"]} identical, '
                  f'{stats["near_identical"]} near-identical, {stats["match"]} match), '
                  f'{stats["different"]} different, {stats["size_differs"]} of different size, '
                  f'{stats["one_side"]} on one side only')
        summary += (f' · {stats["pairs"]} pairs: <span class="ok">{matching} matching</span> '
                    f'({stats["identical"]} identical, {stats["near_identical"]} near-identical, '
                    f'{stats["match"]} match), <span class="bad">{stats["different"]} different, '
                    f'{stats["size_differs"]} of different size</span>, {stats["one_side"]} on one side only')
    else:
        plain += " · no ours/ set yet (M3)"
        summary += ' · <span class="warn">no ours/ set yet (M3)</span>'
    page = f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Parity report</title><style>{CSS}</style></head>
<body>
<h1>T5 parity report</h1>
<p class="meta">{summary}<br>
dataset today {html.escape(str(ds.get("today")))} {html.escape(str(ds.get("time")))} {html.escape(str(ds.get("timezone")))} ·
device {html.escape(str(dev.get("wm_size", "")))} {html.escape(str(dev.get("wm_density", "")))} font {html.escape(str(dev.get("font_scale", "")))} ·
upstream {html.escape(str(up_m.get("source")))}<br>
tolerance: channel delta &gt; {TOLERANCE} is visible; a match has no visible stroke thicker than
{MAX_STROKE} px and at most {MAX_AREA_PCT}% visible pixels</p>
<p><label><input type="checkbox" onchange="document.body.classList.toggle('only-diff', this.checked)">
hide matching pairs</label></p>
<nav>{screens_nav}</nav>
{''.join(sections)}
</body></html>
"""
    (out / "index.html").write_text(page)
    result = {**stats, "matching": sum(stats[v] for v in MATCHING), "by_kind": by_kind,
              "tolerance": {"channel_delta": TOLERANCE, "max_stroke_px": MAX_STROKE,
                            "max_area_pct": MAX_AREA_PCT},
              "details": details}
    (out / "summary.json").write_text(json.dumps(result, indent=2) + "\n")
    print(f"report: {out / 'index.html'} ({plain})")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    d = sub.add_parser("diff")
    d.add_argument("a")
    d.add_argument("b")
    d.add_argument("--json")
    d.add_argument("--files", nargs="*", help="compare only these file names")
    h = sub.add_parser("html")
    h.add_argument("--upstream", required=True)
    h.add_argument("--ours")
    h.add_argument("--screens", required=True)
    h.add_argument("--out", required=True)
    args = ap.parse_args()
    return {"diff": cmd_diff, "html": cmd_html}[args.cmd](args)


if __name__ == "__main__":
    sys.exit(main())
