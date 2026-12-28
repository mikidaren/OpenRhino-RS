use glam::{Vec2, Vec3};

pub struct Light {
    position: Vec3,
    kind: u32,
    direction: Vec3,
    outer: f32,
    intensity: Vec3,
    inner: f32,
    size: Vec2,
    range: f32,
    pub casts_shadow: bool,
}

pub struct Sample {
    pub direction: Vec3,
    pub distance: f32,
    pub irradiance: Vec3,
}

impl Light {
    pub fn from_row(row: &[f32]) -> Self {
        Self {
            position: Vec3::from_slice(row),
            kind: row[3] as u32,
            direction: Vec3::from_slice(&row[4..]),
            outer: row[7],
            intensity: Vec3::from_slice(&row[8..]),
            inner: row[11],
            size: Vec2::from_slice(&row[12..]),
            range: row[14],
            casts_shadow: row[15] != 0.,
        }
    }

    pub fn sample(&self, surface: Vec3, jitter: Vec2) -> Option<Sample> {
        let mut point = self.position;
        if self.kind == 3 {
            let axis = if self.direction.z.abs() > 0.9 {
                Vec3::X
            } else {
                Vec3::Z
            };
            let right = self.direction.cross(axis).normalize();
            let up = self.direction.cross(right);
            point += jitter.x * self.size.x * right + jitter.y * self.size.y * up;
        }
        let delta = point - surface;
        let d2 = delta.length_squared();
        if d2 <= f32::EPSILON {
            return None;
        }
        let distance = d2.sqrt();
        let direction = delta / distance;
        let cos = -direction.dot(self.direction);
        let mut shape = match self.kind {
            2 => {
                let t = ((cos - self.outer) / (self.inner - self.outer)).clamp(0., 1.);
                t * t * (3. - 2. * t)
            }
            3 => cos.max(0.),
            _ => 1.,
        };
        if self.range > 0. {
            shape *= (1. - (distance / self.range).powi(4)).max(0.).powi(2);
        }
        (shape > 0.).then_some(Sample {
            direction,
            distance,
            irradiance: self.intensity * shape / d2,
        })
    }

    pub fn is_area(&self) -> bool {
        self.kind == 3
    }
}

#[test]
fn point_falloff_spot_direction_and_rectangular_sidedness() {
    let mut data = [
        0., 0., 2., 1., 0., 0., -1., 0.8, 3., 1., 0.3, 0.95, 2., 1., 0., 1.,
    ];
    let near = Vec3::Z;
    let light = Light::from_row(&data);
    assert_eq!(light.sample(near, Vec2::ZERO).unwrap().irradiance.x, 3.);
    assert_eq!(
        light.sample(Vec3::ZERO, Vec2::ZERO).unwrap().irradiance.x,
        0.75
    );
    data[3] = 2.;
    let spot = Light::from_row(&data);
    assert!(spot.sample(near, Vec2::ZERO).is_some());
    assert!(spot.sample(Vec3::new(3., 0., 0.), Vec2::ZERO).is_none());
    data[3] = 3.;
    let area = Light::from_row(&data);
    assert!(area.sample(Vec3::Z * 3., Vec2::ZERO).is_none());
    assert_ne!(
        area.sample(near, Vec2::ZERO).unwrap().direction,
        area.sample(near, Vec2::splat(0.35)).unwrap().direction
    );
}
