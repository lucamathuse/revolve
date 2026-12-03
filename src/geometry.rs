use std::f32::consts::TAU;

pub const OUTER_RADIUS: f32 = 128.0;
pub const INNER_RADIUS: f32 = 40.0;
pub const ICON_RADIUS: f32 = (OUTER_RADIUS + INNER_RADIUS) / 2.0;
pub const SHADOW_MARGIN: f32 = 28.0;
pub const SELECT_RADIUS: f32 = 28.0;
pub const TAP_SLOP: f32 = 6.0;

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
}
