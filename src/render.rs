use crate::config::{FALLBACK_ICON, Icon, Slice};
use crate::fonts::Fonts;
use crate::geometry::*;
use crate::theme::Theme;
use ab_glyph::{Font, FontRef, OutlineCurve};
use std::f32::consts::{FRAC_PI_2, TAU};
use tiny_skia::*;

pub struct RingView<'a> {
    pub slices: &'a [&'a Slice],
    pub images: &'a [Option<Pixmap>],
    pub back: bool,
    pub labels: bool,
    pub hovered: Option<usize>,
    pub theme: &'a Theme,
    pub fonts: &'a Fonts,
    pub scale: f32,
    pub zoom: f32,
}

const CORNER_RADIUS: f32 = 4.0;
const SLICE_GAP: f32 = 2.0;
const ICON_SIZE: f32 = 20.0;
const LABEL_SIZE: f32 = 14.0;
const SMALL_LABEL_SIZE: f32 = 12.0;
const BACK_ICON: char = '\u{E72B}';

pub fn draw(pixels: &mut [u8], size: i32, view: &RingView) {
    let Some(mut pixmap) = PixmapMut::from_bytes(pixels, size as u32, size as u32) else { return };
    pixmap.fill(Color::TRANSPARENT);

    let half = size as f32 / 2.0;
    let k = view.scale * view.zoom;
    let ts = Transform::from_scale(k, k).post_translate(half, half);
    let theme = view.theme;
    let count = view.slices.len();

    draw_shadow(&mut pixmap, theme, ts);
    fill(&mut pixmap, &circle(0.0, 0.0, OUTER_RADIUS), theme.background, ts);
    stroke(&mut pixmap, &circle(0.0, 0.0, OUTER_RADIUS - 0.5), theme.border, 1.0, ts);

    if let Some(index) = view.hovered {
        let center = slice_angle(index, count);
        let half_span = TAU / count as f32 / 2.0;
        if let Some(wedge) = rounded_wedge(INNER_RADIUS + 4.0, OUTER_RADIUS - 4.0, center - half_span, center + half_span) {
            fill(&mut pixmap, &wedge, theme.hover_fill, ts);
        }
        let pill = (half_span * 0.45).min(0.3);
        if let Some(indicator) = arc_path(OUTER_RADIUS - 8.0, center - pill, center + pill) {
            stroke(&mut pixmap, &indicator, theme.accent, 3.0, ts);
        }
    }

    for (index, slice) in view.slices.iter().enumerate() {
        let (x, y) = polar(ICON_RADIUS, slice_angle(index, count));
        match (&slice.icon, view.images.get(index).and_then(Option::as_ref)) {
            (_, Some(image)) => draw_image(&mut pixmap, image, x, y, view.scale, ts),
            (Icon::Glyph(glyph), None) => draw_icon(&mut pixmap, &view.fonts.icons, *glyph, x, y, theme.text, ts),
            (Icon::File(_), None) => draw_icon(&mut pixmap, &view.fonts.icons, FALLBACK_ICON, x, y, theme.text, ts),
        }
    }

    fill(&mut pixmap, &circle(0.0, 0.0, INNER_RADIUS), theme.center_fill, ts);
    stroke(&mut pixmap, &circle(0.0, 0.0, INNER_RADIUS - 0.5), theme.center_border, 1.0, ts);

    if let Some(slice) = view.hovered.filter(|_| view.labels).and_then(|i| view.slices.get(i)) {
        draw_label(&mut pixmap, &view.fonts.text, &slice.label, theme.text, ts);
    } else if view.back {
        draw_icon(&mut pixmap, &view.fonts.icons, BACK_ICON, 0.0, 0.0, theme.text, ts);
    }
}

pub fn icon_pixels(scale: f32) -> u32 {
    (ICON_SIZE * scale).round().max(1.0) as u32
}

fn draw_image(pixmap: &mut PixmapMut, image: &Pixmap, x: f32, y: f32, scale: f32, ts: Transform) {
    let k = 1.0 / scale;
    let at = ts.pre_translate(x - ICON_SIZE / 2.0, y - ICON_SIZE / 2.0).pre_scale(k, k);
    let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
    pixmap.draw_pixmap(0, 0, image.as_ref(), &paint, at, None);
}

fn draw_shadow(pixmap: &mut PixmapMut, theme: &Theme, ts: Transform) {
    let reach = OUTER_RADIUS + SHADOW_MARGIN - 6.0;
    let start = (OUTER_RADIUS - 10.0) / reach;
    let color = theme.shadow;
    let faded = |alpha: f32| {
        let mut c = color;
        c.set_alpha(color.alpha() * alpha);
        c
    };
    let stops = vec![
        GradientStop::new(start, color),
        GradientStop::new(start + (1.0 - start) * 0.35, faded(0.45)),
        GradientStop::new(start + (1.0 - start) * 0.7, faded(0.12)),
        GradientStop::new(1.0, faded(0.0)),
    ];
    let center = Point::from_xy(0.0, 6.0);
    let Some(shader) = RadialGradient::new(center, 0.0, center, reach, stops, SpreadMode::Pad, Transform::identity()) else { return };
    let paint = Paint { shader, anti_alias: true, ..Default::default() };
    pixmap.fill_path(&circle(0.0, 6.0, reach), &paint, FillRule::Winding, ts, None);
}

fn draw_icon(pixmap: &mut PixmapMut, font: &FontRef, glyph: char, x: f32, y: f32, color: Color, ts: Transform) {
    let Some(units) = font.units_per_em() else { return };
    let id = font.glyph_id(glyph);
    let s = ICON_SIZE / units;
    let left = x - font.h_advance_unscaled(id) * s / 2.0;
    let baseline = y + (font.ascent_unscaled() + font.descent_unscaled()) * s / 2.0;
    if let Some(path) = glyph_path(font, id, s, left, baseline) {
        fill(pixmap, &path, color, ts);
    }
}

fn draw_label(pixmap: &mut PixmapMut, font: &FontRef, label: &str, color: Color, ts: Transform) {
    let Some(units) = font.units_per_em() else { return };
    let max_width = (INNER_RADIUS - 6.0) * 2.0;
    let mut size = LABEL_SIZE;
    let mut text = label.to_string();
    if text_width(font, &text, size / units) > max_width {
        size = SMALL_LABEL_SIZE;
        while text.chars().count() > 1 && text_width(font, &format!("{text}…"), size / units) > max_width {
            text.pop();
        }
        if text != label {
            text = format!("{}…", text.trim_end());
        }
    }
    let s = size / units;
    let mut pen = -text_width(font, &text, s) / 2.0;
    let baseline = size * 0.36;
    let mut previous = None;
    for c in text.chars() {
        let id = font.glyph_id(c);
        if let Some(prev) = previous {
            pen += font.kern_unscaled(prev, id) * s;
        }
        if let Some(path) = glyph_path(font, id, s, pen, baseline) {
            fill(pixmap, &path, color, ts);
        }
        pen += font.h_advance_unscaled(id) * s;
        previous = Some(id);
    }
}

fn text_width(font: &FontRef, text: &str, s: f32) -> f32 {
    let mut width = 0.0;
    let mut previous = None;
    for c in text.chars() {
        let id = font.glyph_id(c);
        if let Some(prev) = previous {
            width += font.kern_unscaled(prev, id);
        }
        width += font.h_advance_unscaled(id);
        previous = Some(id);
    }
    width * s
}

fn glyph_path(font: &FontRef, id: ab_glyph::GlyphId, s: f32, x: f32, baseline: f32) -> Option<Path> {
    let outline = font.outline(id)?;
    let map = |p: ab_glyph::Point| (x + p.x * s, baseline - p.y * s);
    let mut pb = PathBuilder::new();
    let mut last: Option<ab_glyph::Point> = None;
    for curve in &outline.curves {
        let (start, end) = match *curve {
            OutlineCurve::Line(a, b) => (a, b),
            OutlineCurve::Quad(a, _, b) => (a, b),
            OutlineCurve::Cubic(a, _, _, b) => (a, b),
        };
        if last != Some(start) {
            if last.is_some() {
                pb.close();
            }
            let (sx, sy) = map(start);
            pb.move_to(sx, sy);
        }
        match *curve {
            OutlineCurve::Line(_, b) => {
                let (bx, by) = map(b);
                pb.line_to(bx, by);
            }
            OutlineCurve::Quad(_, c, b) => {
                let ((cx, cy), (bx, by)) = (map(c), map(b));
                pb.quad_to(cx, cy, bx, by);
            }
            OutlineCurve::Cubic(_, c1, c2, b) => {
                let ((ax, ay), (cx, cy), (bx, by)) = (map(c1), map(c2), map(b));
                pb.cubic_to(ax, ay, cx, cy, bx, by);
            }
        }
        last = Some(end);
    }
    pb.close();
    pb.finish()
}

fn rounded_wedge(inner: f32, outer: f32, a0: f32, a1: f32) -> Option<Path> {
    let g = SLICE_GAP / 2.0;
    let r = CORNER_RADIUS;
    let (o0, o1) = (a0 + (g / outer).asin(), a1 - (g / outer).asin());
    let (i0, i1) = (a0 + (g / inner).asin(), a1 - (g / inner).asin());
    let p1 = polar(outer, o0);
    let p2 = polar(outer, o1);
    let p3 = polar(inner, i1);
    let p4 = polar(inner, i0);
    let toward = |from: (f32, f32), to: (f32, f32)| {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let len = (dx * dx + dy * dy).sqrt();
        (from.0 + dx / len * r, from.1 + dy / len * r)
    };

    let mut pb = PathBuilder::new();
    let start = toward(p1, p4);
    pb.move_to(start.0, start.1);
    let a = polar(outer, o0 + r / outer);
    pb.quad_to(p1.0, p1.1, a.0, a.1);
    arc_to(&mut pb, outer, o0 + r / outer, o1 - r / outer);
    let b = toward(p2, p3);
    pb.quad_to(p2.0, p2.1, b.0, b.1);
    let c = toward(p3, p2);
    pb.line_to(c.0, c.1);
    let d = polar(inner, i1 - r / inner);
    pb.quad_to(p3.0, p3.1, d.0, d.1);
    arc_to(&mut pb, inner, i1 - r / inner, i0 + r / inner);
    let e = toward(p4, p1);
    pb.quad_to(p4.0, p4.1, e.0, e.1);
    pb.close();
    pb.finish()
}

pub(crate) fn arc_path(radius: f32, a0: f32, a1: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let (x, y) = polar(radius, a0);
    pb.move_to(x, y);
    arc_to(&mut pb, radius, a0, a1);
    pb.finish()
}

fn arc_to(pb: &mut PathBuilder, radius: f32, a0: f32, a1: f32) {
    let pieces = ((a1 - a0).abs() / FRAC_PI_2).ceil().max(1.0) as usize;
    let step = (a1 - a0) / pieces as f32;
    let k = 4.0 / 3.0 * (step / 4.0).tan() * radius;
    for i in 0..pieces {
        let t0 = a0 + step * i as f32;
        let t1 = t0 + step;
        let (x0, y0) = polar(radius, t0);
        let (x1, y1) = polar(radius, t1);
        pb.cubic_to(
            x0 + k * t0.cos(),
            y0 + k * t0.sin(),
            x1 - k * t1.cos(),
            y1 - k * t1.sin(),
            x1,
            y1,
        );
    }
}

pub(crate) fn circle(x: f32, y: f32, r: f32) -> Path {
    PathBuilder::from_circle(x, y, r).unwrap_or_else(|| PathBuilder::new().finish().unwrap())
}

fn bgra_paint(color: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba(color.blue(), color.green(), color.red(), color.alpha()).unwrap());
    paint.anti_alias = true;
    paint
}

fn fill(pixmap: &mut PixmapMut, path: &Path, color: Color, ts: Transform) {
    pixmap.fill_path(path, &bgra_paint(color), FillRule::Winding, ts, None);
}

pub(crate) fn stroke_rgba(pixmap: &mut PixmapMut, path: &Path, color: Color, width: f32, ts: Transform) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let style = Stroke { width, line_cap: LineCap::Round, ..Default::default() };
    pixmap.stroke_path(path, &paint, &style, ts, None);
}

fn stroke(pixmap: &mut PixmapMut, path: &Path, color: Color, width: f32, ts: Transform) {
    let style = Stroke { width, line_cap: LineCap::Round, ..Default::default() };
    pixmap.stroke_path(path, &bgra_paint(color), &style, ts, None);
}
