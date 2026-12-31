//! Explicit perspective camera projection in rebased display metres.
//! Clips transient presentation triangles/rails against the near plane and
//! four side planes; the model and the complete scene shadow casters remain intact.
use super::environment::CameraScene;
use tomo_geom::Vec3;

#[derive(Clone, Copy, Debug)]
pub(super) struct CameraProjection {
    pub eye: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub near: f64,
    pub focal_pixels: f64,
    tan_x: f64,
    tan_y: f64,
}
impl CameraProjection {
    pub fn new(camera: CameraScene, origin: Vec3, width: u32, height: u32) -> Self {
        let eye = camera.eye - origin;
        let forward = (camera.target - camera.eye).normalize();
        let right = forward.cross(camera.up).normalize();
        let up = right.cross(forward).normalize();
        let tan_y = (camera.fov_deg.to_radians() * 0.5).tan();
        Self {
            eye,
            forward,
            right,
            up,
            near: camera.near_m,
            focal_pixels: f64::from(height) * 0.5 / tan_y,
            tan_x: tan_y * f64::from(width) / f64::from(height),
            tan_y,
        }
    }
    fn distances(self, p: Vec3) -> [f64; 5] {
        let rel = p - self.eye;
        let depth = rel.dot(self.forward);
        let x = rel.dot(self.right);
        let y = rel.dot(self.up);
        [
            depth - self.near,
            depth * self.tan_x + x,
            depth * self.tan_x - x,
            depth * self.tan_y + y,
            depth * self.tan_y - y,
        ]
    }
    /// Near + side clip, carrying real interpolated render attributes.
    /// A triangle intersected with five halfspaces has at most 8 vertices.
    pub fn triangles<T: Copy>(
        self,
        input: [T; 3],
        position: impl Fn(T) -> Vec3,
        interpolate: impl Fn(T, T, f64) -> T,
        mut emit: impl FnMut([T; 3]),
    ) {
        let distances = input.map(|v| self.distances(position(v)));
        if distances.iter().all(|ds| ds.iter().all(|d| *d >= 0.0)) {
            emit(input);
            return;
        }
        if (0..5).any(|i| distances.iter().all(|ds| ds[i] < 0.0)) {
            return;
        }
        let mut source = [input[0]; 8];
        source[..3].copy_from_slice(&input);
        let mut output = source;
        let mut size = 3;
        for plane in 0..5 {
            let mut count = 0;
            let mut prev = source[size - 1];
            let mut d_prev = self.distances(position(prev))[plane];
            for current in source[..size].iter().copied() {
                let d = self.distances(position(current))[plane];
                // Avoid emitting duplicate exact-plane vertices on entry or exit.
                if (d_prev < 0.0 && d > 0.0) || (d_prev > 0.0 && d < 0.0) {
                    output[count] = interpolate(prev, current, d_prev / (d_prev - d));
                    count += 1;
                }
                if d >= 0.0 {
                    output[count] = current;
                    count += 1;
                }
                prev = current;
                d_prev = d;
            }
            if count < 3 {
                return;
            }
            std::mem::swap(&mut source, &mut output);
            size = count;
        }
        for i in 1..size - 1 {
            emit([source[0], source[i], source[i + 1]]);
        }
    }

    /// Same finite visible camera interval for authored semantic edge rails.
    pub fn rail(self, input: [Vec3; 2]) -> Option<[Vec3; 2]> {
        let a = self.distances(input[0]);
        let b = self.distances(input[1]);
        let (mut from, mut to) = (0.0_f64, 1.0_f64);
        for i in 0..5 {
            if a[i] < 0.0 && b[i] < 0.0 {
                return None;
            }
            if a[i] < 0.0 {
                from = from.max(a[i] / (a[i] - b[i]));
            } else if b[i] < 0.0 {
                to = to.min(a[i] / (a[i] - b[i]));
            }
        }
        (from <= to).then(|| [input[0].lerp(input[1], from), input[0].lerp(input[1], to)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn camera() -> CameraProjection {
        CameraProjection::new(
            CameraScene {
                eye: Vec3::new(1000., 2000., 3.),
                target: Vec3::new(1000., 2001., 3.),
                up: Vec3::unit_z(),
                fov_deg: 90.,
                near_m: 0.1,
            },
            Vec3::new(1000., 2000., 3.),
            200,
            100,
        )
    }
    #[test]
    fn interior_camera_uses_world_eye_and_exact_vertical_fov() {
        let cam = camera();
        assert_eq!(cam.eye, Vec3::zero());
        assert_eq!(cam.forward, Vec3::unit_y());
        assert_eq!(cam.right, Vec3::unit_x());
        assert_eq!(cam.up, Vec3::unit_z());
        assert!((cam.focal_pixels - 50.).abs() < 1e-12);
        let mut tris = Vec::new();
        // This body crosses the near plane, plus one off-screen side.
        cam.triangles(
            [
                Vec3::new(-3., 1., 0.),
                Vec3::new(1., 1., 0.),
                Vec3::new(0., -1., 1.),
            ],
            |v| v,
            Vec3::lerp,
            |t| tris.push(t),
        );
        assert!(!tris.is_empty());
        for v in tris.into_iter().flatten() {
            assert!(cam.distances(v).iter().all(|d| *d >= -1e-12), "{v:?}");
        }
        let clipped = cam
            .rail([Vec3::new(0., -1., 0.), Vec3::new(0., 1., 0.)])
            .unwrap();
        assert!((clipped[0].y - 0.1).abs() < 1e-12);
        assert_eq!(clipped[1], Vec3::unit_y());
        assert!(
            cam.rail([Vec3::new(0., -2., 0.), Vec3::new(0., -1., 0.)])
                .is_none()
        );
    }
    #[test]
    fn camera_clip_interpolates_vertex_attributes_not_just_positions() {
        let cam = camera();
        let mut tris = Vec::new();
        let a = (Vec3::new(0., 0., 0.), 0.);
        let b = (Vec3::new(0., 1., 0.), 1.);
        let c = (Vec3::new(0.4, 1., 0.1), 1.);
        cam.triangles(
            [a, b, c],
            |v| v.0,
            |(p, w), (q, x), t| (p.lerp(q, t), w + (x - w) * t),
            |t| tris.push(t),
        );
        assert_eq!(tris.len(), 2);
        assert!(
            tris.into_iter()
                .flatten()
                .all(|(p, w)| (p.y - w).abs() < 1e-12)
        );
    }
}
