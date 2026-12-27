//! The geometry behind the big cover, with no GPU in it: where each cover
//! stands at a moment of a change, how the camera projects it, how it is
//! lit, and how the scene fits its box.
//!
//! Units are cover widths. The resting cover is 1 × 1, centred on the
//! origin of the screen plane (z = 0), facing the eye, which sits `FOCAL`
//! in front of it. x runs right, y down (as on screen), z away from you.
use crate::prefs::CoverChange;
use std::f32::consts::FRAC_PI_2;

/// The eye's distance from the screen plane. Smaller is stronger perspective.
pub const FOCAL: f32 = 2.6;
/// How far the Tilted cover is turned: its right edge recedes, as on an old iPod.
pub const TILT: f32 = -0.42;
/// The floor the covers stand on and reflect in: just under the resting cover.
pub const FLOOR: f32 = 0.5 + 0.01;
/// How far below the floor the reflection fades out.
pub const REFLECTION: f32 = 0.3;
/// The part of the reflection the box makes room for (the rest is too faint to see).
const REFLECTION_ROOM: f32 = 0.6;
/// The covers a change works with: the one before, the two trading places,
/// and the one after.
pub const STRIP: usize = 4;
/// Where the song playing sits in the strip when nothing moves.
pub const FOCUS: usize = 1;

/// Where a cover is and how it looks at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// Which cover of the strip.
    pub slot: usize,
    pub center: [f32; 3],
    /// Turn about the vertical axis, radians. Positive turns the face to
    /// the left, bringing its right edge toward you.
    pub yaw: f32,
    /// Turn in the screen plane, radians, clockwise.
    pub roll: f32,
    /// Side length (1 at rest).
    pub scale: f32,
    pub opacity: f32,
    /// Extra blur, in mip levels.
    pub blur: f32,
}

impl Pose {
    fn at(slot: usize) -> Self {
        Pose { slot, center: [0.0; 3], yaw: 0.0, roll: 0.0, scale: 1.0, opacity: 1.0, blur: 0.0 }
    }

    /// Lowers a shrunken cover so it still stands on the floor (`stand` 1)
    /// or keeps it centred (`stand` 0).
    fn standing(mut self, stand: f32) -> Self {
        self.center[1] += (0.5 - self.scale * 0.5) * stand;
        self
    }
}

/// How long each change takes, in seconds.
pub fn duration(change: CoverChange) -> f32 {
    match change {
        CoverChange::Fade => 0.6,
        CoverChange::Carousel => 0.65,
        CoverChange::Swipe => 0.5,
        CoverChange::Cube => 0.7,
    }
}

/// The strip slots a change goes from and to. Forward the strip is
/// [before, old, new, after]; back it is [before, new, old, after].
pub fn ends(back: bool) -> (usize, usize) {
    if back {
        (2, 1)
    } else {
        (1, 2)
    }
}

/// Smootherstep on 0..1.
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// A damped spring's step response that has settled by t = 1. Lower
/// `damping` (0..1) overshoots more.
pub fn spring(t: f32, damping: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    if crate::ui::theme::fresh() {
        // Straight there.
        let x = 9.0 * t;
        return 1.0 - (1.0 + x) * (-x).exp();
    }
    // The envelope falls to e^-6.2 (0.2 %) at t = 1.
    let decay = 6.2;
    let omega = decay / damping;
    let damped = omega * (1.0 - damping * damping).sqrt();
    1.0 - (-decay * t).exp() * ((damped * t).cos() + decay / damped * (damped * t).sin())
}

/// 0 at both ends and 1 in the middle: how far the scene pulls back.
pub fn bump(t: f32) -> f32 {
    let e = smooth(t);
    4.0 * e * (1.0 - e)
}

/// `t` rescaled so that `a..b` becomes 0..1, clamped.
fn span(t: f32, a: f32, b: f32) -> f32 {
    ((t - a) / (b - a)).clamp(0.0, 1.0)
}

/// The song playing, at rest: flat, or turned by `tilt` (0..1, the
/// Tilted style's spring) and standing on the reflection's floor.
pub fn rest(tilt: f32) -> Vec<Pose> {
    staged(vec![Pose::at(FOCUS)], tilt)
}

/// Every cover of a change at time `t` (0..1 of its duration), in no
/// particular order, for a cover tilted by `tilt` (0..1).
pub fn poses(change: CoverChange, back: bool, t: f32, tilt: f32) -> Vec<Pose> {
    let (from, to) = ends(back);
    let dir = if back { -1.0 } else { 1.0 };
    let t = t.clamp(0.0, 1.0);
    match change {
        CoverChange::Fade => {
            // Automix: the old cover sinks back, softens and fades while the
            // new one settles in over it from a little closer.
            let k = smooth(span(t, 0.0, 0.8));
            let old_scale = if back { 1.0 + 0.1 * k } else { 1.0 - 0.12 * k };
            let old = Pose { scale: old_scale, opacity: 1.0 - smooth(span(t, 0.05, 0.75)), blur: 2.5 * k, ..Pose::at(from) };
            let k = spring(span(t, 0.1, 1.0), 0.9);
            let new_scale = if back { 0.88 + 0.12 * k } else { 1.08 - 0.08 * k };
            let new = Pose { scale: new_scale, opacity: smooth(span(t, 0.08, 0.62)), blur: 2.0 * (1.0 - k), ..Pose::at(to) };
            staged(vec![old, new], tilt)
        }
        CoverChange::Swipe => {
            // Flung off sideways, turning away; the next one follows it in.
            let k = smooth(span(t, 0.0, 0.8));
            let old = Pose {
                center: [-1.1 * k * dir, 0.04 * k, 0.0],
                yaw: 0.35 * k * dir,
                roll: -0.12 * k * dir,
                scale: 1.0 - 0.1 * k,
                opacity: 1.0 - smooth(span(t, 0.2, 0.7)),
                ..Pose::at(from)
            };
            let k = spring(span(t, 0.12, 1.0), 0.75);
            let new = Pose {
                center: [(1.0 - k) * dir, 0.0, 0.0],
                yaw: -0.3 * (1.0 - k) * dir,
                roll: 0.06 * (1.0 - k) * dir,
                scale: 0.9 + 0.1 * k,
                opacity: smooth(span(t, 0.1, 0.45)),
                ..Pose::at(to)
            };
            staged(vec![old, new], tilt)
        }
        CoverChange::Carousel => {
            // Cover Flow: the strip glides one place; the scene pulls back
            // mid-move so the neighbours show at the sides, turned toward the
            // middle. Time is eased in first, so the glide starts gently and
            // lands with a little bounce. Only the cover in the middle takes
            // the tilt: the strip itself stays symmetric.
            let p = from as f32 + (to as f32 - from as f32) * spring(t.powf(1.5), 0.7);
            let zoom = 1.0 - 0.22 * bump(span(t, 0.0, 0.85));
            // The neighbours show up as the move starts and are gone as it lands.
            let shown = smooth(span(t, 0.0, 0.12)) * (1.0 - smooth(span(t, 0.6, 0.97)));
            let angle = TILT * tilt.max(0.0);
            let mut out = Vec::with_capacity(STRIP);
            for slot in 0..STRIP {
                let d = slot as f32 - p;
                let a = d.abs();
                let near = a.min(1.0);
                let far = (a - 1.0).max(0.0);
                let opacity = (1.0 - a).clamp(0.0, 1.0).max(shown * (2.2 - a).clamp(0.0, 1.0));
                if opacity < 0.002 {
                    continue;
                }
                let x = d.signum() * (near * 0.74 + far * 0.3);
                let z = near * 0.6 + far * 0.15;
                let yaw = d.signum() * near + angle * (1.0 - near);
                out.push(Pose { center: [x * zoom, 0.0, z * zoom], yaw, scale: zoom, opacity, ..Pose::at(slot) }.standing(tilt.clamp(0.0, 1.0)));
            }
            out
        }
        CoverChange::Cube => {
            // The covers are faces of a cube: it turns a quarter, bringing
            // the next song round from the side (the previous one, going
            // back), pulling back just enough to stay inside the box.
            let phi = FRAC_PI_2 * spring(t.powf(1.5), 0.8) * dir;
            // Tilted, the cube's left face is in view too: the old cover as
            // the turn ends, the new one (going back) as it starts. It fades,
            // so the change begins and ends on one cover with nothing popping.
            let side = tilt.clamp(0.0, 1.0);
            let fading = side * if back { 1.0 - smooth(span(t, 0.0, 0.4)) } else { smooth(span(t, 0.6, 1.0)) };
            let shown = if back { [1.0, 1.0 - fading] } else { [1.0 - fading, 1.0] };
            let cube = |zoom: f32| {
                let faces = [(from, [0.0, 0.0, -0.5], 0.0, shown[0]), (to, [0.5 * dir, 0.0, 0.0], -FRAC_PI_2 * dir, shown[1])].map(|(slot, offset, yaw, opacity)| {
                    let o = turn(offset, phi);
                    let c = [o[0], o[1], 0.5 + o[2]];
                    Pose { center: [c[0] * zoom, c[1] * zoom, c[2] * zoom], yaw: yaw + phi, scale: zoom, opacity, ..Pose::at(slot) }
                });
                staged(faces.to_vec(), tilt)
            };
            let (lo, hi) = cube_room(tilt);
            let mut zoom = 1.0;
            // Twice: perspective makes the pull-back not quite proportional.
            for _ in 0..2 {
                let (l, h) = width(&cube(zoom));
                zoom = (zoom * (lo / l.min(-1e-3)).min(hi / h.max(1e-3))).min(1.0);
            }
            // A face fading away need not fit: the cube comes forward as it
            // goes, ending on the cover at full size.
            cube(zoom + (1.0 - zoom) * fading)
        }
    }
}

/// Stands shrunken covers on the floor and turns the whole scene by the tilt.
fn staged(poses: Vec<Pose>, tilt: f32) -> Vec<Pose> {
    let poses = poses.into_iter().map(|p| p.standing(tilt.clamp(0.0, 1.0))).collect();
    tilted(poses, tilt.max(0.0))
}

/// How far left and right of the middle the turning cube may reach: as far
/// as the resting cover, and tilted, a flat cover's width, which its box has
/// room for (a tilted cover is limited by its height).
fn cube_room(tilt: f32) -> (f32, f32) {
    let (lo, hi) = width(&rest(tilt));
    let wider = smooth(span(tilt, 0.5, 1.0));
    (lo + (lo.min(-0.5) - lo) * wider, hi + (hi.max(0.5) - hi) * wider)
}

/// How far left and right of the middle the covers reach on screen.
fn width(poses: &[Pose]) -> (f32, f32) {
    poses.iter().flat_map(|p| corners(p).map(project)).fold((0.0f32, 0.0f32), |(lo, hi), q| (lo.min(q[0]), hi.max(q[0])))
}

/// Rotates a point about the vertical axis through the origin (positive:
/// as `Pose::yaw`).
pub fn turn(p: [f32; 3], angle: f32) -> [f32; 3] {
    let (s, c) = angle.sin_cos();
    [p[0] * c + p[2] * s, p[1], -p[0] * s + p[2] * c]
}

/// Turns the whole scene about the resting cover's centre: the Tilted style.
pub fn tilted(poses: Vec<Pose>, amount: f32) -> Vec<Pose> {
    let angle = TILT * amount;
    if angle == 0.0 {
        return poses;
    }
    poses.into_iter().map(|p| Pose { center: turn(p.center, angle), yaw: p.yaw + angle, ..p }).collect()
}

/// The cover's edges as vectors: left to right and top to bottom, each as
/// long as the cover.
pub fn axes(p: &Pose) -> ([f32; 3], [f32; 3]) {
    let (sy, cy) = p.yaw.sin_cos();
    let (sr, cr) = p.roll.sin_cos();
    let s = p.scale;
    ([cr * cy * s, sr * s, -cr * sy * s], [-sr * cy * s, cr * s, sr * sy * s])
}

/// The corners: top left, top right, bottom right, bottom left.
pub fn corners(p: &Pose) -> [[f32; 3]; 4] {
    let (u, v) = axes(p);
    let c = p.center;
    let at = |a: f32, b: f32| [c[0] + (u[0] * a + v[0] * b) * 0.5, c[1] + (u[1] * a + v[1] * b) * 0.5, c[2] + (u[2] * a + v[2] * b) * 0.5];
    [at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)]
}

/// Where a point lands on the screen plane.
pub fn project(p: [f32; 3]) -> [f32; 2] {
    let k = FOCAL / (FOCAL + p[2]).max(0.05);
    [p[0] * k, p[1] * k]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The printed side faces the eye (a cube's far faces don't).
pub fn facing(p: &Pose) -> bool {
    let (u, v) = axes(p);
    let to_face = [p.center[0], p.center[1], p.center[2] + FOCAL];
    dot(cross(u, v), to_face) > 1e-4
}

/// How brightly a cover is lit by a soft light up and to the right of the
/// eye: 1 square on, darker as it turns away, a touch brighter toward it.
pub fn brightness(p: &Pose) -> f32 {
    let (u, v) = axes(p);
    let n = cross(u, v);
    let len = dot(n, n).sqrt().max(1e-6);
    // The normal toward the eye, and the light's direction.
    let n = [-n[0] / len, -n[1] / len, -n[2] / len];
    let l = [0.3, -0.3, -1.0];
    let ratio = dot(n, l) / -l[2];
    (0.6 + 0.4 * ratio.max(0.0)).min(1.04)
}

/// How the scene maps onto its box: `unit` px per cover width, and where
/// the screen plane's origin lands, in px from the box's top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub unit: f32,
    pub origin: [f32; 2],
}

/// Fits the resting cover (tilted by `tilt`, 0..1, with room for its
/// reflection) into a `width` × `height` box, centred. Flat, it fills a
/// square box exactly.
pub fn fit(tilt: f32, width: f32, height: f32) -> Fit {
    let pose = rest(tilt)[0];
    let c = corners(&pose);
    let mut lo = [f32::MAX; 2];
    let mut hi = [f32::MIN; 2];
    let mut add = |p: [f32; 3]| {
        let q = project(p);
        for i in 0..2 {
            lo[i] = lo[i].min(q[i]);
            hi[i] = hi[i].max(q[i]);
        }
    };
    for p in c {
        add(p);
    }
    if tilt > 0.0 {
        // The visible part of the reflection, under the bottom corners.
        let depth = FLOOR + REFLECTION * REFLECTION_ROOM * tilt.min(1.0);
        for p in [c[2], c[3]] {
            add([p[0], depth, p[2]]);
        }
    }
    let (w, h) = ((hi[0] - lo[0]).max(1e-3), (hi[1] - lo[1]).max(1e-3));
    let unit = (width / w).min(height / h);
    let mid = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
    Fit { unit, origin: [width * 0.5 - mid[0] * unit, height * 0.5 - mid[1] * unit] }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [CoverChange; 4] = CoverChange::ALL;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    /// The covers that can be seen: not faded out and facing the eye.
    fn seen(poses: &[Pose]) -> Vec<Pose> {
        poses.iter().copied().filter(|p| p.opacity > 0.01 && facing(p)).collect()
    }

    fn at_rest(p: &Pose) -> bool {
        p.center.iter().all(|c| close(*c, 0.0)) && close(p.yaw, 0.0) && close(p.roll, 0.0) && close(p.scale, 1.0) && close(p.opacity, 1.0) && close(p.blur, 0.0)
    }

    #[test]
    fn projection_is_one_to_one_on_the_screen_plane() {
        assert_eq!(project([0.3, -0.2, 0.0]), [0.3, -0.2]);
        // Farther away is smaller, nearer is bigger.
        assert!(project([0.5, 0.0, 1.0])[0] < 0.5);
        assert!(project([0.5, 0.0, -0.5])[0] > 0.5);
        // The resting cover's corners are the unit square.
        let c = corners(&Pose::at(FOCUS)).map(project);
        assert_eq!(c, [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]);
    }

    #[test]
    fn turning_keeps_the_size_and_faces() {
        let p = Pose { yaw: 0.7, roll: 0.3, scale: 0.8, ..Pose::at(0) };
        let (u, v) = axes(&p);
        assert!(close(dot(u, u).sqrt(), 0.8) && close(dot(v, v).sqrt(), 0.8) && close(dot(u, v), 0.0));
        // Positive yaw brings the right edge closer.
        let c = corners(&Pose { yaw: 0.4, ..Pose::at(0) });
        assert!(c[1][2] < 0.0 && c[0][2] > 0.0);
        assert!(facing(&Pose::at(0)));
        assert!(!facing(&Pose { yaw: std::f32::consts::PI, ..Pose::at(0) }));
        assert!(close(turn([1.0, 0.0, 0.0], FRAC_PI_2)[2], -1.0));
    }

    #[test]
    fn light_is_full_square_on_and_dims_when_turned_away() {
        assert!(close(brightness(&Pose::at(0)), 1.0));
        // The Tilted cover turns toward the light; a cube face edge-on is dim.
        assert!(brightness(&Pose { yaw: TILT, ..Pose::at(0) }) >= 1.0);
        assert!(brightness(&Pose { yaw: 1.5, ..Pose::at(0) }) < 0.75);
    }

    #[test]
    fn easing_starts_and_ends_in_place() {
        for f in [smooth as fn(f32) -> f32, |t| spring(t, 0.7), |t| spring(t, 0.9)] {
            assert_eq!(f(0.0), 0.0);
            assert_eq!(f(1.0), 1.0);
            assert!(f(0.5) > 0.3);
        }
        // A light overshoot at most, and no jump at the end.
        let max = (0..=1000).map(|i| spring(i as f32 / 1000.0, 0.7)).fold(0.0, f32::max);
        assert!(max > 1.0 && max < 1.06, "{max}");
        assert!((spring(0.999, 0.7) - 1.0).abs() < 0.01);
        assert_eq!(bump(0.0), 0.0);
        assert!(close(bump(0.5), 1.0));
        assert!(bump(1.0).abs() < 1e-6);
    }

    #[test]
    fn every_change_starts_on_the_old_cover_and_ends_on_the_new() {
        for change in ALL {
            for back in [false, true] {
                let (from, to) = ends(back);
                let start = seen(&poses(change, back, 0.0, 0.0));
                assert_eq!(start.len(), 1, "{change:?} back {back}: {start:?}");
                assert!(start[0].slot == from && at_rest(&start[0]), "{change:?} back {back}: {start:?}");
                let end = seen(&poses(change, back, 1.0, 0.0));
                assert_eq!(end.len(), 1, "{change:?} back {back}: {end:?}");
                assert!(end[0].slot == to && at_rest(&end[0]), "{change:?} back {back}: {end:?}");
                // Both are on screen in the middle of it.
                let mid = seen(&poses(change, back, 0.3, 0.0));
                assert!(mid.iter().any(|p| p.slot == from) && mid.iter().any(|p| p.slot == to), "{change:?} back {back}: {mid:?}");
            }
        }
    }

    #[test]
    fn going_back_runs_the_other_way() {
        for change in [CoverChange::Carousel, CoverChange::Swipe, CoverChange::Cube] {
            let x = |back: bool, slot: usize| poses(change, back, 0.4, 0.0).iter().find(|p| p.slot == slot).map(|p| project(p.center)[0]).unwrap();
            let (from, to) = ends(false);
            // Forward the old cover leaves to the left and the new one comes from the right.
            assert!(x(false, from) < -0.05 && x(false, to) > 0.05, "{change:?}");
            let (from, to) = ends(true);
            assert!(x(true, from) > 0.05 && x(true, to) < -0.05, "{change:?}");
        }
    }

    #[test]
    fn the_carousel_shows_its_neighbours_only_while_moving() {
        let mid = seen(&poses(CoverChange::Carousel, false, 0.3, 0.0));
        // The song before the old one, both changing places, and the one after the new.
        assert!(mid.len() >= 3, "{mid:?}");
        let before = mid.iter().find(|p| p.slot == 0).expect("the cover before");
        assert!(before.center[0] < -0.5 && before.yaw < 0.0);
        // Turned toward the middle: the outer edges are nearer.
        for p in &mid {
            if p.center[0].abs() > 0.3 {
                assert!(p.yaw.signum() == p.center[0].signum() && p.center[2] > 0.0, "{p:?}");
            }
        }
        // And the whole strip is smaller while it moves.
        assert!(mid.iter().all(|p| p.scale < 0.9));
    }

    #[test]
    fn the_cube_turns_a_quarter_to_the_next_face() {
        let mid = poses(CoverChange::Cube, false, 0.5, 0.0);
        let old = mid.iter().find(|p| p.slot == 1).unwrap();
        let new = mid.iter().find(|p| p.slot == 2).unwrap();
        // Two faces of one cube: a right angle apart, sharing an edge.
        assert!(close((new.yaw - old.yaw).abs(), FRAC_PI_2));
        let (a, b) = (corners(old), corners(new));
        let shared = a.iter().filter(|p| b.iter().any(|q| (0..3).all(|i| close(p[i], q[i])))).count();
        assert_eq!(shared, 2);
        // At the end the old face is out of sight round the side.
        let end = poses(CoverChange::Cube, false, 1.0, 0.0);
        assert!(!facing(end.iter().find(|p| p.slot == 1).unwrap()));
    }

    #[test]
    fn standing_covers_keep_their_feet_on_the_floor() {
        for p in poses(CoverChange::Carousel, false, 0.5, 1.0) {
            assert!(close(p.center[1] + p.scale * 0.5, 0.5), "{p:?}");
        }
        // Centred when not standing.
        assert!(poses(CoverChange::Carousel, false, 0.5, 0.0).iter().all(|p| close(p.center[1], 0.0)));
    }

    #[test]
    fn flat_fills_its_square() {
        let f = fit(0.0, 300.0, 300.0);
        assert!(close(f.unit, 300.0));
        assert!(close(f.origin[0], 150.0) && close(f.origin[1], 150.0));
    }

    #[test]
    fn tilted_fits_inside_its_box_with_its_reflection() {
        for (w, h) in [(300.0, 336.0), (460.0, 515.0), (300.0, 300.0)] {
            let f = fit(1.0, w, h);
            let pose = rest(1.0)[0];
            let c = corners(&pose);
            let px = |p: [f32; 3]| {
                let q = project(p);
                [f.origin[0] + q[0] * f.unit, f.origin[1] + q[1] * f.unit]
            };
            let reflection = FLOOR + REFLECTION * REFLECTION_ROOM;
            for p in c.iter().copied().chain([[c[2][0], reflection, c[2][2]], [c[3][0], reflection, c[3][2]]]) {
                let q = px(p);
                assert!(q[0] > -0.01 && q[0] < w + 0.01 && q[1] > -0.01 && q[1] < h + 0.01, "{q:?} outside {w}x{h}");
            }
            // Smaller than flat, the left edge nearer (taller) than the right.
            assert!(f.unit < w);
            let left = px(c[3])[1] - px(c[0])[1];
            let right = px(c[2])[1] - px(c[1])[1];
            assert!(left > right * 1.1, "{left} {right}");
            // It uses most of the box: no tiny cover.
            assert!(left > h * 0.6);
        }
    }

    #[test]
    fn tilting_turns_the_whole_scene_about_the_cover() {
        let still = rest(1.0);
        assert!(close(still[0].yaw, TILT) && still[0].center == [0.0; 3]);
        // A cube corner stays a cube corner: both faces turn alike.
        let mid = poses(CoverChange::Cube, false, 0.5, 1.0);
        assert!(close((mid[1].yaw - mid[0].yaw).abs(), FRAC_PI_2));
        // Every change starts and ends on the tilted cover.
        for change in ALL {
            for back in [false, true] {
                for t in [0.0, 1.0] {
                    let shown = seen(&poses(change, back, t, 1.0));
                    assert_eq!(shown.len(), 1, "{change:?} {back} {t}");
                    let (p, r) = (shown[0], still[0]);
                    assert!(close(p.yaw, r.yaw) && close(p.scale, 1.0) && (0..3).all(|i| close(p.center[i], r.center[i])), "{change:?} {back} {t}: {p:?}");
                }
            }
        }
    }

    #[test]
    fn the_cube_stays_inside_the_box_as_it_turns() {
        for tilt in [0.0, 1.0] {
            let (lo, hi) = cube_room(tilt);
            for back in [false, true] {
                for i in 0..=20 {
                    // Faces in full view fit; one fading away may lean a
                    // little past the edge as it goes.
                    for p in poses(CoverChange::Cube, back, i as f32 / 20.0, tilt) {
                        let (l, h) = width(&[p]);
                        let slack = 0.02 + 0.25 * (1.0 - p.opacity);
                        assert!(l >= lo - slack && h <= hi + slack, "tilt {tilt} back {back} t {i}: {p:?} {l}..{h} beyond {lo}..{hi}");
                    }
                }
            }
        }
        // That room is inside the box, whatever its height (the cover's
        // box is a square up to 1.12 times as tall).
        for (w, h) in [(300.0, 300.0), (300.0, 336.0), (500.0, 560.0)] {
            for tilt in [0.0, 0.25, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0] {
                let f = fit(tilt, w, h);
                let (lo, hi) = cube_room(tilt);
                let (left, right) = (f.origin[0] + lo * f.unit, f.origin[0] + hi * f.unit);
                assert!(left > -0.01 && right < w + 0.01, "{w}x{h} tilt {tilt}: {left}..{right}");
            }
        }
        // Flat, it pulls back noticeably mid-turn.
        let mid = poses(CoverChange::Cube, false, 0.3, 0.0);
        assert!(mid[0].scale < 0.85, "{mid:?}");
    }
}
