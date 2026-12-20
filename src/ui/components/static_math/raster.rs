use gpui::{DevicePixels, Hsla, RenderImage, Size, SvgRenderer, SvgSize, size};
use image::{Frame, ImageBuffer, Rgba};
use latex::typeset::MathLayout;
use smallvec::SmallVec;
use std::sync::Arc;

/// Maximum physical pixel count allowed for a single rasterized formula image.
pub const MAX_RASTER_PIXELS: u64 = 4_000_000;

/// Quantized RGBA8 foreground color used as part of image cache keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RgbaKey {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl From<Hsla> for RgbaKey {
    fn from(color: Hsla) -> Self {
        let rgba = color.to_rgb();
        Self {
            r: (rgba.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            g: (rgba.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            b: (rgba.b.clamp(0.0, 1.0) * 255.0).round() as u8,
            a: (rgba.a.clamp(0.0, 1.0) * 255.0).round() as u8,
        }
    }
}

/// Compute safe physical pixel dimensions for a formula layout, enforcing `MAX_RASTER_PIXELS`
/// by proportionally lowering the raster scale while callers keep the logical layout size.
pub fn compute_target_size(
    logical_width: f32,
    logical_height: f32,
    scale_factor: f32,
) -> Option<Size<DevicePixels>> {
    if !logical_width.is_finite()
        || !logical_height.is_finite()
        || !scale_factor.is_finite()
        || logical_width <= 0.0
        || logical_height <= 0.0
        || scale_factor <= 0.0
    {
        return None;
    }

    let raw_w = (logical_width * scale_factor).ceil();
    let raw_h = (logical_height * scale_factor).ceil();
    if !raw_w.is_finite() || !raw_h.is_finite() || raw_w < 1.0 || raw_h < 1.0 {
        return None;
    }

    let (mut w, mut h) = (raw_w as u64, raw_h as u64);
    let area = (w as f64) * (h as f64);
    if area > MAX_RASTER_PIXELS as f64 {
        let ratio = (MAX_RASTER_PIXELS as f64 / area).sqrt();
        w = ((w as f64 * ratio).floor() as u64).max(1);
        h = ((h as f64 * ratio).floor() as u64).max(1);
    }

    if w.saturating_mul(h) > MAX_RASTER_PIXELS || w > i32::MAX as u64 || h > i32::MAX as u64 {
        return None;
    }

    Some(size(DevicePixels(w as i32), DevicePixels(h as i32)))
}

/// Rasterize a Stage-1 transparent-black math SVG and tint its coverage mask to the requested
/// foreground color in GPUI's straight BGRA `RenderImage` format.
///
/// Returns `(image, byte_len)` on success.
pub fn rasterize_and_tint(
    renderer: &SvgRenderer,
    layout: &MathLayout,
    target: Size<DevicePixels>,
    color: RgbaKey,
) -> Result<(Arc<RenderImage>, usize), String> {
    let w = target.width.0;
    let h = target.height.0;
    if w <= 0 || h <= 0 {
        return Err("invalid raster target dimensions".into());
    }
    if (w as u64).saturating_mul(h as u64) > MAX_RASTER_PIXELS {
        return Err("raster target exceeds pixel budget".into());
    }

    let parsed = renderer
        .parse_svg(layout.svg.as_bytes())
        .map_err(|e| format!("parse_svg failed: {e}"))?;
    let image = renderer
        .render_parsed(&parsed, SvgSize::ExactSize(target))
        .map_err(|e| format!("render_parsed failed: {e}"))?;

    let src = image
        .as_bytes(0)
        .ok_or_else(|| "missing raster frame bytes".to_string())?;
    let img_size = image.size(0);
    let img_w = img_size.width.0.max(0) as u32;
    let img_h = img_size.height.0.max(0) as u32;
    if img_w == 0 || img_h == 0 || src.len() != (img_w as usize) * (img_h as usize) * 4 {
        return Err("unexpected raster buffer dimensions".into());
    }

    let mut out = vec![0u8; src.len()];
    let mut has_ink = false;
    // `SvgRenderer::render_parsed` converts premultiplied RGBA into straight BGRA.
    // The Stage-1 SVG draws black ink on transparent background, so alpha carries coverage.
    for (src_px, dst_px) in src.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
        let coverage = src_px[3];
        if coverage != 0 {
            let final_a = ((coverage as u16 * color.a as u16 + 127) / 255) as u8;
            if final_a != 0 {
                has_ink = true;
                dst_px[0] = color.b;
                dst_px[1] = color.g;
                dst_px[2] = color.r;
                dst_px[3] = final_a;
            }
        }
    }

    if !has_ink {
        return Err("empty SVG raster".into());
    }

    let byte_len = out.len();
    let buffer: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(img_w, img_h, out)
        .ok_or_else(|| "failed to build tinted image buffer".to_string())?;
    let tinted = RenderImage::new(SmallVec::from_const([Frame::new(buffer)]));
    Ok((Arc::new(tinted), byte_len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_target_size_scales_and_caps() {
        let normal = compute_target_size(20.0, 10.0, 2.0).unwrap();
        assert_eq!(normal.width.0, 40);
        assert_eq!(normal.height.0, 20);

        let huge = compute_target_size(4000.0, 1000.0, 3.0).unwrap();
        let pixels = (huge.width.0 as u64) * (huge.height.0 as u64);
        assert!(pixels <= MAX_RASTER_PIXELS);
        assert!(huge.width.0 > 0 && huge.height.0 > 0);

        assert!(compute_target_size(0.0, 10.0, 2.0).is_none());
        assert!(compute_target_size(f32::NAN, 10.0, 2.0).is_none());
        assert!(compute_target_size(10.0, 10.0, 0.0).is_none());
    }
}
