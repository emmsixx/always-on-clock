//! One GPUI/DirectWrite clock face for the desktop, settings and layered HWND.
//! The pinned path needs no swap chain. Only the digits change on a normal tick.
use crate::{
    clock::LocalTime,
    settings::{Color, Settings, Size},
};
use anyhow::{Context, Result};
use gpui::{
    Font, FontId, FontRun, FontWeight, GlyphId, LineLayout, PlatformTextSystem, RenderGlyphParams,
    RenderImage, px,
};
use image::{Frame, RgbaImage};
use std::{collections::HashMap, sync::Arc};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Transform};

struct Glyph {
    x: i32,
    y: i32,
    pixels: Pixmap,
}

pub struct Face {
    text: Arc<dyn PlatformTextSystem>,
    digits: FontId,
    digit_ids: HashMap<FontId, [Option<GlyphId>; 10]>,
    hour_layout: Option<(u16, LineLayout)>,
    caption: FontId,
    glyphs: HashMap<RenderGlyphParams, Option<Glyph>>,
    panel: Option<Pixmap>,
    pixels: Pixmap,
    scale: f32,
    day: (u16, u16, u16),
    date: String,
    pub label: String,
}

impl Face {
    pub fn new(text: Arc<dyn PlatformTextSystem>) -> Result<Self> {
        Ok(Self {
            digits: text.font_id(&Font::default().bold())?,
            digit_ids: HashMap::new(),
            hour_layout: None,
            caption: text.font_id(&Font {
                weight: FontWeight::SEMIBOLD,
                ..Font::default()
            })?,
            text,
            glyphs: HashMap::new(),
            panel: None,
            pixels: Pixmap::new(1, 1).unwrap(),
            scale: 1.,
            day: (0, 0, 0),
            date: String::new(),
            label: String::new(),
        })
    }

    fn layout(&self, text: &str, size: f32, font_id: FontId) -> LineLayout {
        self.text.layout_line(
            text,
            px(size),
            &[FontRun {
                len: text.len(),
                font_id,
            }],
        )
    }

    pub fn settings_changed(&mut self, old: &Settings, new: &Settings) {
        // A background slider drag can repaint the panel without loading
        // or rasterizing any fonts. Keep layout when only colors change.
        self.panel = None;
        if old.font_size != new.font_size
            || old.time_format != new.time_format
            || old.show_seconds != new.show_seconds
        {
            self.hour_layout = None;
        }
        if old.font_size != new.font_size
            || old.text_color != new.text_color
            || old.text_opacity != new.text_opacity
        {
            self.glyphs.clear();
        }
    }

    pub fn draw(&mut self, now: LocalTime, settings: &Settings, scale: f32) -> Result<()> {
        let size = settings.font_size.pixels();
        let day = (now.year, now.month, now.day);
        let time_height = (size * 1.28).ceil();
        let padding = 12.;
        if self.scale != scale {
            self.panel = None;
            self.glyphs.clear();
            self.scale = scale;
        }
        if self.panel.is_none() || self.day != day {
            self.day = day;
            self.date = now.date(settings.date_format);
            // Reserve both hour digits even before ten. Pinning and minute
            // changes must never move the panel or the controls.
            let sample = LocalTime { hour: 0, ..now }.formatted(settings);
            let sample = self.layout(&sample, size, self.digits);
            let caption = if self.date.is_empty() {
                LineLayout::default()
            } else {
                self.layout(&self.date, (size * 0.52).max(12.), self.caption)
            };
            let date_height = if self.date.is_empty() {
                0.
            } else {
                (caption.font_size.as_f32() * 1.4).ceil() + 2.
            };
            let width = (sample.width.max(caption.width).as_f32() + 36.).ceil();
            let height = time_height + date_height + padding * 2.;
            self.pixels = Pixmap::new(
                (width * scale).ceil() as u32,
                (height * scale).ceil() as u32,
            )
            .context("Invalid clock dimensions")?;
            self.paint_background(settings);
            if !self.date.is_empty() {
                self.line(
                    &caption,
                    padding + time_height + 2.,
                    date_height - 2.,
                    settings.text_color,
                    settings.text_opacity * 0.86,
                    false,
                )?;
            }
            self.panel = Some(self.pixels.clone());
        } else if let Some(panel) = &self.panel {
            self.pixels.data_mut().copy_from_slice(panel.data());
        }
        // Minute and second digits occupy fixed positions. Reuse the shaped
        // line until the hour, meridiem or settings change. A warm tick
        // neither allocates strings nor asks DirectWrite to shape text.
        now.write_time(settings, &mut self.label);
        let (_, line) = self
            .hour_layout
            .take()
            .filter(|(hour, _)| *hour == now.hour)
            .unwrap_or_else(|| (now.hour, self.layout(&self.label, size, self.digits)));
        self.line(
            &line,
            padding,
            time_height,
            settings.text_color,
            settings.text_opacity,
            true,
        )?;
        self.hour_layout = Some((now.hour, line));
        if !self.date.is_empty() {
            self.label.push_str(", ");
            self.label.push_str(&self.date);
        }
        Ok(())
    }

    fn paint_background(&mut self, s: &Settings) {
        let w = self.pixels.width() as f32;
        let h = self.pixels.height() as f32;
        let r = 12. * self.scale;
        let mut p = PathBuilder::new();
        p.move_to(r, 0.);
        p.line_to(w - r, 0.);
        p.quad_to(w, 0., w, r);
        p.line_to(w, h - r);
        p.quad_to(w, h, w - r, h);
        p.line_to(r, h);
        p.quad_to(0., h, 0., h - r);
        p.line_to(0., r);
        p.quad_to(0., 0., r, 0.);
        p.close();
        // Both Windows and GPUI consume BGRA. Store blue in the first channel.
        let [_, red, green, blue] = s.background_color.0.to_be_bytes();
        let mut paint = Paint::default();
        paint.set_color_rgba8(
            blue,
            green,
            red,
            (s.background_opacity * 255.).round() as u8,
        );
        self.pixels.fill_path(
            &p.finish().unwrap(),
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    fn line(
        &mut self,
        line: &LineLayout,
        top: f32,
        height: f32,
        color: Color,
        alpha: f32,
        time: bool,
    ) -> Result<()> {
        let x = (self.pixels.width() as f32 - line.width.as_f32() * self.scale) / 2.;
        let baseline =
            (top + (height + line.ascent.as_f32() - line.descent.as_f32()) / 2.) * self.scale;
        for run in &line.runs {
            // DirectWrite can resolve multiple weights to the same face or
            // fall back to another font. Always use the shaped run's font ID.
            let ids = time.then(|| {
                self.digit_ids.entry(run.font_id).or_insert_with(|| {
                    std::array::from_fn(|n| {
                        self.text
                            .glyph_for_char(run.font_id, (b'0' + n as u8) as char)
                    })
                })
            });
            for glyph in run.glyphs.iter() {
                let mut id = glyph.id;
                if let Some(ids) = &ids
                    && let Some(&byte) = self.label.as_bytes().get(glyph.index)
                    && byte.is_ascii_digit()
                {
                    id = ids[(byte - b'0') as usize].context("Missing digit in clock font")?;
                }
                let params = RenderGlyphParams {
                    font_id: run.font_id,
                    glyph_id: id,
                    font_size: line.font_size,
                    subpixel_variant: Default::default(),
                    scale_factor: self.scale,
                    is_emoji: false,
                    subpixel_rendering: false,
                    dilation: 0,
                };
                let entry = match self.glyphs.entry(params) {
                    std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        let raster = rasterize(self.text.as_ref(), entry.key(), color, alpha)?;
                        entry.insert(raster)
                    }
                };
                if let Some(bitmap) = entry {
                    let gx = (x + glyph.position.x.as_f32() * self.scale).round() as i32 + bitmap.x;
                    let gy = (baseline + glyph.position.y.as_f32() * self.scale).round() as i32
                        + bitmap.y;
                    self.pixels.draw_pixmap(
                        gx,
                        gy,
                        bitmap.pixels.as_ref(),
                        &PixmapPaint::default(),
                        Transform::identity(),
                        None,
                    );
                }
            }
        }
        Ok(())
    }

    pub fn size(&self) -> Size {
        Size {
            width: self.pixels.width() as i32,
            height: self.pixels.height() as i32,
        }
    }

    pub fn bitmap(&self) -> &Pixmap {
        &self.pixels
    }

    pub fn image(&self) -> Arc<RenderImage> {
        // UpdateLayeredWindow expects premultiplied alpha. GPUI images use
        // straight alpha. Only convert while there's an interactive view.
        let mut data = self.pixels.data().to_vec();
        for pixel in data.as_chunks_mut::<4>().0 {
            let a = u16::from(pixel[3]);
            if a != 0 && a != 255 {
                for c in &mut pixel[..3] {
                    *c = ((u16::from(*c) * 255 + a / 2) / a) as u8;
                }
            }
        }
        let image = RgbaImage::from_raw(self.pixels.width(), self.pixels.height(), data).unwrap();
        Arc::new(RenderImage::new([Frame::new(image)]))
    }
}

fn rasterize(
    text: &dyn PlatformTextSystem,
    params: &RenderGlyphParams,
    color: Color,
    opacity: f32,
) -> Result<Option<Glyph>> {
    let bounds = text.glyph_raster_bounds(params)?;
    if bounds.is_empty() {
        return Ok(None);
    }
    let (size, mask) = text.rasterize_glyph(params, bounds)?;
    let width = size.width.0 as u32;
    let height = size.height.0 as u32;
    let shadow = params.scale_factor.round().max(1.) as u32;
    let mut pixels = Pixmap::new(width, height + shadow).context("Invalid glyph size")?;
    let [_, red, green, blue] = color.0.to_be_bytes();
    for (index, pixel) in pixels
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let coverage = |i| mask.get(i).copied().unwrap_or(0) as f32 * opacity;
        let a = coverage(index);
        let shade = index
            .checked_sub((width * shadow) as usize)
            .map_or(0., coverage);
        let channel = |c: u8| (c as f32 * a / 255.).round() as u8;
        pixel.copy_from_slice(&[
            channel(blue),
            channel(green),
            channel(red),
            (a + shade * 0.48 * (1. - a / 255.)).round() as u8,
        ]);
    }
    Ok(Some(Glyph {
        x: bounds.origin.x.0,
        y: bounds.origin.y.0,
        pixels,
    }))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::settings::{DateFormat, FontSize, Theme};
    use gpui::Platform as _;
    use std::time::Instant;

    #[test]
    fn directwrite_clock_reuses_glyphs_and_refreshes_at_midnight() -> Result<()> {
        let platform = gpui_platform_windows::WindowsPlatform::new(false)?;
        let mut face = Face::new(platform.text_system())?;
        let mut settings = Settings {
            font_size: FontSize::XLarge,
            show_seconds: true,
            date_format: DateFormat::Full,
            ..Settings::default()
        };
        settings.apply_theme(Theme::Minimal);
        let mut time = LocalTime {
            year: 2026,
            month: 9,
            day: 23,
            weekday: 3,
            hour: 23,
            minute: 59,
            ..LocalTime::default()
        };
        face.draw(time, &settings, 1.5)?;
        let original = face.bitmap().clone();
        assert_eq!(original.data()[3], 0);
        assert!(original.pixels().iter().any(|p| p.alpha() > 200));
        let start = Instant::now();
        for second in 1..60 {
            time.second = second;
            face.draw(time, &settings, 1.5)?;
            assert_eq!(face.bitmap().width(), original.width());
            assert_eq!(face.bitmap().height(), original.height());
        }
        assert!(face.bitmap().data() != original.data());
        let warm = face.glyphs.len();
        for second in (0..59).rev() {
            time.second = second;
            face.draw(time, &settings, 1.5)?;
        }
        println!(
            "118 face updates at 150% scaling took {:?}",
            start.elapsed()
        );
        assert_eq!(face.glyphs.len(), warm);
        assert!(face.bitmap().data() == original.data());
        time.day += 1;
        time.weekday += 1;
        time.hour = 0;
        time.minute = 0;
        face.draw(time, &settings, 1.5)?;
        assert_eq!(face.label, "12:00:00 AM, Thursday, September 24");

        let mut updated = settings.clone();
        updated.background_opacity = 0.6;
        let count = face.glyphs.len();
        face.settings_changed(&settings, &updated);
        assert_eq!(face.glyphs.len(), count);
        face.draw(time, &updated, 1.5)?;
        assert_eq!(
            face.bitmap().pixels()[face.bitmap().width() as usize / 2].alpha(),
            153
        );
        face.settings_changed(&updated, &Settings::default());
        face.draw(time, &Settings::default(), 1.)?;
        assert_eq!(face.label, "12:00 AM");
        assert!(face.bitmap().height() < original.height());
        Ok(())
    }
}
