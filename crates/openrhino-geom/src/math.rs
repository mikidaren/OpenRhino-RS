//! Small 3D math types used across OpenRhino geometry.
//!
//! Coordinates follow the right-handed, Z-up CAD convention of Rhino and
//! FreeCAD: X = right, Y = depth/forward, Z = up.

use serde::{Deserialize, Serialize};
use std::ops::{Add, Mul, Neg, Sub};

/// A 3D vector / point with double-precision coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub fn zero() -> Self {
        Self::new(0.0, 0.0, 0.0)
    }

    pub fn unit_x() -> Self {
        Self::new(1.0, 0.0, 0.0)
    }

    pub fn unit_y() -> Self {
        Self::new(0.0, 1.0, 0.0)
    }

    pub fn unit_z() -> Self {
        Self::new(0.0, 0.0, 1.0)
    }

    pub fn add(self, other: Self) -> Self {
        self + other
    }

    pub fn sub(self, other: Self) -> Self {
        self - other
    }

    pub fn scale(self, factor: f64) -> Self {
        self * factor
    }

    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    /// Returns the unit vector in the same direction, or zero for a
    /// zero / non-finite vector.
    pub fn normalize(self) -> Self {
        let len = self.length();
        if len > 0.0 && len.is_finite() {
            self.scale(1.0 / len)
        } else {
            Self::zero()
        }
    }

    pub fn lerp(self, other: Self, t: f64) -> Self {
        self + (other - self).scale(t)
    }

    pub fn distance(self, other: Self) -> f64 {
        (self - other).length()
    }

    /// Rotates around the Z axis by `radians` (counter-clockwise looking
    /// down +Z, right-handed).
    pub fn rotate_z(self, radians: f64) -> Self {
        let (sin, cos) = radians.sin_cos();
        Self::new(
            self.x * cos - self.y * sin,
            self.x * sin + self.y * cos,
            self.z,
        )
    }

    pub fn rotate_z_deg(self, degrees: f64) -> Self {
        self.rotate_z(degrees.to_radians())
    }

    /// Rotates around an arbitrary axis through the origin using
    /// Rodrigues' rotation formula. An axis shorter than `1e-12`
    /// (or non-finite) is a safe no-op and leaves `self` unchanged.
    pub fn rotate_axis(self, axis: Self, angle_rad: f64) -> Self {
        let len = axis.length();
        if !len.is_finite() || len < 1e-12 {
            return self;
        }
        let axis = axis.scale(1.0 / len);
        let (sin, cos) = angle_rad.sin_cos();
        self.scale(cos) + axis.cross(self).scale(sin) + axis.scale(axis.dot(self) * (1.0 - cos))
    }

    pub fn to_f32(self) -> [f32; 3] {
        [self.x as f32, self.y as f32, self.z as f32]
    }

    pub fn from_f32(values: [f32; 3]) -> Self {
        Self::new(values[0] as f64, values[1] as f64, values[2] as f64)
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

impl Mul<f64> for Vec3 {
    type Output = Self;
    fn mul(self, rhs: f64) -> Self {
        Self::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

/// A right-handed orthonormal plane frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub origin: Vec3,
    pub x_axis: Vec3,
    pub y_axis: Vec3,
    pub normal: Vec3,
}

impl Plane {
    /// The XY plane through the origin (normal +Z).
    pub fn xy() -> Self {
        Self {
            origin: Vec3::zero(),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_y(),
            normal: Vec3::unit_z(),
        }
    }

    /// The XZ plane through the origin. `point_at(u, v)` moves along +X
    /// for `u` and +Z for `v`; the normal is -Y to stay right-handed.
    pub fn xz() -> Self {
        Self {
            origin: Vec3::zero(),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_z(),
            normal: Vec3::new(0.0, -1.0, 0.0),
        }
    }

    /// The YZ plane through the origin: +Y for `u`, +Z for `v`, normal +X.
    pub fn yz() -> Self {
        Self {
            origin: Vec3::zero(),
            x_axis: Vec3::unit_y(),
            y_axis: Vec3::unit_z(),
            normal: Vec3::unit_x(),
        }
    }

    /// Builds an orthonormal frame with the given normal, choosing a
    /// stable in-plane X axis. A zero normal falls back to +Z.
    pub fn from_origin_normal(origin: Vec3, normal: Vec3) -> Self {
        let n = normal.normalize();
        let n = if n == Vec3::zero() { Vec3::unit_z() } else { n };
        let helper = if n.y.abs() < 0.9 {
            Vec3::unit_y()
        } else {
            Vec3::unit_x()
        };
        let x_axis = helper.cross(n).normalize();
        let y_axis = n.cross(x_axis);
        Self {
            origin,
            x_axis,
            y_axis,
            normal: n,
        }
    }

    pub fn point_at(&self, u: f64, v: f64) -> Vec3 {
        self.origin + self.x_axis.scale(u) + self.y_axis.scale(v)
    }
}

/// An axis-aligned bounding box. [`BoundingBox::empty`] uses inverted
/// infinite bounds so that [`BoundingBox::expand`] works intuitively.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoundingBox {
    pub min: Vec3,
    pub max: Vec3,
}

impl BoundingBox {
    pub fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    pub fn empty() -> Self {
        Self {
            min: Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
            max: Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
        }
    }

    pub fn expand(&mut self, point: Vec3) {
        self.min = Vec3::new(
            self.min.x.min(point.x),
            self.min.y.min(point.y),
            self.min.z.min(point.z),
        );
        self.max = Vec3::new(
            self.max.x.max(point.x),
            self.max.y.max(point.y),
            self.max.z.max(point.z),
        );
    }

    pub fn merge(&mut self, other: &BoundingBox) {
        if other.is_valid() {
            self.expand(other.min);
            self.expand(other.max);
        }
    }

    pub fn center(&self) -> Vec3 {
        if self.is_valid() {
            (self.min + self.max).scale(0.5)
        } else {
            Vec3::zero()
        }
    }

    pub fn size(&self) -> Vec3 {
        if self.is_valid() {
            self.max - self.min
        } else {
            Vec3::zero()
        }
    }

    pub fn is_valid(&self) -> bool {
        self.min.x <= self.max.x
            && self.min.y <= self.max.y
            && self.min.z <= self.max.z
            && self.min.x.is_finite()
            && self.min.y.is_finite()
            && self.min.z.is_finite()
            && self.max.x.is_finite()
            && self.max.y.is_finite()
            && self.max.z.is_finite()
    }
}
