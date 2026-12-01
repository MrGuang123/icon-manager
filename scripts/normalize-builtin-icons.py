#!/usr/bin/env python3
"""Normalize builtin PNG icons to 1024x1024 RGBA with uniform macOS icon margins.

Operations performed on each PNG under src-tauri/resources/builtin-icons/:
1. If the image is fully opaque (no transparency), detect whether its exterior
   is a dark solid backdrop, a light/checkerboard neutral backdrop, or a
   uniform corner color, and remove only the border-connected exterior while
   anti-aliasing the transition edge. Aborts removal if >60% of the canvas
   would be cleared.
2. Measure the true subject bounding box using an alpha threshold (> 16) so
   faint edge glow/noise does not skew sizing.
3. Re-frame the subject centered inside a square canvas at a uniform content
   ratio (default 0.83, ~8.5% transparent margin per side matching macOS icon
   guidelines) while preserving soft outer anti-aliasing/glow inside the margin,
   then resize with Lanczos to 1024x1024.
4. Zero RGB on fully transparent pixels and save with lossless PNG optimization.

ICNS files are never modified.
"""

from __future__ import annotations

import argparse
import base64
import html
import io
import os
from collections import deque
from dataclasses import dataclass
from pathlib import Path
from typing import Callable

from PIL import Image

DEFAULT_ROOT = Path("src-tauri/resources/builtin-icons")
ALPHA_BBOX_THRESHOLD = 16
MAX_BG_CLEAR_RATIO = 0.60


@dataclass
class ProcessResult:
    rel_path: str
    orig_size: tuple[int, int]
    orig_mode: str
    orig_bytes: int
    new_size: tuple[int, int]
    new_bytes: int
    bg_action: str
    orig_content_ratio: tuple[float, float]
    new_content_ratio: tuple[float, float]
    before_thumb_b64: str
    after_thumb_b64: str
    tight_thumb_b64: str


def is_opaque_image(im: Image.Image) -> bool:
    if im.mode not in ("RGBA", "LA", "PA"):
        return True
    rgba = im.convert("RGBA")
    min_alpha, _ = rgba.getchannel("A").getextrema()
    return min_alpha >= 250


def border_pixels(px, w: int, h: int) -> list[tuple[int, int, int]]:
    samples: list[tuple[int, int, int]] = []
    step_x = max(1, w // 64)
    step_y = max(1, h // 64)
    for x in range(0, w, step_x):
        samples.append(px[x, 0][:3])
        samples.append(px[x, h - 1][:3])
    for y in range(0, h, step_y):
        samples.append(px[0, y][:3])
        samples.append(px[w - 1, y][:3])
    return samples


def color_dist(a: tuple[int, int, int], b: tuple[int, int, int]) -> int:
    return abs(a[0] - b[0]) + abs(a[1] - b[1]) + abs(a[2] - b[2])


def detect_backdrop_classifier(
    px, w: int, h: int
) -> tuple[str, Callable[[int, int, int], bool], Callable[[int, int, int], float] | None]:
    """Return (label, is_bg_pixel, edge_alpha_fn) for an opaque image."""
    samples = border_pixels(px, w, h)
    total = len(samples)

    dark_count = sum(1 for r, g, b in samples if max(r, g, b) <= 32)
    if dark_count / total >= 0.85:
        def is_dark(r: int, g: int, b: int) -> bool:
            return max(r, g, b) <= 28

        def dark_edge_alpha(r: int, g: int, b: int) -> float:
            m = max(r, g, b)
            if m <= 24:
                return 0.0
            if m < 72:
                return (m - 24) / (72 - 24)
            return 1.0

        return ("去除黑色实底", is_dark, dark_edge_alpha)

    light_neutral_count = sum(
        1 for r, g, b in samples if min(r, g, b) >= 180 and (max(r, g, b) - min(r, g, b)) <= 22
    )
    if light_neutral_count / total >= 0.85:
        def is_light_neutral(r: int, g: int, b: int) -> bool:
            hi = max(r, g, b)
            lo = min(r, g, b)
            return lo >= 175 and (hi - lo) <= 24

        def light_edge_alpha(r: int, g: int, b: int) -> float:
            hi = max(r, g, b)
            lo = min(r, g, b)
            sat = hi - lo
            # Softly fade neutral light fringe pixels right along the outer boundary
            if sat <= 32 and lo >= 155:
                return max(0.0, min(1.0, (205 - lo) / 50.0))
            return 1.0

        return ("去除浅色/伪透明棋盘底", is_light_neutral, light_edge_alpha)

    corners = [px[0, 0][:3], px[w - 1, 0][:3], px[0, h - 1][:3], px[w - 1, h - 1][:3]]
    ref = corners[0]
    if all(color_dist(c, ref) <= 24 for c in corners[1:]):
        def is_solid(r: int, g: int, b: int) -> bool:
            return color_dist((r, g, b), ref) <= 36

        return ("去除单色实底", is_solid, None)

    return ("保留不透明原图", lambda _r, _g, _b: False, None)


def remove_opaque_backdrop(rgba: Image.Image) -> tuple[Image.Image, str]:
    w, h = rgba.size
    out = rgba.copy()
    px = out.load()
    label, is_bg, edge_alpha_fn = detect_backdrop_classifier(px, w, h)
    if label == "保留不透明原图":
        return out, label

    visited = bytearray(w * h)
    queue: deque[tuple[int, int]] = deque()

    def try_seed(x: int, y: int) -> None:
        idx = y * w + x
        if visited[idx]:
            return
        r, g, b, _ = px[x, y]
        if is_bg(r, g, b):
            visited[idx] = 1
            queue.append((x, y))

    for x in range(w):
        try_seed(x, 0)
        try_seed(x, h - 1)
    for y in range(1, h - 1):
        try_seed(0, y)
        try_seed(w - 1, y)

    cleared = 0
    while queue:
        x, y = queue.popleft()
        cleared += 1
        if x > 0:
            ni = y * w + (x - 1)
            if not visited[ni]:
                r, g, b, _ = px[x - 1, y]
                if is_bg(r, g, b):
                    visited[ni] = 1
                    queue.append((x - 1, y))
        if x + 1 < w:
            ni = y * w + (x + 1)
            if not visited[ni]:
                r, g, b, _ = px[x + 1, y]
                if is_bg(r, g, b):
                    visited[ni] = 1
                    queue.append((x + 1, y))
        if y > 0:
            ni = (y - 1) * w + x
            if not visited[ni]:
                r, g, b, _ = px[x, y - 1]
                if is_bg(r, g, b):
                    visited[ni] = 1
                    queue.append((x, y - 1))
        if y + 1 < h:
            ni = (y + 1) * w + x
            if not visited[ni]:
                r, g, b, _ = px[x, y + 1]
                if is_bg(r, g, b):
                    visited[ni] = 1
                    queue.append((x, y + 1))

    ratio = cleared / float(w * h)
    if cleared == 0 or ratio > MAX_BG_CLEAR_RATIO:
        return rgba.copy(), f"放弃去底（清除占比 {ratio * 100:.1f}%）"

    # Clear exterior mask pixels
    for y in range(h):
        row = y * w
        for x in range(w):
            if visited[row + x]:
                px[x, y] = (0, 0, 0, 0)

    # Smooth 2-pixel transition fringe adjacent to removed exterior
    if edge_alpha_fn is not None:
        frontier: list[tuple[int, int]] = []
        for y in range(h):
            row = y * w
            for x in range(w):
                if visited[row + x]:
                    continue
                if (
                    (x > 0 and visited[row + x - 1])
                    or (x + 1 < w and visited[row + x + 1])
                    or (y > 0 and visited[row - w + x])
                    or (y + 1 < h and visited[row + w + x])
                ):
                    frontier.append((x, y))

        second_ring: list[tuple[int, int]] = []
        seen_edge = set(frontier)
        for x, y in frontier:
            r, g, b, a = px[x, y]
            factor = edge_alpha_fn(r, g, b)
            new_a = int(round(a * factor))
            px[x, y] = (0, 0, 0, 0) if new_a == 0 else (r, g, b, new_a)
            if factor < 0.9:
                for nx, ny in ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)):
                    if 0 <= nx < w and 0 <= ny < h and not visited[ny * w + nx] and (nx, ny) not in seen_edge:
                        seen_edge.add((nx, ny))
                        second_ring.append((nx, ny))

        for x, y in second_ring:
            r, g, b, a = px[x, y]
            factor = edge_alpha_fn(r, g, b)
            if factor < 1.0:
                new_a = int(round(a * (0.35 + 0.65 * factor)))
                px[x, y] = (0, 0, 0, 0) if new_a == 0 else (r, g, b, new_a)

    return out, f"{label}（移除 {ratio * 100:.1f}%）"


def alpha_bbox(rgba: Image.Image, threshold: int = ALPHA_BBOX_THRESHOLD) -> tuple[int, int, int, int] | None:
    mask = rgba.getchannel("A").point(lambda v: 255 if v > threshold else 0)
    return mask.getbbox()


def content_ratio_of(rgba: Image.Image) -> tuple[float, float]:
    w, h = rgba.size
    bbox = alpha_bbox(rgba)
    if not bbox:
        return (0.0, 0.0)
    return ((bbox[2] - bbox[0]) / w, (bbox[3] - bbox[1]) / h)


def reframe_square(rgba: Image.Image, target_size: int, content_ratio: float) -> Image.Image:
    """Center the thresholded subject inside a square canvas at content_ratio."""
    w, h = rgba.size
    bbox = alpha_bbox(rgba)
    if not bbox:
        return rgba.resize((target_size, target_size), Image.Resampling.LANCZOS)

    x0, y0, x1, y1 = bbox
    bw = x1 - x0
    bh = y1 - y0
    bmax = max(bw, bh)
    cx = (x0 + x1) / 2.0
    cy = (y0 + y1) / 2.0

    # Square window side length in source pixels such that bmax / side == content_ratio
    side = max(1, int(round(bmax / content_ratio)))
    win_left = int(round(cx - side / 2.0))
    win_top = int(round(cy - side / 2.0))

    canvas = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    # Intersect source image with [win_left, win_top, win_left + side, win_top + side]
    src_l = max(0, win_left)
    src_t = max(0, win_top)
    src_r = min(w, win_left + side)
    src_b = min(h, win_top + side)

    if src_r > src_l and src_b > src_t:
        patch = rgba.crop((src_l, src_t, src_r, src_b))
        canvas.paste(patch, (src_l - win_left, src_t - win_top))

    if side != target_size:
        canvas = canvas.resize((target_size, target_size), Image.Resampling.LANCZOS)

    # Zero RGB channels where alpha == 0 for better lossless PNG compression
    px = canvas.load()
    cw, ch = canvas.size
    for y in range(ch):
        for x in range(cw):
            if px[x, y][3] == 0:
                px[x, y] = (0, 0, 0, 0)
    return canvas


def to_data_url_png(im: Image.Image, max_size: int = 256) -> str:
    copy = im.copy()
    copy.thumbnail((max_size, max_size), Image.Resampling.LANCZOS)
    buf = io.BytesIO()
    copy.save(buf, format="PNG", optimize=True)
    return "data:image/png;base64," + base64.b64encode(buf.getvalue()).decode("ascii")


def encode_optimized_png(im: Image.Image) -> bytes:
    buf = io.BytesIO()
    im.save(buf, format="PNG", optimize=True, compress_level=9)
    return buf.getvalue()


def process_one(
    src_path: Path,
    root: Path,
    target_size: int,
    content_ratio: float,
    dry_run: bool,
) -> ProcessResult:
    rel_path = src_path.relative_to(root).as_posix()
    orig_bytes = src_path.stat().st_size

    with Image.open(src_path) as raw:
        orig_size = raw.size
        orig_mode = raw.mode
        raw_rgba = raw.convert("RGBA")
        before_thumb_b64 = to_data_url_png(raw_rgba, 256)
        orig_cr = content_ratio_of(raw_rgba) if not is_opaque_image(raw) else (1.0, 1.0)

        if is_opaque_image(raw):
            cleaned, bg_action = remove_opaque_backdrop(raw_rgba)
        else:
            cleaned = raw_rgba
            bg_action = "已有透明通道"

    normalized = reframe_square(cleaned, target_size=target_size, content_ratio=content_ratio)
    tight_256 = reframe_square(cleaned, target_size=256, content_ratio=1.0)

    png_bytes = encode_optimized_png(normalized)
    if not dry_run:
        tmp_path = src_path.with_suffix(".png.tmp")
        tmp_path.write_bytes(png_bytes)
        os.replace(tmp_path, src_path)

    return ProcessResult(
        rel_path=rel_path,
        orig_size=orig_size,
        orig_mode=orig_mode,
        orig_bytes=orig_bytes,
        new_size=normalized.size,
        new_bytes=len(png_bytes),
        bg_action=bg_action,
        orig_content_ratio=orig_cr,
        new_content_ratio=content_ratio_of(normalized),
        before_thumb_b64=before_thumb_b64,
        after_thumb_b64=to_data_url_png(normalized, 256),
        tight_thumb_b64=to_data_url_png(tight_256, 256),
    )


def render_report_html(results: list[ProcessResult], target_size: int, content_ratio: float) -> str:
    total_orig = sum(r.orig_bytes for r in results)
    total_new = sum(r.new_bytes for r in results)
    saved_pct = (1.0 - total_new / total_orig) * 100.0 if total_orig else 0.0
    margin_pct = (1.0 - content_ratio) * 50.0

    finder_items = "\n".join(
        f"""<div class="strip-item" title="{html.escape(r.rel_path)}">
          <img src="{r.after_thumb_b64}" alt="{html.escape(r.rel_path)}" />
          <span>{html.escape(Path(r.rel_path).stem)}</span>
        </div>"""
        for r in results
    )

    frame_items = "\n".join(
        f"""<div class="ring-item" title="{html.escape(r.rel_path)}">
          <div class="dock-frame"><img src="{r.tight_thumb_b64}" alt="{html.escape(r.rel_path)}" /></div>
          <span>{html.escape(Path(r.rel_path).stem)}</span>
        </div>"""
        for r in results
    )

    cards = []
    for r in results:
        diff_pct = (1.0 - r.new_bytes / r.orig_bytes) * 100.0 if r.orig_bytes else 0.0
        tag_cls = "tag warn" if "去除" in r.bg_action or r.orig_size[0] != r.orig_size[1] else "tag"
        non_sq = " · 非正方形修正" if r.orig_size[0] != r.orig_size[1] else ""
        cards.append(
            f"""<article class="card">
  <div class="card-head">
    <h3>{html.escape(r.rel_path)}</h3>
    <span class="{tag_cls}">{html.escape(r.bg_action)}{non_sq}</span>
  </div>
  <div class="meta">
    原图：{r.orig_size[0]}×{r.orig_size[1]} {r.orig_mode} · {r.orig_bytes/1024:.0f} KB（主体 {r.orig_content_ratio[0]*100:.1f}%×{r.orig_content_ratio[1]*100:.1f}%）
    &nbsp;→&nbsp;
    新图：{r.new_size[0]}×{r.new_size[1]} RGBA · <strong>{r.new_bytes/1024:.0f} KB</strong>（-{diff_pct:.1f}%，主体 {r.new_content_ratio[0]*100:.1f}%×{r.new_content_ratio[1]*100:.1f}%）
  </div>
  <div class="grid">
    <div class="box">
      <div class="box-label">原图（Before）</div>
      <div class="preview checker"><img src="{r.before_thumb_b64}" alt="before" /></div>
    </div>
    <div class="box">
      <div class="box-label">1024 源图 · 棋盘底查边缘</div>
      <div class="preview checker"><img src="{r.after_thumb_b64}" alt="after checker" /><div class="safe-guide"></div></div>
    </div>
    <div class="box">
      <div class="box-label">1024 源图 · 深色/浅色 Finder 效果</div>
      <div class="preview split-bg">
        <img src="{r.after_thumb_b64}" alt="after finder" />
      </div>
    </div>
    <div class="box">
      <div class="box-label">外圆内方预览（0 留白 256 缩略图）</div>
      <div class="preview dark-wall">
        <div class="dock-frame large"><img src="{r.tight_thumb_b64}" alt="outer circle inner square" /></div>
      </div>
    </div>
  </div>
</article>"""
        )

    return f"""<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<title>内置图标 1024 规整前后对比</title>
<style>
  :root {{ color-scheme: dark; }}
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; font: 13px/1.5 -apple-system, "PingFang SC", sans-serif; background: #12100e; color: #eee7db; }}
  header {{ padding: 24px 32px 16px; border-bottom: 1px solid #2b251e; max-width: 1320px; margin: 0 auto; }}
  h1 {{ margin: 0 0 8px; font-size: 20px; color: #f4d88c; }}
  p {{ margin: 4px 0; color: #b9ae9c; }}
  .stats {{ display: flex; flex-wrap: wrap; gap: 16px; margin-top: 12px; }}
  .stat {{ background: #1d1915; border: 1px solid #352d22; border-radius: 10px; padding: 8px 14px; }}
  .stat strong {{ color: #f4d88c; font-size: 15px; }}
  .controls {{ margin-top: 12px; display: flex; gap: 10px; align-items: center; }}
  button {{ background: #262019; color: #f4e4bc; border: 1px solid #59492c; border-radius: 8px; padding: 5px 12px; cursor: pointer; font: inherit; }}
  button.on {{ background: #d9b66a; color: #16120d; border-color: #d9b66a; font-weight: 600; }}
  main {{ max-width: 1320px; margin: 0 auto; padding: 20px 32px 48px; }}
  section.overview {{ margin-bottom: 26px; background: #181511; border: 1px solid #2c261e; border-radius: 14px; padding: 16px 20px; }}
  section.overview h2 {{ margin: 0 0 12px; font-size: 15px; color: #e9cfa0; }}
  .strip {{ display: flex; flex-wrap: wrap; gap: 12px; padding: 14px; border-radius: 12px; }}
  .strip.finder-light {{ background: #ece8e0; color: #2a2620; }}
  .strip.finder-dark {{ background: #222327; color: #ddd; }}
  .strip-item {{ width: 68px; text-align: center; }}
  .strip-item img {{ width: 64px; height: 64px; display: block; margin: 0 auto 4px; }}
  .strip-item span, .ring-item span {{ display: block; font-size: 10px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; opacity: 0.85; }}
  .ring-strip {{ display: flex; flex-wrap: wrap; gap: 14px; padding: 16px; border-radius: 12px; background: linear-gradient(120deg, #16263d, #243852 48%, #a67142 100%); }}
  .ring-item {{ width: 68px; text-align: center; }}
  .dock-frame {{
    position: relative; width: 64px; height: 64px; margin: 0 auto 4px; border-radius: 50%;
    background: radial-gradient(circle at 50% 38%, #2b241c, #0e0b08 72%);
    box-shadow: inset 0 0 0 1.5px #d9b66a, inset 0 0 0 3px rgba(0,0,0,.6), inset 0 0 0 4px rgba(217,182,106,.35), 0 3px 8px rgba(0,0,0,.45);
  }}
  .dock-frame.large {{ width: 96px; height: 96px; margin: 0; }}
  .dock-frame img {{ position: absolute; inset: 15%; width: 70%; height: 70%; border-radius: 22%; object-fit: cover; display: block; }}
  .card {{ background: #191612; border: 1px solid #2e2820; border-radius: 14px; padding: 14px 18px; margin-bottom: 14px; }}
  .card-head {{ display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; }}
  .card-head h3 {{ margin: 0; font-size: 14px; color: #f6efe2; }}
  .tag {{ font-size: 11px; padding: 2px 9px; border-radius: 999px; background: #26221c; color: #bfb4a2; border: 1px solid #3c3429; }}
  .tag.warn {{ background: #362913; color: #f5cd73; border-color: #705524; }}
  .meta {{ font-size: 12px; color: #a79d8e; margin: 6px 0 12px; }}
  .meta strong {{ color: #a9e3b8; }}
  .grid {{ display: grid; grid-template-columns: repeat(4, minmax(150px, 1fr)); gap: 12px; }}
  .box-label {{ font-size: 11px; color: #9a9082; margin-bottom: 6px; }}
  .preview {{ position: relative; height: 148px; border-radius: 10px; display: flex; align-items: center; justify-content: center; overflow: hidden; border: 1px solid #2f2a22; }}
  .preview > img {{ width: 128px; height: 128px; object-fit: contain; display: block; }}
  .checker {{
    background-image:
      linear-gradient(45deg, #2b2b2b 25%, transparent 25%),
      linear-gradient(-45deg, #2b2b2b 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, #2b2b2b 75%),
      linear-gradient(-45deg, transparent 75%, #2b2b2b 75%);
    background-size: 16px 16px;
    background-position: 0 0, 0 8px, 8px -8px, -8px 0;
    background-color: #1e1e1e;
  }}
  .split-bg {{ background: linear-gradient(90deg, #1d1f23 50%, #ece8e0 50%); }}
  .dark-wall {{ background: linear-gradient(125deg, #162840, #233852 50%, #b57c49); }}
  .safe-guide {{
    display: none; position: absolute; width: {128 * content_ratio:.1f}px; height: {128 * content_ratio:.1f}px;
    border: 1px dashed rgba(244, 210, 122, 0.85); pointer-events: none;
  }}
  body.show-guide .safe-guide {{ display: block; }}
</style>
</head>
<body>
<header>
  <h1>内置图标 {target_size}×{target_size} 规整前后对比（共 {len(results)} 张 PNG）</h1>
  <p>1024 源图保留 macOS 标准边距（主体占 {content_ratio*100:.0f}%，四周约 {margin_pct:.1f}% 透明边距），保证 Finder 图标大小统一；「外圆内方」预览采用 0 留白 256px 缩略图，模拟 F-4 + UI-1 最终效果。</p>
  <div class="stats">
    <div class="stat">PNG 原总大小：<strong>{total_orig/1024/1024:.2f} MB</strong></div>
    <div class="stat">PNG 规整后：<strong>{total_new/1024/1024:.2f} MB</strong>（减少 {saved_pct:.1f}%）</div>
    <div class="stat">已修复无透明底：<strong>{sum(1 for r in results if '去除' in r.bg_action)} 张</strong></div>
    <div class="stat">已修复非正方形：<strong>{sum(1 for r in results if r.orig_size[0] != r.orig_size[1])} 张</strong></div>
  </div>
  <div class="controls">
    <button id="toggle-guide" type="button">显示 {content_ratio*100:.0f}% 主体辅助线</button>
    <button id="toggle-finder" type="button">切换 Finder 总览深/浅背景</button>
  </div>
</header>
<main>
  <section class="overview">
    <h2>总览 1：1024 源图在 Finder 中并排效果（统一 {content_ratio*100:.0f}% 主体）</h2>
    <div id="finder-strip" class="strip finder-light">{finder_items}</div>
  </section>
  <section class="overview">
    <h2>总览 2：套入「外圆内方」金边墨盘效果（模拟 F-4 256px 0 留白缩略图）</h2>
    <div class="ring-strip">{frame_items}</div>
  </section>
  {''.join(cards)}
</main>
<script>
  const gBtn = document.getElementById('toggle-guide');
  gBtn.onclick = () => {{
    document.body.classList.toggle('show-guide');
    gBtn.classList.toggle('on');
  }};
  const fBtn = document.getElementById('toggle-finder');
  const fStrip = document.getElementById('finder-strip');
  fBtn.onclick = () => {{
    const dark = fStrip.classList.toggle('finder-dark');
    fStrip.classList.toggle('finder-light', !dark);
    fBtn.classList.toggle('on', dark);
  }};
</script>
</body>
</html>
"""


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Normalize builtin PNG icons to 1024x1024 RGBA.")
    parser.add_argument("--root", type=Path, default=DEFAULT_ROOT, help="Builtin icons directory")
    parser.add_argument("--size", type=int, default=1024, help="Target square PNG dimension")
    parser.add_argument(
        "--content-ratio",
        type=float,
        default=0.83,
        help="Subject ratio inside the 1024 canvas (default 0.83 = ~8.5%% macOS margin per side)",
    )
    parser.add_argument("--report-html", type=Path, default=None, help="Optional HTML comparison output")
    parser.add_argument("--dry-run", action="store_true", help="Inspect without writing PNG files")
    return parser.parse_args()


def main() -> int:
    args = parse_args()
    root: Path = args.root
    if not root.is_dir():
        raise SystemExit(f"Directory not found: {root}")

    png_files = sorted(
        p for p in root.rglob("*") if p.is_file() and not p.name.startswith(".") and p.suffix.lower() == ".png"
    )
    if not png_files:
        raise SystemExit(f"No PNG files found under {root}")

    results: list[ProcessResult] = []
    for path in png_files:
        res = process_one(
            src_path=path,
            root=root,
            target_size=args.size,
            content_ratio=args.content_ratio,
            dry_run=args.dry_run,
        )
        results.append(res)
        print(
            f"{res.rel_path}: {res.orig_size[0]}x{res.orig_size[1]} ({res.orig_bytes/1024:.0f}KB) -> "
            f"{res.new_size[0]}x{res.new_size[1]} ({res.new_bytes/1024:.0f}KB) | {res.bg_action}"
        )

    total_orig = sum(r.orig_bytes for r in results)
    total_new = sum(r.new_bytes for r in results)
    print(
        f"\nTotal ({len(results)} PNGs): {total_orig/1024/1024:.2f} MB -> {total_new/1024/1024:.2f} MB "
        f"({(1 - total_new / total_orig) * 100:.1f}% smaller)"
    )

    if args.report_html is not None:
        args.report_html.parent.mkdir(parents=True, exist_ok=True)
        args.report_html.write_text(
            render_report_html(results, args.size, args.content_ratio),
            encoding="utf-8",
        )
        print(f"Report written to {args.report_html}")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
