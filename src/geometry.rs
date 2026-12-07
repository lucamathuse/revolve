use std::collections::VecDeque;
use std::f32::consts::TAU;

pub const OUTER_RADIUS: f32 = 128.0;
pub const INNER_RADIUS: f32 = 40.0;
pub const ICON_RADIUS: f32 = (OUTER_RADIUS + INNER_RADIUS) / 2.0;
pub const SHADOW_MARGIN: f32 = 28.0;
pub const SELECT_RADIUS: f32 = 28.0;
pub const TAP_SLOP: f32 = 6.0;
const STROKE_JITTER: f32 = 6.0;
const TURN_LEG: f32 = 18.0;
const TURN_COS: f32 = 0.7;
const STROKE_POINTS: usize = 96;

pub fn surface_size(scale: f32) -> i32 {
    ((OUTER_RADIUS + SHADOW_MARGIN) * 2.0 * scale).ceil() as i32
}

pub fn slice_at(dx: f32, dy: f32, count: usize, scale: f32) -> Option<usize> {
    if count == 0 || (dx * dx + dy * dy).sqrt() < SELECT_RADIUS * scale {
        return None;
    }
    let step = TAU / count as f32;
    let angle = dx.atan2(-dy).rem_euclid(TAU);
    Some(((angle + step / 2.0) / step) as usize % count)
}

pub fn pick_slice(current: (f32, f32), farthest: (f32, f32), count: usize, scale: f32, quick: bool) -> Option<usize> {
    slice_at(current.0, current.1, count, scale).or_else(|| {
        if quick { slice_at(farthest.0, farthest.1, count, scale) } else { None }
    })
}

pub fn reaches(offset: (f32, f32), radius: f32, scale: f32) -> bool {
    offset.0 * offset.0 + offset.1 * offset.1 >= (radius * scale) * (radius * scale)
}

pub fn slice_angle(index: usize, count: usize) -> f32 {
    index as f32 * TAU / count as f32
}

pub fn polar(radius: f32, angle: f32) -> (f32, f32) {
    (radius * angle.sin(), -radius * angle.cos())
}

#[derive(Default)]
pub struct Gesture {
    points: VecDeque<(f32, f32, f64)>,
}

impl Gesture {
    pub fn add(&mut self, point: (f32, f32), at: f64) {
        if self.points.back().is_some_and(|&(x, y, _)| (x, y) == point) {
            return;
        }
        if self.points.len() == STROKE_POINTS {
            self.points.pop_front();
        }
        self.points.push_back((point.0, point.1, at));
    }

    pub fn mark(&self, scale: f32, pause_ms: f64, now: f64) -> Option<(f32, f32)> {
        let &(x, y, _) = self.points.back()?;
        let far = |a: (f32, f32), b: (f32, f32), r: f32| reaches((a.0 - b.0, a.1 - b.1), r, scale);
        let mut corner = None;
        let mut last_move = None;
        for &(cx, cy, at) in self.points.iter().rev() {
            if last_move.is_none() && far((cx, cy), (x, y), STROKE_JITTER) {
                last_move = Some(at);
            }
            if corner.is_none() && far((cx, cy), (x, y), TURN_LEG) {
                corner = Some((cx, cy));
            }
            if corner.is_some() && last_move.is_some() {
                break;
            }
        }
        if reaches((x, y), INNER_RADIUS, scale) && last_move.is_some_and(|at| now - at >= pause_ms) {
            return Some((x, y));
        }
        let (cx, cy) = corner.filter(|&c| reaches(c, INNER_RADIUS, scale))?;
        let (ox, oy) = (x - cx, y - cy);
        let cos = (cx * ox + cy * oy) / ((cx * cx + cy * cy).sqrt() * (ox * ox + oy * oy).sqrt());
        if cos >= TURN_COS {
            return None;
        }
        let detour = |&&(px, py, _): &&(f32, f32, f64)| (px * px + py * py).sqrt() + ((x - px).powi(2) + (y - py).powi(2)).sqrt();
        let sharpest = self.points.iter().max_by(|a, b| detour(a).total_cmp(&detour(b)));
        Some(sharpest.map(|&(px, py, _)| (px, py)).filter(|&p| reaches(p, INNER_RADIUS, scale)).unwrap_or((cx, cy)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directions_map_to_slices() {
        assert_eq!(slice_at(0.0, -50.0, 8, 1.0), Some(0));
        assert_eq!(slice_at(50.0, 0.0, 8, 1.0), Some(2));
        assert_eq!(slice_at(0.0, 50.0, 8, 1.0), Some(4));
        assert_eq!(slice_at(-50.0, 0.0, 8, 1.0), Some(6));
        assert_eq!(slice_at(-30.0, -30.0, 8, 1.0), Some(7));
    }

    #[test]
    fn dead_zone_scales_with_dpi() {
        assert_eq!(slice_at(35.0, 0.0, 8, 1.0), Some(2));
        assert_eq!(slice_at(35.0, 0.0, 8, 1.5), None);
    }

    #[test]
    fn quick_flick_survives_bounce_back() {
        let farthest = (0.0, -60.0);
        let bounced = (0.0, -10.0);
        assert_eq!(pick_slice(bounced, farthest, 8, 1.0, true), Some(0));
        assert_eq!(pick_slice(bounced, farthest, 8, 1.0, false), None);
        assert_eq!(pick_slice((60.0, 0.0), farthest, 8, 1.0, true), Some(2));
    }

    fn gesture(points: &[(f32, f32)]) -> Gesture {
        let mut gesture = Gesture::default();
        for (i, &p) in points.iter().enumerate() {
            gesture.add(p, i as f64 * 10.0);
        }
        gesture
    }

    fn line(from: (f32, f32), to: (f32, f32), steps: usize) -> Vec<(f32, f32)> {
        (1..=steps).map(|i| {
            let t = i as f32 / steps as f32;
            (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
        }).collect()
    }

    #[test]
    fn a_turn_marks_the_corner() {
        let mut points = line((0.0, 0.0), (0.0, -80.0), 8);
        points.extend(line((0.0, -80.0), (40.0, -80.0), 4));
        let corner = gesture(&points).mark(1.0, 250.0, 120.0).unwrap();
        assert_eq!(corner, (0.0, -80.0));
    }

    #[test]
    fn a_straight_or_gently_curved_stroke_marks_nothing() {
        let points = line((0.0, 0.0), (0.0, -120.0), 12);
        assert_eq!(gesture(&points).mark(1.0, 250.0, 120.0), None);
        let curve: Vec<(f32, f32)> = (1..=12).map(|i| {
            let a = i as f32 * 0.03;
            (120.0 * a.sin() * i as f32 / 12.0, -120.0 * a.cos() * i as f32 / 12.0)
        }).collect();
        assert_eq!(gesture(&curve).mark(1.0, 250.0, 120.0), None);
    }

    #[test]
    fn a_pause_marks_where_the_cursor_rests() {
        let points = line((0.0, 0.0), (70.0, 0.0), 7);
        let s = gesture(&points);
        assert_eq!(s.mark(1.0, 250.0, 100.0), None);
        assert_eq!(s.mark(1.0, 250.0, 330.0), Some((70.0, 0.0)));
    }

    #[test]
    fn turns_and_pauses_near_the_centre_do_not_count() {
        let mut points = line((0.0, 0.0), (0.0, -30.0), 3);
        points.extend(line((0.0, -30.0), (20.0, -30.0), 3));
        let s = gesture(&points);
        assert_eq!(s.mark(1.0, 250.0, 1000.0), None);
    }
}
