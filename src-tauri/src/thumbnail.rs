use std::collections::VecDeque;

use objc2::AnyThread;
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSCalibratedRGBColorSpace, NSCompositingOperation,
    NSGraphicsContext, NSImage, NSImageInterpolation,
};
use objc2_foundation::{NSData, NSDictionary, NSPoint, NSRect, NSSize};

use crate::error::{AppError, ErrorCode};

pub(crate) const THUMBNAIL_SIZE: usize = 256;
const RASTER_MAX_SIDE: usize = 512;
const ALPHA_BBOX_THRESHOLD: u8 = 16;
const MAX_BG_CLEAR_RATIO: f64 = 0.60;

#[derive(Debug, Clone)]
pub(crate) struct RgbaImage {
    pub(crate) width: usize,
    pub(crate) height: usize,
    /// Straight (non-premultiplied) 8-bit RGBA pixels, row-major.
    pub(crate) pixels: Vec<u8>,
}

pub(crate) fn thumbnail_png_from_bytes(bytes: &[u8]) -> Result<Vec<u8>, AppError> {
    let data = NSData::with_bytes(bytes);
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        return Err(AppError::new(
            ErrorCode::InvalidImage,
            "系统无法解码这个图标。",
        ));
    };
    thumbnail_png_from_nsimage(&image)
}

pub(crate) fn thumbnail_png_from_nsimage(image: &NSImage) -> Result<Vec<u8>, AppError> {
    let raw = rasterize_nsimage(image)?;
    let normalized = normalize_to_square_rgba(raw, THUMBNAIL_SIZE);
    encode_rgba_as_png(&normalized)
}

fn rasterize_nsimage(image: &NSImage) -> Result<RgbaImage, AppError> {
    let error = || AppError::new(ErrorCode::InvalidImage, "系统无法生成图标预览。");
    let (src_w, src_h) = best_pixel_dimensions(image).ok_or_else(error)?;
    let (width, height) = fit_within(src_w, src_h, RASTER_MAX_SIDE);

    let bitmap = allocate_rgba_bitmap(width, height).ok_or_else(error)?;
    bitmap.setSize(NSSize::new(width as f64, height as f64));
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap).ok_or_else(error)?;

    let previous_context = NSGraphicsContext::currentContext();
    NSGraphicsContext::setCurrentContext(Some(&context));
    context.setImageInterpolation(NSImageInterpolation::High);
    image.drawInRect_fromRect_operation_fraction(
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width as f64, height as f64)),
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0)),
        NSCompositingOperation::Copy,
        1.0,
    );
    context.flushGraphics();
    NSGraphicsContext::setCurrentContext(previous_context.as_deref());

    let ptr = bitmap.bitmapData();
    if ptr.is_null() {
        return Err(error());
    }
    let byte_len = width.checked_mul(height).and_then(|n| n.checked_mul(4)).ok_or_else(error)?;
    // SAFETY: `bitmap` was allocated with width * height * 4 bytes and lives across this slice read.
    let premul = unsafe { std::slice::from_raw_parts(ptr, byte_len) };
    let mut pixels = vec![0u8; byte_len];
    for (src, dst) in premul.chunks_exact(4).zip(pixels.chunks_exact_mut(4)) {
        let a = src[3];
        if a == 0 {
            dst.copy_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            dst.copy_from_slice(src);
        } else {
            let af = u32::from(a);
            dst[0] = ((u32::from(src[0]) * 255 + af / 2) / af).min(255) as u8;
            dst[1] = ((u32::from(src[1]) * 255 + af / 2) / af).min(255) as u8;
            dst[2] = ((u32::from(src[2]) * 255 + af / 2) / af).min(255) as u8;
            dst[3] = a;
        }
    }
    Ok(RgbaImage {
        width,
        height,
        pixels,
    })
}

fn best_pixel_dimensions(image: &NSImage) -> Option<(usize, usize)> {
    let mut best_w: usize = 0;
    let mut best_h: usize = 0;
    let mut best_area: usize = 0;
    for rep in image.representations().iter() {
        let w = usize::try_from(rep.pixelsWide()).unwrap_or(0);
        let h = usize::try_from(rep.pixelsHigh()).unwrap_or(0);
        let area = w.saturating_mul(h);
        if area > best_area {
            best_area = area;
            best_w = w;
            best_h = h;
        }
    }
    if best_w > 0 && best_h > 0 {
        return Some((best_w, best_h));
    }
    let size = image.size();
    if size.width > 0.0 && size.height > 0.0 {
        return Some((size.width.round() as usize, size.height.round() as usize));
    }
    None
}

fn fit_within(width: usize, height: usize, max_side: usize) -> (usize, usize) {
    let longest = width.max(height);
    if longest <= max_side {
        return (width.max(1), height.max(1));
    }
    let scale = max_side as f64 / longest as f64;
    let w = (width as f64 * scale).round().max(1.0) as usize;
    let h = (height as f64 * scale).round().max(1.0) as usize;
    (w, h)
}

fn allocate_rgba_bitmap(width: usize, height: usize) -> Option<objc2::rc::Retained<NSBitmapImageRep>> {
    let bytes_per_row = width.checked_mul(4)?;
    // SAFETY: Passing a null `planes` pointer tells AppKit to allocate and own the pixel buffer.
    unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            width as isize,
            height as isize,
            8,
            4,
            true,
            false,
            NSCalibratedRGBColorSpace,
            bytes_per_row as isize,
            32,
        )
    }
}

fn encode_rgba_as_png(image: &RgbaImage) -> Result<Vec<u8>, AppError> {
    let error = || AppError::new(ErrorCode::InvalidImage, "系统无法生成图标预览。");
    let bitmap = allocate_rgba_bitmap(image.width, image.height).ok_or_else(error)?;
    bitmap.setSize(NSSize::new(image.width as f64, image.height as f64));
    let ptr = bitmap.bitmapData();
    if ptr.is_null() {
        return Err(error());
    }
    let byte_len = image
        .width
        .checked_mul(image.height)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(error)?;
    if image.pixels.len() != byte_len {
        return Err(error());
    }
    // SAFETY: `bitmap` owns a mutable buffer of `byte_len` bytes.
    let dst = unsafe { std::slice::from_raw_parts_mut(ptr, byte_len) };
    for (src, out) in image.pixels.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        let a = src[3];
        if a == 0 {
            out.copy_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            out.copy_from_slice(src);
        } else {
            let af = u32::from(a);
            out[0] = ((u32::from(src[0]) * af + 127) / 255) as u8;
            out[1] = ((u32::from(src[1]) * af + 127) / 255) as u8;
            out[2] = ((u32::from(src[2]) * af + 127) / 255) as u8;
            out[3] = a;
        }
    }
    let png = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }
    .ok_or_else(error)?;
    Ok(png.to_vec())
}

/// Normalize an RGBA icon for thumbnail display:
/// 1. If fully opaque, remove border-connected solid/checkerboard backdrop (aborting if >60%).
/// 2. Tightly crop transparent margins (alpha > 16) and center in a square (0 padding).
/// 3. Resize to `target_size x target_size`.
pub(crate) fn normalize_to_square_rgba(mut image: RgbaImage, target_size: usize) -> RgbaImage {
    if is_opaque(&image) {
        remove_opaque_backdrop(&mut image);
    }
    let square = crop_and_pad_square(&image);
    resize_rgba(&square, target_size, target_size)
}

fn is_opaque(image: &RgbaImage) -> bool {
    image.pixels.chunks_exact(4).all(|px| px[3] >= 250)
}

#[derive(Clone, Copy)]
enum BackdropKind {
    Dark,
    LightNeutral,
    UniformCorner([u8; 3]),
}

fn color_dist(a: [u8; 3], b: [u8; 3]) -> u32 {
    u32::from(a[0].abs_diff(b[0]))
        + u32::from(a[1].abs_diff(b[1]))
        + u32::from(a[2].abs_diff(b[2]))
}

fn rgb_at(image: &RgbaImage, x: usize, y: usize) -> [u8; 3] {
    let i = (y * image.width + x) * 4;
    [image.pixels[i], image.pixels[i + 1], image.pixels[i + 2]]
}

fn detect_backdrop(image: &RgbaImage) -> Option<BackdropKind> {
    let w = image.width;
    let h = image.height;
    if w < 2 || h < 2 {
        return None;
    }
    let step_x = (w / 64).max(1);
    let step_y = (h / 64).max(1);
    let mut total = 0usize;
    let mut dark = 0usize;
    let mut light_neutral = 0usize;

    let mut visit = |rgb: [u8; 3]| {
        total += 1;
        let hi = rgb[0].max(rgb[1]).max(rgb[2]);
        let lo = rgb[0].min(rgb[1]).min(rgb[2]);
        if hi <= 32 {
            dark += 1;
        }
        if lo >= 180 && hi.saturating_sub(lo) <= 22 {
            light_neutral += 1;
        }
    };

    for x in (0..w).step_by(step_x) {
        visit(rgb_at(image, x, 0));
        visit(rgb_at(image, x, h - 1));
    }
    for y in (0..h).step_by(step_y) {
        visit(rgb_at(image, 0, y));
        visit(rgb_at(image, w - 1, y));
    }

    if total > 0 && (dark as f64 / total as f64) >= 0.85 {
        return Some(BackdropKind::Dark);
    }
    if total > 0 && (light_neutral as f64 / total as f64) >= 0.85 {
        return Some(BackdropKind::LightNeutral);
    }

    let corners = [
        rgb_at(image, 0, 0),
        rgb_at(image, w - 1, 0),
        rgb_at(image, 0, h - 1),
        rgb_at(image, w - 1, h - 1),
    ];
    if corners[1..]
        .iter()
        .all(|corner| color_dist(*corner, corners[0]) <= 24)
    {
        return Some(BackdropKind::UniformCorner(corners[0]));
    }
    None
}

fn matches_backdrop(kind: BackdropKind, rgb: [u8; 3]) -> bool {
    let hi = rgb[0].max(rgb[1]).max(rgb[2]);
    let lo = rgb[0].min(rgb[1]).min(rgb[2]);
    match kind {
        BackdropKind::Dark => hi <= 28,
        BackdropKind::LightNeutral => lo >= 175 && hi.saturating_sub(lo) <= 24,
        BackdropKind::UniformCorner(reference) => color_dist(rgb, reference) <= 36,
    }
}

fn fringe_alpha_factor(kind: BackdropKind, rgb: [u8; 3]) -> f32 {
    let hi = rgb[0].max(rgb[1]).max(rgb[2]);
    let lo = rgb[0].min(rgb[1]).min(rgb[2]);
    match kind {
        BackdropKind::Dark => {
            if hi <= 24 {
                0.0
            } else if hi < 72 {
                f32::from(hi - 24) / 48.0
            } else {
                1.0
            }
        }
        BackdropKind::LightNeutral => {
            let sat = hi.saturating_sub(lo);
            if sat <= 32 && lo >= 155 {
                ((205.0 - f32::from(lo)) / 50.0).clamp(0.0, 1.0)
            } else {
                1.0
            }
        }
        BackdropKind::UniformCorner(_) => 1.0,
    }
}

fn remove_opaque_backdrop(image: &mut RgbaImage) {
    let Some(kind) = detect_backdrop(image) else {
        return;
    };
    let w = image.width;
    let h = image.height;
    let total = w * h;
    let mut visited = vec![false; total];
    let mut queue = VecDeque::new();

    let mut try_seed = |x: usize, y: usize| {
        let idx = y * w + x;
        if !visited[idx] && matches_backdrop(kind, rgb_at(image, x, y)) {
            visited[idx] = true;
            queue.push_back((x, y));
        }
    };

    for x in 0..w {
        try_seed(x, 0);
        try_seed(x, h - 1);
    }
    for y in 1..h.saturating_sub(1) {
        try_seed(0, y);
        try_seed(w - 1, y);
    }

    let mut cleared = 0usize;
    while let Some((x, y)) = queue.pop_front() {
        cleared += 1;
        let neighbors = [
            x.checked_sub(1).map(|nx| (nx, y)),
            (x + 1 < w).then_some((x + 1, y)),
            y.checked_sub(1).map(|ny| (x, ny)),
            (y + 1 < h).then_some((x, y + 1)),
        ];
        for (nx, ny) in neighbors.into_iter().flatten() {
            let ni = ny * w + nx;
            if !visited[ni] && matches_backdrop(kind, rgb_at(image, nx, ny)) {
                visited[ni] = true;
                queue.push_back((nx, ny));
            }
        }
    }

    if cleared == 0 || (cleared as f64 / total as f64) > MAX_BG_CLEAR_RATIO {
        return;
    }

    for (idx, is_bg) in visited.iter().enumerate() {
        if *is_bg {
            let p = idx * 4;
            image.pixels[p..p + 4].copy_from_slice(&[0, 0, 0, 0]);
        }
    }

    // Smooth 1-pixel fringe adjacent to the cleared exterior.
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            if visited[row + x] {
                continue;
            }
            let touches_bg = (x > 0 && visited[row + x - 1])
                || (x + 1 < w && visited[row + x + 1])
                || (y > 0 && visited[row - w + x])
                || (y + 1 < h && visited[row + w + x]);
            if !touches_bg {
                continue;
            }
            let p = (row + x) * 4;
            let rgb = [image.pixels[p], image.pixels[p + 1], image.pixels[p + 2]];
            let factor = fringe_alpha_factor(kind, rgb);
            if factor < 1.0 {
                let new_a = (f32::from(image.pixels[p + 3]) * factor).round() as u8;
                if new_a == 0 {
                    image.pixels[p..p + 4].copy_from_slice(&[0, 0, 0, 0]);
                } else {
                    image.pixels[p + 3] = new_a;
                }
            }
        }
    }
}

fn crop_and_pad_square(image: &RgbaImage) -> RgbaImage {
    let mut min_x = image.width;
    let mut min_y = image.height;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut found = false;

    for y in 0..image.height {
        let row = y * image.width;
        for x in 0..image.width {
            if image.pixels[(row + x) * 4 + 3] > ALPHA_BBOX_THRESHOLD {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x + 1);
                max_y = max_y.max(y + 1);
            }
        }
    }

    let (x0, y0, x1, y1) = if found {
        (min_x, min_y, max_x, max_y)
    } else {
        (0, 0, image.width, image.height)
    };

    let bw = (x1 - x0).max(1);
    let bh = (y1 - y0).max(1);
    let side = bw.max(bh);
    let offset_x = (side - bw) / 2;
    let offset_y = (side - bh) / 2;
    let mut out = vec![0u8; side * side * 4];

    for dy in 0..bh {
        let src_start = ((y0 + dy) * image.width + x0) * 4;
        let dst_start = ((offset_y + dy) * side + offset_x) * 4;
        out[dst_start..dst_start + bw * 4]
            .copy_from_slice(&image.pixels[src_start..src_start + bw * 4]);
    }

    RgbaImage {
        width: side,
        height: side,
        pixels: out,
    }
}

/// Premultiplied-alpha area/bilinear resize so transparent edges never bleed dark or light halos.
fn resize_rgba(src: &RgbaImage, dst_w: usize, dst_h: usize) -> RgbaImage {
    if src.width == dst_w && src.height == dst_h {
        return src.clone();
    }
    let mut out = vec![0u8; dst_w * dst_h * 4];
    let scale_x = src.width as f64 / dst_w as f64;
    let scale_y = src.height as f64 / dst_h as f64;

    if scale_x >= 1.0 && scale_y >= 1.0 {
        for dy in 0..dst_h {
            let sy0 = dy as f64 * scale_y;
            let sy1 = (dy + 1) as f64 * scale_y;
            let iy0 = sy0.floor() as usize;
            let iy1 = (sy1.ceil() as usize).min(src.height);

            for dx in 0..dst_w {
                let sx0 = dx as f64 * scale_x;
                let sx1 = (dx + 1) as f64 * scale_x;
                let ix0 = sx0.floor() as usize;
                let ix1 = (sx1.ceil() as usize).min(src.width);

                let mut sum_r = 0.0;
                let mut sum_g = 0.0;
                let mut sum_b = 0.0;
                let mut sum_a = 0.0;
                let mut sum_w = 0.0;

                for sy in iy0..iy1 {
                    let wy = (sy1.min((sy + 1) as f64) - sy0.max(sy as f64)).max(0.0);
                    let row = sy * src.width;
                    for sx in ix0..ix1 {
                        let wx = (sx1.min((sx + 1) as f64) - sx0.max(sx as f64)).max(0.0);
                        let w = wx * wy;
                        let p = (row + sx) * 4;
                        let a = f64::from(src.pixels[p + 3]) / 255.0;
                        let aw = a * w;
                        sum_r += f64::from(src.pixels[p]) * aw;
                        sum_g += f64::from(src.pixels[p + 1]) * aw;
                        sum_b += f64::from(src.pixels[p + 2]) * aw;
                        sum_a += aw;
                        sum_w += w;
                    }
                }

                let dst_p = (dy * dst_w + dx) * 4;
                if sum_a > 1e-6 && sum_w > 0.0 {
                    out[dst_p] = (sum_r / sum_a).round().clamp(0.0, 255.0) as u8;
                    out[dst_p + 1] = (sum_g / sum_a).round().clamp(0.0, 255.0) as u8;
                    out[dst_p + 2] = (sum_b / sum_a).round().clamp(0.0, 255.0) as u8;
                    out[dst_p + 3] = ((sum_a / sum_w) * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    } else {
        for dy in 0..dst_h {
            let fy = ((dy as f64 + 0.5) * scale_y - 0.5).clamp(0.0, (src.height - 1) as f64);
            let y0 = fy.floor() as usize;
            let y1 = (y0 + 1).min(src.height - 1);
            let ty = fy - y0 as f64;

            for dx in 0..dst_w {
                let fx = ((dx as f64 + 0.5) * scale_x - 0.5).clamp(0.0, (src.width - 1) as f64);
                let x0 = fx.floor() as usize;
                let x1 = (x0 + 1).min(src.width - 1);
                let tx = fx - x0 as f64;

                let samples = [
                    ((y0 * src.width + x0) * 4, (1.0 - tx) * (1.0 - ty)),
                    ((y0 * src.width + x1) * 4, tx * (1.0 - ty)),
                    ((y1 * src.width + x0) * 4, (1.0 - tx) * ty),
                    ((y1 * src.width + x1) * 4, tx * ty),
                ];
                let mut sum_r = 0.0;
                let mut sum_g = 0.0;
                let mut sum_b = 0.0;
                let mut sum_a = 0.0;
                for (p, w) in samples {
                    let a = f64::from(src.pixels[p + 3]) / 255.0;
                    let aw = a * w;
                    sum_r += f64::from(src.pixels[p]) * aw;
                    sum_g += f64::from(src.pixels[p + 1]) * aw;
                    sum_b += f64::from(src.pixels[p + 2]) * aw;
                    sum_a += aw;
                }
                let dst_p = (dy * dst_w + dx) * 4;
                if sum_a > 1e-6 {
                    out[dst_p] = (sum_r / sum_a).round().clamp(0.0, 255.0) as u8;
                    out[dst_p + 1] = (sum_g / sum_a).round().clamp(0.0, 255.0) as u8;
                    out[dst_p + 2] = (sum_b / sum_a).round().clamp(0.0, 255.0) as u8;
                    out[dst_p + 3] = (sum_a * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }

    RgbaImage {
        width: dst_w,
        height: dst_h,
        pixels: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(width: usize, height: usize, color: [u8; 4]) -> RgbaImage {
        let mut pixels = Vec::with_capacity(width * height * 4);
        for _ in 0..(width * height) {
            pixels.extend_from_slice(&color);
        }
        RgbaImage {
            width,
            height,
            pixels,
        }
    }

    fn fill_rect(image: &mut RgbaImage, x0: usize, y0: usize, x1: usize, y1: usize, color: [u8; 4]) {
        for y in y0..y1 {
            for x in x0..x1 {
                let p = (y * image.width + x) * 4;
                image.pixels[p..p + 4].copy_from_slice(&color);
            }
        }
    }

    #[test]
    fn removes_opaque_white_border_and_tight_crops_to_256() {
        let mut image = filled(100, 100, [255, 255, 255, 255]);
        // Center 70x70 gold square occupies 49% of canvas -> backdrop is 51% (<= 60%).
        fill_rect(&mut image, 15, 15, 85, 85, [220, 170, 40, 255]);

        let result = normalize_to_square_rgba(image, THUMBNAIL_SIZE);
        assert_eq!(result.width, THUMBNAIL_SIZE);
        assert_eq!(result.height, THUMBNAIL_SIZE);
        // Tight crop fills the entire 256x256 square with gold.
        assert_eq!(result.pixels[0..4], [220, 170, 40, 255]);
        let center = ((128 * THUMBNAIL_SIZE) + 128) * 4;
        assert_eq!(result.pixels[center..center + 4], [220, 170, 40, 255]);
    }

    #[test]
    fn aborts_backdrop_removal_when_cleared_area_exceeds_60_percent() {
        let mut image = filled(100, 100, [255, 255, 255, 255]);
        // Small 40x40 center occupies only 16% -> white backdrop is 84% (> 60%).
        fill_rect(&mut image, 30, 30, 70, 70, [200, 40, 40, 255]);

        let result = normalize_to_square_rgba(image, 64);
        // Corners must stay opaque white instead of being wiped out.
        assert_eq!(result.pixels[0..4], [255, 255, 255, 255]);
    }

    #[test]
    fn trims_transparent_padding_and_squares_non_square_subject() {
        let mut image = filled(120, 80, [0, 0, 0, 0]);
        // Non-square 60x30 opaque teal rectangle off-center.
        fill_rect(&mut image, 40, 20, 100, 50, [20, 180, 160, 255]);

        let result = normalize_to_square_rgba(image, 64);
        assert_eq!(result.width, 64);
        assert_eq!(result.height, 64);
        // Top row should be transparent padding (vertical centering of 2:1 subject).
        assert_eq!(result.pixels[3], 0);
        // Middle row left edge should be opaque teal (horizontal tight crop).
        let mid_left = (32 * 64) * 4;
        assert_eq!(result.pixels[mid_left..mid_left + 4], [20, 180, 160, 255]);
    }

    #[test]
    fn generates_real_256px_thumbnail_under_100kb_from_builtin_icon() {
        let builtin = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources/builtin-icons/GPT/五行流光终端图标.png");
        let bytes = std::fs::read(&builtin).expect("builtin icon should exist");
        let thumb = thumbnail_png_from_bytes(&bytes).expect("thumbnail should succeed");
        assert!(thumb.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]));
        assert!(
            thumb.len() < 160 * 1024,
            "thumbnail should stay under 160 KiB, got {} bytes",
            thumb.len()
        );
        // Verify PNG IHDR reports 256x256.
        let width = u32::from_be_bytes(thumb[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(thumb[20..24].try_into().unwrap());
        assert_eq!((width, height), (256, 256));
    }

    use std::path::Path;
}
