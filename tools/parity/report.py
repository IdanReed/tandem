#!/usr/bin/env python3
"""T5 parity: compare screenshot sets.

    report.py diff A B [--json FILE]     run-to-run determinism (same app twice)
    report.py html --upstream U [--ours O] --screens S --out R

`diff` matches files by name and counts differing pixels. `html` writes
R/index.html (side by side, in screens.json order) and, for every pair that
exists on both sides, R/pairs/<id>.png: upstream | ours | diff in one image,
which is what the reviewer agent reads (tools/parity/compare.md).
"""

from __future__ import annotations

import argparse
import html
import json
import os
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw

# A channel difference above this counts as "visibly different"; below it is
# anti-aliasing noise. Exact counts are reported too.
TOLERANCE = 24


def max_channel_diff(a: Image.Image, b: Image.Image) -> Image.Image:
    """Per pixel, the largest of the R, G, B differences ("L" image)."""
    r, g, bl = ImageChops.difference(a.convert("RGB"), b.convert("RGB")).split()
    return ImageChops.lighter(ImageChops.lighter(r, g), bl)


def compare(a: Image.Image, b: Image.Image) -> dict:
    if a.size != b.size:
        return {"same_size": False, "size_a": list(a.size), "size_b": list(b.size)}
    m = max_channel_diff(a, b)
    hist = m.histogram()
    total = a.size[0] * a.size[1]
    exact = total - hist[0]
    visible = sum(hist[TOLERANCE + 1:])
    return {
        "same_size": True,
        "pixels": total,
        "differing": exact,
        "visibly_differing": visible,
        "visible_pct": round(100 * visible / total, 3),
        "bbox": list(m.getbbox()) if exact else None,
    }


def diff_image(a: Image.Image, b: Image.Image) -> Image.Image:
    """a faded to light grey, with pixels that differ visibly in red."""
    base = a.convert("L").point(lambda v: 150 + v * 105 // 255).convert("RGB")
    mask = max_channel_diff(a, b).point(lambda v: 255 if v > TOLERANCE else 0)
    red = Image.new("RGB", a.size, (220, 0, 0))
    return Image.composite(red, base, mask)


def pngs(d: Path) -> dict[str, Path]:
    return {p.name: p for p in sorted(d.glob("*.png"))}


def cmd_diff(args: argparse.Namespace) -> int:
    a, b = pngs(Path(args.a)), pngs(Path(args.b))
    rows, identical, near, differ = [], 0, 0, 0
    for name in sorted(set(a) | set(b)):
        if name not in a or name not in b:
            rows.append({"file": name, "status": "only in " + ("B" if name in b else "A")})
            differ += 1
            continue
        ia, ib = Image.open(a[name]), Image.open(b[name])
        if ia.size == ib.size and ia.convert("RGB").tobytes() == ib.convert("RGB").tobytes():
            identical += 1
            continue
        c = compare(ia, ib)
        if c.get("same_size") and c["visibly_differing"] == 0:
            near += 1
            rows.append({"file": name, "status": "near-identical", **c})
        else:
            differ += 1
            rows.append({"file": name, "status": "differs", **c})
    summary = {"a": str(args.a), "b": str(args.b), "identical": identical,
               "near_identical": near, "different": differ, "details": rows}
    print(f"determinism: {identical} identical, {near} near-identical (no channel delta > "
          f"{TOLERANCE}), {differ} different ({args.a} vs {args.b})")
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

    stats = {"pairs": 0, "identical": 0, "different": 0, "one_side": 0}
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
            if c.get("same_size") and c["differing"] == 0:
                stats["identical"] += 1
                verdict, cls = "pixel-identical", "same"
            else:
                stats["different"] += 1
                if c.get("same_size"):
                    verdict = (f'<span class="bad">{c["visible_pct"]}% of pixels differ visibly</span>')
                    dimg = diff_image(iu, io)
                    dimg.save(out / "diff" / f"{shot_id}.png")
                    extra = fig("diff", {"id": shot_id, "file": f"{shot_id}.png",
                                         "size": list(dimg.size)}, out / "diff")
                    panels = [label(iu, "upstream"), label(io, "ours"), label(dimg, "diff")]
                else:
                    verdict = (f'<span class="bad">size differs: {c["size_a"]} vs {c["size_b"]}</span>')
                    panels = [label(iu, "upstream"), label(io, "ours")]
                side_by_side(panels).save(out / "pairs" / f"{shot_id}.png")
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
        plain += (f' · {stats["pairs"]} pairs: {stats["identical"]} identical, '
                  f'{stats["different"]} different, {stats["one_side"]} on one side only')
        summary += (f' · {stats["pairs"]} pairs: <span class="ok">{stats["identical"]} identical</span>, '
                    f'<span class="bad">{stats["different"]} different</span>, '
                    f'{stats["one_side"]} on one side only')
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
upstream {html.escape(str(up_m.get("source")))}</p>
<p><label><input type="checkbox" onchange="document.body.classList.toggle('only-diff', this.checked)">
hide identical pairs</label></p>
<nav>{screens_nav}</nav>
{''.join(sections)}
</body></html>
"""
    (out / "index.html").write_text(page)
    (out / "summary.json").write_text(json.dumps(stats, indent=2) + "\n")
    print(f"report: {out / 'index.html'} ({plain})")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    d = sub.add_parser("diff")
    d.add_argument("a")
    d.add_argument("b")
    d.add_argument("--json")
    h = sub.add_parser("html")
    h.add_argument("--upstream", required=True)
    h.add_argument("--ours")
    h.add_argument("--screens", required=True)
    h.add_argument("--out", required=True)
    args = ap.parse_args()
    return {"diff": cmd_diff, "html": cmd_html}[args.cmd](args)


if __name__ == "__main__":
    sys.exit(main())
