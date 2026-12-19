//! 跨部件共享的纯函数工具。不依赖 `PdfReaderView` 自身状态，仅操作传入参数。
//! 用于消除 page / actions / pip 之间的代码重复。

use std::sync::Arc;

use crate::pdf::PAGE_BASE_WIDTH_REMS;

/// 将 muPDF 输出的 RgbaImage 包装为 GPUI 可渲染的 ImageSource。
/// 三段重复代码（cache_page_image / cache_thumbnail_image / PinRendered）统一调此函数。
pub fn make_image_source(raw: image::RgbaImage) -> gpui::ImageSource {
    let frame = image::Frame::new(raw);
    let render_img = gpui::RenderImage::new(smallvec::smallvec![frame]);
    gpui::ImageSource::Render(Arc::new(render_img))
}

/// 对齐 NSH `memory::bucket` 的 √2 等比阶梯分桶（上限 8192px），避免细微缩放反复触发 resvg。
pub(crate) fn svg_bucket_px(wanted_px: f32) -> i32 {
    const MAX_SIDE: f32 = 8192.0;
    if !wanted_px.is_finite() || wanted_px <= 0.0 {
        return 256;
    }
    let wanted = wanted_px.ceil().min(MAX_SIDE);
    let mut size = 128.0_f64;
    while (size.round() as f32) < wanted && size < MAX_SIDE as f64 {
        size *= std::f64::consts::SQRT_2;
    }
    (size.round() as i32).min(MAX_SIDE as i32)
}

/// 返回当前渲染纹理的最长边像素（无图返回 0），用于对齐 NSH 的“只升不降”重光栅化判定。
pub(crate) fn image_longest_side(src: Option<&gpui::ImageSource>) -> i32 {
    match src {
        Some(gpui::ImageSource::Render(r)) => {
            let sz = r.size(0);
            sz.width.0.max(sz.height.0)
        }
        _ => 0,
    }
}

/// 从 `gpui::RenderImage` 的第 0 帧按需拷贝出完整的 BGRA 图像（仅在复制/保存 Pin 时调用）。
pub(crate) fn render_image_to_bgra(img: &gpui::RenderImage) -> Option<image::RgbaImage> {
    let size = img.size(0);
    let w = u32::try_from(size.width.0).ok()?;
    let h = u32::try_from(size.height.0).ok()?;
    let bytes = img.as_bytes(0)?;
    image::RgbaImage::from_raw(w, h, bytes.to_vec())
}

/// 从 `gpui::RenderImage` 的第 0 帧直接按行拷贝子矩形区域，避免整页 clone。
pub(crate) fn crop_render_image(
    img: &gpui::RenderImage,
    crop_x: u32,
    crop_y: u32,
    crop_w: u32,
    crop_h: u32,
) -> Option<image::RgbaImage> {
    let size = img.size(0);
    let img_w = u32::try_from(size.width.0).ok()?;
    let img_h = u32::try_from(size.height.0).ok()?;
    let bytes = img.as_bytes(0)?;
    if crop_x >= img_w || crop_y >= img_h {
        return None;
    }
    let w = crop_w.min(img_w - crop_x);
    let h = crop_h.min(img_h - crop_y);
    if w == 0 || h == 0 {
        return None;
    }
    let src_stride = (img_w as usize) * 4;
    let dst_row_bytes = (w as usize) * 4;
    let mut out = Vec::with_capacity(dst_row_bytes * (h as usize));
    for y in 0..h as usize {
        let src_start = (crop_y as usize + y) * src_stride + (crop_x as usize) * 4;
        let src_end = src_start + dst_row_bytes;
        if src_end > bytes.len() {
            return None;
        }
        out.extend_from_slice(&bytes[src_start..src_end]);
    }
    image::RgbaImage::from_raw(w, h, out)
}

/// 将 PDF 渲染缓存中的 BGRA 图片转换为标准 RGBA 图片。
///
/// `RgbaImage` 是现有缓存使用的类型名，但 MuPDF 的 `device_bgr()` 输出
/// 实际上按 BGRA 字节排列。该函数复制输入并只交换 R/B，避免污染仍供
/// GPUI 显示的原始缓存；G/A、尺寸和透明度语义保持不变。
pub(crate) fn bgra_to_rgba(img: &image::RgbaImage) -> image::RgbaImage {
    let mut converted = img.clone();
    for pixel in converted.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    converted
}

/// 将 PDF 渲染缓存中的 BGRA 图片转换后写入系统剪贴板。
pub fn copy_bgra_to_clipboard(img: &image::RgbaImage) {
    use arboard::Clipboard;
    let rgba = bgra_to_rgba(img);
    if let Ok(mut cb) = Clipboard::new() {
        cb.set_image(arboard::ImageData {
            width: rgba.width() as usize,
            height: rgba.height() as usize,
            bytes: std::borrow::Cow::from(rgba.as_raw().clone()),
        })
        .ok();
    }
}

/// 计算页面的显示尺寸（逻辑像素）。
/// `page_sizes` 存储 PDF 物理宽高，`page_index` 取值索引。
/// `rem_size` 为当前窗口 rem 像素值。
/// 返回 `(display_width_px, display_height_px)`。
pub fn page_display_size(
    page_sizes: &[(f32, f32)],
    page_index: usize,
    zoom_level: f32,
    rem_size: f32,
) -> (f32, f32) {
    let w = PAGE_BASE_WIDTH_REMS * zoom_level * rem_size;
    let h = page_height(page_sizes, page_index, zoom_level, rem_size);
    (w, h)
}

/// 仅计算页面的显示高度。适用于滚动条、滚动定位等只需 height 的场景。
pub fn page_height(
    page_sizes: &[(f32, f32)],
    page_index: usize,
    zoom_level: f32,
    rem_size: f32,
) -> f32 {
    let (pdf_w, pdf_h) = page_sizes
        .get(page_index)
        .copied()
        .unwrap_or((612.0, 792.0));
    (PAGE_BASE_WIDTH_REMS * zoom_level * rem_size) * (pdf_h / pdf_w)
}

#[cfg(test)]
mod tests {
    use super::bgra_to_rgba;
    use image::ImageBuffer;

    #[test]
    fn bgra_to_rgba_swaps_red_and_blue() {
        let input = ImageBuffer::from_raw(1, 1, vec![10, 20, 30, 40]).unwrap();
        let output = bgra_to_rgba(&input);
        assert_eq!(output.as_raw(), &[30, 20, 10, 40]);
        assert_eq!(input.as_raw(), &[10, 20, 30, 40]);
    }

    #[test]
    fn bgra_to_rgba_converts_each_pixel_without_reordering() {
        let input = ImageBuffer::from_raw(2, 1, vec![1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        let output = bgra_to_rgba(&input);
        assert_eq!(output.as_raw(), &[3, 2, 1, 4, 7, 6, 5, 8]);
        assert_eq!(input.as_raw(), &[1, 2, 3, 4, 5, 6, 7, 8]);
    }
}
