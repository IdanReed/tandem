"""Dashboard screenshots and smoke checks (T2, PLAN.md §6).

usage: shots.py BASE_URL OUT_DIR

Visits the overview and two detail pages of the demo at desktop (1280px)
and phone (390px) widths, in light and dark, and saves full-page PNGs.
Fails on any page error, console error, failed or off-origin request,
HTTP error, or horizontal overflow at phone width, and when the scrolling
calendar or frequency chart shows a cut column at its left edge. On one
detail page it also changes the score bucket, which exercises the htmx
swap.
"""

import sys
from pathlib import Path

from playwright.sync_api import sync_playwright

PAGES = {
    "overview": "/",
    "meditate": "/u/idan/h/d0000000000000000000000000000002",
    "read-books": "/u/idan/h/d0000000000000000000000000000006",
}
VIEWPORTS = {
    "desktop": {"viewport": {"width": 1280, "height": 900}, "device_scale_factor": 1},
    "phone": {
        "viewport": {"width": 390, "height": 844},
        "device_scale_factor": 2,
        "is_mobile": True,
        "has_touch": True,
    },
}
SCHEMES = ["light", "dark"]

# For each scrolling SVG chart that overflows its box: the visible width
# beyond the label column, which must be a whole number of columns (app.js
# narrows the box), and that the box starts scrolled to the newest column.
CUT_COLUMNS = """() => [...document.querySelectorAll('.hscroll')].flatMap((box) => {
  const svg = box.querySelector('svg[data-col]');
  if (!svg) return [];
  const col = Number(svg.dataset.col), fixed = Number(svg.dataset.fixed);
  const width = svg.getBoundingClientRect().width;
  if (width <= box.clientWidth) return [];
  const problems = [];
  const rest = (box.clientWidth - fixed) % col;
  if (Math.abs(rest) > 0.5 && Math.abs(rest - col) > 0.5)
    problems.push(`${svg.getAttribute('aria-label')}: ${rest}px of a cut column`);
  if (Math.abs(box.scrollLeft) > 0.5)
    problems.push(`${svg.getAttribute('aria-label')}: not at the newest column`);
  return problems;
})"""


def main() -> int:
    base, out = sys.argv[1].rstrip("/"), Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    problems: list[str] = []
    shots = 0

    with sync_playwright() as p:
        browser = p.chromium.launch()
        for vp_name, vp in VIEWPORTS.items():
            for scheme in SCHEMES:
                ctx = browser.new_context(
                    color_scheme=scheme, timezone_id="UTC", locale="en-US", **vp
                )
                page = ctx.new_page()
                where = {"name": ""}

                def note(msg: str) -> None:
                    problems.append(f"[{where['name']}] {msg}")

                page.on("pageerror", lambda e: note(f"page error: {e}"))
                page.on(
                    "console",
                    lambda m: note(f"console {m.type}: {m.text}")
                    if m.type == "error"
                    else None,
                )
                page.on(
                    "requestfailed", lambda r: note(f"request failed: {r.url} {r.failure}")
                )
                page.on(
                    "request",
                    lambda r: note(f"off-origin request: {r.url}")
                    if not (r.url.startswith(base) or r.url.startswith("data:"))
                    else None,
                )
                page.on(
                    "response",
                    lambda r: note(f"HTTP {r.status}: {r.url}") if r.status >= 400 else None,
                )

                for name, path in PAGES.items():
                    shot = f"{name}-{vp_name}-{scheme}"
                    where["name"] = shot
                    resp = page.goto(base + path, wait_until="networkidle")
                    if resp is None or resp.status != 200:
                        note(f"status {resp.status if resp else 'none'}")
                        continue
                    if name != "overview":
                        page.wait_for_selector(".chart[data-chart=score] .uplot")
                        page.wait_for_selector(".chart[data-chart=bar] .uplot")
                    overflow = page.evaluate(
                        "() => document.documentElement.scrollWidth"
                        " - document.documentElement.clientWidth"
                    )
                    if overflow > 0:
                        note(f"horizontal overflow of {overflow}px")
                    for msg in page.evaluate(CUT_COLUMNS):
                        note(msg)
                    page.screenshot(path=str(out / f"{shot}.png"), full_page=True)
                    shots += 1

                # htmx: switch the score card to months and wait for the redraw.
                where["name"] = f"htmx-{vp_name}-{scheme}"
                page.goto(base + PAGES["meditate"], wait_until="networkidle")
                page.select_option("#score-card select", "month")
                page.wait_for_function(
                    "() => { const s = document.querySelector("
                    "'#score-card [data-chart] script');"
                    " return s && JSON.parse(s.textContent).bucket === 31"
                    " && document.querySelector('#score-card .uplot'); }"
                )
                if "score=month" not in page.url:
                    note(f"address bar not updated: {page.url}")
                ctx.close()
        browser.close()

    print(f"dashboard-shots: {shots} screenshots in {out}")
    if problems:
        print("dashboard-shots: FAILED", file=sys.stderr)
        for msg in problems:
            print(f"  {msg}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
