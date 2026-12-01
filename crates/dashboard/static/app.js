// Habits dashboard: draws the score and bar charts with uPlot from the JSON
// the server embeds in each [data-chart] element. All values and axis labels
// are computed server-side; this file only lays them out, one column per
// bucket like upstream's scrollable charts, starting at the newest bucket.
(() => {
  "use strict";

  const FONT_FAMILY = getComputedStyle(document.documentElement)
    .getPropertyValue("--font")
    .trim() || "sans-serif";
  const AXIS_FONT = `11px ${FONT_FAMILY}`;
  // Minimum column width per bucket (upstream: ~1.5 month-name widths for
  // the score chart, barWidth + margins for bars).
  const COLUMN = { score: 34, bar: 28 };
  const HEIGHT = { score: 236, bar: 220 };
  const charts = new Set();
  const dark = window.matchMedia("(prefers-color-scheme: dark)");

  function cssVar(el, name) {
    return getComputedStyle(el).getPropertyValue(name).trim();
  }

  function palette(el) {
    return {
      h: cssVar(el, "--h"),
      grid: cssVar(el, "--c20"),
      text: cssVar(el, "--c60"),
      card: cssVar(el, "--card"),
    };
  }

  function axisLabel(labels, i) {
    const l = labels[i];
    if (!l) return "";
    return l[1] ? `${l[0]}\n${l[1]}` : l[0];
  }

  function chartWidth(st) {
    const avail = Math.max(120, Math.floor(st.el.clientWidth));
    return Math.max(avail, st.data.values.length * COLUMN[st.kind]);
  }

  function xAxis(c, labels) {
    return {
      stroke: c.text,
      font: AXIS_FONT,
      size: 38,
      gap: 6,
      ticks: { show: false },
      grid: { show: false },
      splits: () => labels.map((_, i) => i),
      values: (u, splits) => splits.map((i) => axisLabel(labels, i)),
    };
  }

  function gridAxis(c, splits) {
    return {
      show: true,
      size: 0,
      ticks: { show: false },
      grid: { stroke: c.grid, width: 1 },
      splits: () => splits,
      values: (u, s) => s.map(() => ""),
    };
  }

  function scoreOptions(st, c) {
    const n = st.data.values.length;
    return {
      width: chartWidth(st),
      height: HEIGHT.score,
      padding: [12, 14, 0, 14],
      legend: { show: false },
      select: { show: false },
      cursor: {
        y: false,
        drag: { x: false, y: false, setScale: false },
        points: { size: 11, width: 2, stroke: c.card, fill: c.h },
      },
      scales: {
        x: { time: false, range: () => [-0.5, n - 0.5] },
        y: { range: () => [0, 100] },
      },
      axes: [xAxis(c, st.data.labels), gridAxis(c, [0, 20, 40, 60, 80, 100])],
      series: [
        {},
        {
          stroke: c.h,
          width: 2,
          points: { show: true, size: 9, width: 2, stroke: c.card, fill: c.h },
        },
      ],
    };
  }

  function barOptions(st, c) {
    const { values, texts } = st.data;
    const n = values.length;
    const max = Math.max(1, ...values.map((v) => v / 1000));
    const drawLabels = (u) => {
      const ctx = u.ctx;
      const px = uPlot.pxRatio;
      ctx.save();
      ctx.fillStyle = c.h;
      ctx.font = `${Math.round(11 * px)}px ${FONT_FAMILY}`;
      ctx.textAlign = "center";
      ctx.textBaseline = "bottom";
      for (let i = 0; i < n; i++) {
        if (values[i] <= 0) continue;
        const x = u.valToPos(i, "x", true);
        const y = u.valToPos(values[i] / 1000, "y", true);
        ctx.fillText(texts[i], x, y - 4 * px);
      }
      ctx.restore();
    };
    return {
      width: chartWidth(st),
      height: HEIGHT.bar,
      padding: [24, 8, 0, 8],
      legend: { show: false },
      select: { show: false },
      cursor: { show: false },
      scales: {
        x: { time: false, range: () => [-0.5, n - 0.5] },
        y: { range: () => [0, max] },
      },
      axes: [
        xAxis(c, st.data.labels),
        gridAxis(c, [0, 0.2, 0.4, 0.6, 0.8].map((p) => p * max)),
      ],
      series: [
        {},
        {
          stroke: c.h,
          fill: c.h,
          width: 0,
          points: { show: false },
          paths: uPlot.paths.bars({ size: [0.6, 14], radius: 0.2 }),
        },
      ],
      hooks: { draw: [drawLabels] },
    };
  }

  // Upstream ScoreChart prints 100%..20% under each grid line; they stay put
  // while the data scrolls.
  function placeYLabels(st) {
    const u = st.plot;
    st.overlay.textContent = "";
    const top = u.bbox.top / uPlot.pxRatio;
    for (const v of [100, 80, 60, 40, 20]) {
      const span = document.createElement("span");
      span.textContent = `${v}%`;
      span.style.top = `${top + u.valToPos(v, "y") + 3}px`;
      st.overlay.appendChild(span);
    }
  }

  // uPlot lays out asynchronously: scroll and place labels once drawn.
  function afterDraw(st) {
    if (!st.scrolled) {
      st.scroll.scrollLeft = st.scroll.scrollWidth;
      st.scrolled = true;
    }
    if (st.overlay) placeYLabels(st);
  }

  function draw(st) {
    if (st.plot) st.plot.destroy();
    const c = palette(st.el);
    const opts = st.kind === "score" ? scoreOptions(st, c) : barOptions(st, c);
    opts.hooks = opts.hooks || {};
    opts.hooks.draw = (opts.hooks.draw || []).concat([() => afterDraw(st)]);
    const n = st.data.values.length;
    const xs = Array.from({ length: n }, (_, i) => i);
    const ys =
      st.kind === "score"
        ? st.data.values.map((v) => v * 100)
        : st.data.values.map((v) => v / 1000);
    st.scrolled = false;
    st.width = st.el.clientWidth;
    st.plot = new uPlot(opts, [xs, ys], st.inner);
  }

  function mount(el) {
    if (el.dataset.mounted) return;
    const json = el.querySelector('script[type="application/json"]');
    if (!json || typeof uPlot === "undefined") return;
    el.dataset.mounted = "1";
    const scroll = document.createElement("div");
    scroll.className = "chart-scroll";
    const inner = document.createElement("div");
    scroll.appendChild(inner);
    el.appendChild(scroll);
    const st = {
      el,
      kind: el.dataset.chart,
      data: JSON.parse(json.textContent),
      scroll,
      inner,
      overlay: null,
      plot: null,
      width: 0,
      scrolled: false,
    };
    if (st.kind === "score") {
      st.overlay = document.createElement("div");
      st.overlay.className = "ylabels";
      el.appendChild(st.overlay);
    }
    draw(st);
    charts.add(st);
    new ResizeObserver(() => {
      if (!el.isConnected) return;
      if (Math.abs(el.clientWidth - st.width) >= 1) {
        st.width = el.clientWidth;
        st.scrolled = false;
        st.plot.setSize({ width: chartWidth(st), height: HEIGHT[st.kind] });
      }
    }).observe(el);
  }

  // The calendar and the frequency punchcard are SVGs in an rtl `.hscroll`,
  // so they start at the newest column. Narrow that viewport to the label
  // column plus a whole number of data columns (the SVG declares both
  // widths), right-aligned in the card, so the leftmost visible column and
  // its labels are never cut at the card's edge. The leftover few pixels
  // stay empty on the left.
  function snap(box) {
    const svg = box.querySelector(":scope > svg[data-col]");
    if (!svg) return;
    const col = Number(svg.dataset.col);
    const fixed = Number(svg.dataset.fixed);
    box.style.width = "";
    const avail = box.clientWidth;
    if (!(col > 0) || svg.getBoundingClientRect().width <= avail) return;
    const columns = Math.max(1, Math.floor((avail - fixed) / col));
    box.style.width = `${fixed + columns * col}px`;
  }

  function mountScroller(box) {
    if (box.dataset.snapped || !box.parentElement) return;
    box.dataset.snapped = "1";
    snap(box);
    new ResizeObserver(() => {
      if (box.isConnected) snap(box);
    }).observe(box.parentElement);
  }

  function init(root) {
    const scope = root && root.querySelectorAll ? root : document;
    if (scope.matches && scope.matches("[data-chart]")) mount(scope);
    scope.querySelectorAll("[data-chart]").forEach(mount);
    scope.querySelectorAll(".hscroll").forEach(mountScroller);
  }

  // Colours come from CSS; redraw when the scheme flips.
  dark.addEventListener("change", () => {
    for (const st of charts) {
      if (st.el.isConnected) draw(st);
      else charts.delete(st);
    }
  });

  if (window.htmx) {
    htmx.onLoad(init);
  } else {
    document.addEventListener("DOMContentLoaded", () => init(document));
  }
})();
