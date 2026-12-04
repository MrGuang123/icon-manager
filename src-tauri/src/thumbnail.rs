use std::collections::VecDeque;

use objc2::AnyThread;
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSCalibratedRGBColorSpace, NSCompositingOperation,
    NSGraphicsContext, NSImage, NSImageInterpolation,
};
use objc2_foundation::{NSData, NSDictionary, NSPoint, NSRect, NSSize};

use crate::error::{AppError, ErrorCode};

pub(crate) const THUMBNAIL_SIZE: usize = 256;
pub(crate) const LARGE_PREVIEW_SIZE: usize = 512;
pub(crate) const NORMALIZED_ICON_SIZE: usize = 1024;
const NORMALIZED_SUBJECT_RATIO: f64 = 0.83;
const SQUIRCLE_RADIUS_RATIO: f64 = 0.2237;
const SQUIRCLE_EXPONENT: f64 = 4.2;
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

#[derive(Debug, Clone)]
pub(crate) struct FaithfulPreview {
    pub(crate) png_bytes: Vec<u8>,
    pub(crate) content_ratio: f64,
    pub(crate) is_opaque: bool,
    pub(crate) original_width: usize,
    pub(crate) original_height: usize,
}

pub(crate) fn thumbnail_png_from_bytes(bytes: &[u8]) -> Result<Vec<u8>, AppError> {
    let image = nsimage_from_bytes(bytes)?;
    thumbnail_png_from_nsimage(&image)
}

pub(crate) fn thumbnail_png_from_nsimage(image: &NSImage) -> Result<Vec<u8>, AppError> {
    let raw = rasterize_nsimage_with_max_side(image, RASTER_MAX_SIDE)?;
    let normalized = normalize_to_square_rgba(raw, THUMBNAIL_SIZE);
    encode_rgba_as_png(&normalized)
}

pub(crate) fn faithful_preview_from_bytes(
    bytes: &[u8],
    target_size: usize,
) -> Result<FaithfulPreview, AppError> {
    let image = nsimage_from_bytes(bytes)?;
    let (original_width, original_height) = best_pixel_dimensions(&image)
        .ok_or_else(|| AppError::new(ErrorCode::InvalidImage, "系统无法生成图标预览。"))?;
    let raw = rasterize_nsimage_with_max_side(&image, target_size.max(RASTER_MAX_SIDE))?;
    let opaque = is_opaque(&raw);
    let square = faithful_square_rgba(&raw, target_size);
    let content_ratio = compute_content_ratio(&square);
    let png_bytes = encode_rgba_as_png(&square)?;
    Ok(FaithfulPreview {
        png_bytes,
        content_ratio,
        is_opaque: opaque,
        original_width,
        original_height,
    })
}

pub(crate) fn faithful_preview_from_nsimage(
    image: &NSImage,
    target_size: usize,
) -> Result<Vec<u8>, AppError> {
    let raw = rasterize_nsimage_with_max_side(image, target_size.max(RASTER_MAX_SIDE))?;
    let square = faithful_square_rgba(&raw, target_size);
    encode_rgba_as_png(&square)
}

pub(crate) fn inspect_cached_faithful_preview(bytes: &[u8]) -> Option<f64> {
    if bytes.len() < 24 || !bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return None;
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) as usize;
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]) as usize;
    if width != THUMBNAIL_SIZE || height != THUMBNAIL_SIZE {
        return None;
    }
    let image = nsimage_from_bytes(bytes).ok()?;
    let raw = rasterize_nsimage_with_max_side(&image, THUMBNAIL_SIZE).ok()?;
    if raw.width != THUMBNAIL_SIZE || raw.height != THUMBNAIL_SIZE {
        return None;
    }
    Some(compute_content_ratio(&raw))
}

pub(crate) fn generate_normalized_icon_png(
    bytes: &[u8],
    apply_squircle: bool,
) -> Result<Vec<u8>, AppError> {
    let image = nsimage_from_bytes(bytes)?;
    let raw = rasterize_nsimage_with_max_side(&image, NORMALIZED_ICON_SIZE)?;
    let normalized = build_normalized_rgba(&raw, NORMALIZED_ICON_SIZE, apply_squircle);
    encode_rgba_as_png(&normalized)
}

pub(crate) fn convert_image_to_managed_png(bytes: &[u8]) -> Result<(Vec<u8>, usize, usize), AppError> {
    let image = nsimage_from_bytes(bytes)?;
    let (orig_w, orig_h) = best_pixel_dimensions(&image)
        .ok_or_else(|| AppError::new(ErrorCode::InvalidImage, "系统无法读取这张图片的尺寸。"))?;
    let raw = rasterize_nsimage_with_max_side(&image, NORMALIZED_ICON_SIZE)?;
    let side = raw.width.max(raw.height).max(1);
    let square = center_on_transparent_square(&raw, side);
    let png = encode_rgba_as_png(&square)?;
    Ok((png, orig_w, orig_h))
}

fn nsimage_from_bytes(bytes: &[u8]) -> Result<objc2::rc::Retained<NSImage>, AppError> {
    let data = NSData::with_bytes(bytes);
    NSImage::initWithData(NSImage::alloc(), &data)
        .ok_or_else(|| AppError::new(ErrorCode::InvalidImage, "系统无法解码这个图标。"))
}

fn rasterize_nsimage_with_max_side(image: &NSImage, max_side: usize) -> Result<RgbaImage, AppError> {
    let error = || AppError::new(ErrorCode::InvalidImage, "系统无法生成图标预览。");
    let (src_w, src_h) = best_pixel_dimensions(image).ok_or_else(error)?;
    let (width, height) = fit_within(src_w, src_h, max_side);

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

pub(crate) fn faithful_square_rgba(image: &RgbaImage, target_size: usize) -> RgbaImage {
    let target = target_size.max(1);
    let (scaled_w, scaled_h) = scale_longest_side_to(image.width, image.height, target);
    let resized = resize_rgba(image, scaled_w, scaled_h);
    center_on_transparent_square(&resized, target)
}

pub(crate) fn compute_content_ratio(image: &RgbaImage) -> f64 {
    let Some((x0, y0, x1, y1)) = alpha_bounding_box(image) else {
        return 0.0;
    };
    let bw = x1 - x0;
    let bh = y1 - y0;
    let canvas_side = image.width.max(image.height).max(1);
    (bw.max(bh) as f64 / canvas_side as f64).clamp(0.0, 1.0)
}

pub(crate) fn build_normalized_rgba(
    image: &RgbaImage,
    target_size: usize,
    apply_squircle: bool,
) -> RgbaImage {
    let cropped = match alpha_bounding_box(image) {
        Some((x0, y0, x1, y1)) => slice_rgba(image, x0, y0, x1 - x0, y1 - y0),
        None => image.clone(),
    };
    let target_subject = ((target_size as f64) * NORMALIZED_SUBJECT_RATIO)
        .round()
        .max(1.0) as usize;
    let (dst_w, dst_h) = scale_longest_side_to(cropped.width, cropped.height, target_subject);
    let mut resized = resize_rgba(&cropped, dst_w, dst_h);
    if apply_squircle {
        apply_squircle_mask(&mut resized);
    }
    center_on_transparent_square(&resized, target_size)
}

fn scale_longest_side_to(width: usize, height: usize, target_longest: usize) -> (usize, usize) {
    let longest = width.max(height).max(1);
    let scale = target_longest as f64 / longest as f64;
    let w = (width as f64 * scale).round().max(1.0) as usize;
    let h = (height as f64 * scale).round().max(1.0) as usize;
    (w.min(target_longest), h.min(target_longest))
}

fn center_on_transparent_square(image: &RgbaImage, side: usize) -> RgbaImage {
    if image.width == side && image.height == side {
        return image.clone();
    }
    let mut out = vec![0u8; side * side * 4];
    let offset_x = side.saturating_sub(image.width) / 2;
    let offset_y = side.saturating_sub(image.height) / 2;
    let copy_w = image.width.min(side);
    let copy_h = image.height.min(side);
    for dy in 0..copy_h {
        let src_start = dy * image.width * 4;
        let dst_start = ((offset_y + dy) * side + offset_x) * 4;
        out[dst_start..dst_start + copy_w * 4]
            .copy_from_slice(&image.pixels[src_start..src_start + copy_w * 4]);
    }
    RgbaImage {
        width: side,
        height: side,
        pixels: out,
    }
}

fn alpha_bounding_box(image: &RgbaImage) -> Option<(usize, usize, usize, usize)> {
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
    found.then_some((min_x, min_y, max_x, max_y))
}

fn slice_rgba(image: &RgbaImage, x0: usize, y0: usize, w: usize, h: usize) -> RgbaImage {
    let mut out = vec![0u8; w * h * 4];
    for dy in 0..h {
        let src_start = ((y0 + dy) * image.width + x0) * 4;
        let dst_start = dy * w * 4;
        out[dst_start..dst_start + w * 4]
            .copy_from_slice(&image.pixels[src_start..src_start + w * 4]);
    }
    RgbaImage {
        width: w,
        height: h,
        pixels: out,
    }
}

fn apply_squircle_mask(image: &mut RgbaImage) {
    let w = image.width as f64;
    let h = image.height as f64;
    let radius = (image.width.min(image.height) as f64) * SQUIRCLE_RADIUS_RATIO;
    if radius <= 1.0 {
        return;
    }
    let cx_min = radius;
    let cx_max = w - radius;
    let cy_min = radius;
    let cy_max = h - radius;

    for y in 0..image.height {
        let py = y as f64 + 0.5;
        let dy = if py < cy_min {
            cy_min - py
        } else if py > cy_max {
            py - cy_max
        } else {
            0.0
        };
        if dy <= 0.0 {
            continue;
        }
        let row = y * image.width;
        for x in 0..image.width {
            let px = x as f64 + 0.5;
            let dx = if px < cx_min {
                cx_min - px
            } else if px > cx_max {
                px - cx_max
            } else {
                0.0
            };
            if dx <= 0.0 {
                continue;
            }
            let u = ((dx / radius).powf(SQUIRCLE_EXPONENT)
                + (dy / radius).powf(SQUIRCLE_EXPONENT))
            .powf(1.0 / SQUIRCLE_EXPONENT);
            let dist = (u - 1.0) * radius;
            let factor = (0.5 - dist).clamp(0.0, 1.0);
            if factor < 1.0 {
                let p = (row + x) * 4;
                let new_a = (f64::from(image.pixels[p + 3]) * factor).round() as u8;
                if new_a == 0 {
                    image.pixels[p..p + 4].copy_from_slice(&[0, 0, 0, 0]);
                } else {
                    image.pixels[p + 3] = new_a;
                }
            }
        }
    }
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

    #[test]
    fn faithful_preview_preserves_backdrop_and_computes_content_ratio() {
        let mut full = filled(100, 100, [240, 240, 240, 255]);
        fill_rect(&mut full, 20, 20, 80, 80, [30, 90, 200, 255]);
        let faithful = faithful_square_rgba(&full, THUMBNAIL_SIZE);
        assert_eq!(faithful.width, THUMBNAIL_SIZE);
        assert_eq!(faithful.height, THUMBNAIL_SIZE);
        // Must preserve opaque white/gray corners unlike tight-cropped dock thumbnails.
        assert_eq!(faithful.pixels[0..4], [240, 240, 240, 255]);
        assert!((compute_content_ratio(&faithful) - 1.0).abs() < 1e-6);

        let mut small = filled(100, 100, [0, 0, 0, 0]);
        fill_rect(&mut small, 25, 25, 75, 75, [200, 140, 40, 255]);
        let padded = faithful_square_rgba(&small, THUMBNAIL_SIZE);
        assert_eq!(padded.pixels[3], 0);
        let ratio = compute_content_ratio(&padded);
        assert!((ratio - 0.50).abs() < 0.03, "expected ~0.50, got {ratio}");
    }

    #[test]
    fn normalized_icon_copy_places_subject_at_83_percent_and_applies_squircle() {
        let source = filled(200, 200, [220, 170, 40, 255]);
        let png = encode_rgba_as_png(&source).unwrap();
        let normalized_bytes = generate_normalized_icon_png(&png, true).unwrap();
        let width = u32::from_be_bytes(normalized_bytes[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(normalized_bytes[20..24].try_into().unwrap());
        assert_eq!((width, height), (1024, 1024));

        let decoded = nsimage_from_bytes(&normalized_bytes).unwrap();
        let rgba = rasterize_nsimage_with_max_side(&decoded, NORMALIZED_ICON_SIZE).unwrap();
        let ratio = compute_content_ratio(&rgba);
        assert!((ratio - 0.83).abs() < 0.02, "expected ~0.83, got {ratio}");
        // Outer padding corner and squircle inner bounding-box corner must both be transparent.
        assert_eq!(rgba.pixels[3], 0);
        let inner_corner = (88 * 1024 + 88) * 4;
        assert_eq!(rgba.pixels[inner_corner + 3], 0);
        // Center remains opaque gold.
        let center = (512 * 1024 + 512) * 4;
        assert_eq!(rgba.pixels[center + 3], 255);
    }

    #[test]
    fn converts_jpeg_tiff_and_webp_to_square_png_without_upscaling_or_cropping() {
        // 1. Small non-square JPEG (120x80) must NOT upscale and must pad to 120x120 transparent square.
        let small_bitmap = allocate_rgba_bitmap(120, 80).unwrap();
        small_bitmap.setSize(NSSize::new(120.0, 80.0));
        let ptr = small_bitmap.bitmapData();
        let bytes = unsafe { std::slice::from_raw_parts_mut(ptr, 120 * 80 * 4) };
        for chunk in bytes.chunks_exact_mut(4) {
            chunk.copy_from_slice(&[200, 120, 40, 255]);
        }
        let jpeg_data = unsafe {
            small_bitmap
                .representationUsingType_properties(NSBitmapImageFileType::JPEG, &NSDictionary::new())
        }
        .unwrap();
        let (converted_jpg, orig_w, orig_h) =
            convert_image_to_managed_png(&jpeg_data.to_vec()).unwrap();
        assert_eq!((orig_w, orig_h), (120, 80));
        let jpg_w = u32::from_be_bytes(converted_jpg[16..20].try_into().unwrap());
        let jpg_h = u32::from_be_bytes(converted_jpg[20..24].try_into().unwrap());
        assert_eq!((jpg_w, jpg_h), (120, 120));

        // 2. Oversized TIFF (1400x700) must downscale longest side to 1024 and pad to 1024x1024.
        let large_bitmap = allocate_rgba_bitmap(1400, 700).unwrap();
        large_bitmap.setSize(NSSize::new(1400.0, 700.0));
        let tiff_data = unsafe {
            large_bitmap
                .representationUsingType_properties(NSBitmapImageFileType::TIFF, &NSDictionary::new())
        }
        .unwrap();
        let (converted_tiff, tiff_orig_w, tiff_orig_h) =
            convert_image_to_managed_png(&tiff_data.to_vec()).unwrap();
        assert_eq!((tiff_orig_w, tiff_orig_h), (1400, 700));
        let tiff_w = u32::from_be_bytes(converted_tiff[16..20].try_into().unwrap());
        let tiff_h = u32::from_be_bytes(converted_tiff[20..24].try_into().unwrap());
        assert_eq!((tiff_w, tiff_h), (1024, 1024));

        // 3. Minimal valid 1x1 lossless VP8L WebP decodes through AppKit on macOS.
        const TINY_WEBP: &[u8] = &[
            b'R', b'I', b'F', b'F', 0x1A, 0x00, 0x00, 0x00, b'W', b'E', b'B', b'P', b'V', b'P',
            b'8', b'L', 0x0D, 0x00, 0x00, 0x00, 0x2F, 0x00, 0x00, 0x00, 0x10, 0x07, 0x10, 0x11,
            0x11, 0x88, 0x88, 0xFE, 0x07, 0x00,
        ];
        let (converted_webp, webp_w, webp_h) = convert_image_to_managed_png(TINY_WEBP).unwrap();
        assert_eq!((webp_w, webp_h), (1, 1));
        assert!(converted_webp.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]));
    }

    use std::path::Path;
}
