use glam::{Mat4, Vec3};
use tomo_render_gpu::trace::Still;

pub const CASES: [&str; 6] = ["museum", "living", "curtain", "night", "garden", "district"];
pub const WIDTH: usize = 192;
pub const HEIGHT: usize = 128;
const STONE: [f32; 4] = [0.65, 0.63, 0.58, 1.];
const OAK: [f32; 4] = [0.43, 0.21, 0.08, 1.];
const DARK: [f32; 4] = [0.095, 0.10, 0.12, 1.];

#[derive(Default)]
pub struct Model {
    pub vertices: Vec<f32>,
    pub placements: Vec<f32>,
    pub camera: Vec<f32>,
    pub sky: Vec<u8>,
    pub fixtures: Vec<f32>,
    pub tiles: Vec<f32>,
    pub atlas: Vec<u8>,
}

impl Model {
    pub fn still(&self) -> Still {
        let mut s = Still::placed(
            &self.vertices,
            self.sky.clone(),
            1,
            &self.camera,
            &self.placements,
        );
        s.set_fixtures(&self.fixtures);
        s.textures(self.tiles.clone(), self.atlas.clone(), 0);
        s
    }

    fn face(&mut self, origin: Vec3, u: Vec3, v: Vec3, tint: [f32; 4]) {
        let normal = u.cross(v).normalize();
        for p in [
            origin,
            origin + u,
            origin + u + v,
            origin,
            origin + u + v,
            origin + v,
        ] {
            self.vertices.extend(p.to_array());
            self.vertices.extend(normal.to_array());
            self.vertices.extend(tint);
            self.vertices
                .extend([0., if tint[3] < 1. { 0.04 } else { 0.72 }]);
        }
    }

    // Z up, dimensions in metres, minimum corner followed by spans.
    fn block(&mut self, at: [f32; 3], span: [f32; 3], tint: [f32; 4]) {
        let a = Vec3::from(at);
        let [x, y, z] = [Vec3::X * span[0], Vec3::Y * span[1], Vec3::Z * span[2]];
        for (u, v, w) in [(x, y, z), (y, z, x), (z, x, y)] {
            self.face(a, v, u, tint);
            self.face(a + w, u, v, tint);
        }
    }
}

pub fn scene(case: &str) -> Model {
    let mut m = Model::default();
    m.sky = [145, 168, 199, 255, 55, 60, 72, 255].to_vec();
    m.block(
        [-80., -80., -0.3],
        [160., 160., 0.3],
        [0.28, 0.27, 0.25, 1.],
    );
    let mut sun = Vec3::new(0.8, -0.6, 0.85).normalize();
    let (eye, target, ev) = match case {
        "museum" => {
            m.block([-5., 0., 0.], [10., 6., 0.25], STONE);
            m.block([-5., 3., 0.25], [10., 3., 3.6], STONE);
            m.block([-5.3, -0.6, 3.85], [10.6, 6.6, 0.45], STONE);
            for x in [-4.5, -1.5, 1.5, 4.5] {
                m.block([x - 0.16, 0.35, 0.25], [0.32, 0.45, 3.6], STONE);
            }
            ([8., -12., 2.4], [0., 1., 2.], 0.48)
        }
        "living" => {
            for x in [-4.2, 4.] {
                m.block([x, -5., 0.], [0.2, 9., 3.4], STONE);
            }
            m.block([-4., -5., 3.4], [8., 9., 0.25], STONE);
            m.block([-4., -5., 0.], [8., 0.2, 3.4], STONE);
            for (x, w) in [(-4., 1.), (1., 3.)] {
                m.block([x, 3.8, 0.], [w, 0.2, 3.4], STONE);
            }
            m.block([-3., 3.8, 2.8], [4., 0.2, 0.6], STONE);
            m.block([-3., 3.8, 0.], [4., 0.2, 0.55], STONE);
            m.block([-1.1, 0.4, 0.65], [2.2, 1., 0.09], OAK);
            for x in [-1., 0.84] {
                m.block([x, 0.42, 0.], [0.16, 0.96, 0.65], OAK);
            }
            m.block([-6., 11., 0.], [11., 2., 4.], STONE);
            sun = Vec3::new(-0.55, 1., 0.58).normalize();
            ([1.7, -4.4, 1.55], [-0.1, 2., 1.4], 0.75)
        }
        "curtain" | "night" => {
            for z in [0., 3., 6.] {
                m.block([-5., 0., z], [10., 4., 0.2], STONE);
            }
            m.block([-5., 3.8, 0.], [10., 0.2, 6.], OAK);
            for x in -3..=3 {
                m.block([x as f32 * 1.6, -0.06, 0.], [0.09, 0.14, 6.], DARK);
            }
            for y in [0.09, 0.18, 0.27] {
                m.block([-4.8, y, 0.2], [9.6, 0.012, 5.8], [0.62, 0.84, 0.96, 0.14]);
            }
            if case == "night" {
                m.sky = vec![14, 21, 39, 255, 6, 7, 9, 255];
                sun = Vec3::NEG_Z;
                for z in [2.85, 5.85] {
                    m.fixtures.extend([
                        0., 1.9, z, 3., 0., 0., -1., 0., 32., 16., 6., 0., 6., 0.45, 12., 1.,
                    ]);
                }
            }
            ([6., -10., 2.6], [0., 1., 3.], 0.6)
        }
        "garden" => {
            m.block([-5., 3., 0.], [10., 0.2, 3.], STONE);
            m.block([-0.09, 0., 0.], [0.18, 0.18, 2.6], OAK);
            m.face(
                Vec3::new(-1.6, 0., 1.),
                Vec3::X * 3.2,
                Vec3::Z * 2.2,
                [1.; 4],
            );
            m.tiles.resize((m.vertices.len() / 36 - 2) * 13, 0.);
            for uv in [[0., 0., 1., 0., 1., 1.], [0., 0., 1., 1., 0., 1.]] {
                m.tiles.push(-1.);
                m.tiles.extend(uv);
                m.tiles.extend([0., 0., 0.5, 1., 1., 1.]);
            }
            for y in 0i32..512 {
                for x in 0i32..512 {
                    let leaf = (x % 64 - 32).pow(2) + 2 * (y % 64 - 32).pow(2) < 900;
                    m.atlas.extend([70, 142, 47, if leaf { 255 } else { 0 }]);
                }
            }
            ([3., -6., 3.4], [0., 0.8, 1.35], 0.6)
        }
        "district" => {
            let start = m.vertices.len() / 12;
            m.block([-2., -2., 0.], [4., 4., 7.], STONE);
            m.block([-1.8, -2.1, 2.], [3.6, 0.2, 3.], DARK);
            m.placements.extend([
                start as f32,
                (m.vertices.len() / 12 - start) as f32,
                110.,
                0.,
            ]);
            for i in 0..110 {
                let p = Vec3::new((i % 11) as f32 * 7. - 35., (i / 11) as f32 * 7. - 31.5, 0.);
                m.placements
                    .extend(Mat4::from_translation(p).to_cols_array());
            }
            ([56., -76., 63.], [0., 0., 3.], 0.48)
        }
        _ => unreachable!(),
    };
    let (eye, target) = (Vec3::from(eye), Vec3::from(target));
    let view = Mat4::look_at_rh(eye, target, Vec3::Z);
    let proj = Mat4::perspective_rh(
        41_f32.to_radians(),
        WIDTH as f32 / HEIGHT as f32,
        0.03,
        500.,
    );
    m.camera.extend((proj * view).inverse().to_cols_array());
    m.camera.extend(sun.to_array());
    m.camera
        .extend([ev, 1., WIDTH as f32, HEIGHT as f32, 0., 10.]);
    m.camera.extend((target - eye).normalize().to_array());
    m
}
