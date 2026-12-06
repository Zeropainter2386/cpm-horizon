//! The part of `glam` 0.30 that cpm-core uses, written out so the mod has no registry
//! dependencies (the launcher builds it with the SDK alone). Same names, layouts and maths as
//! glam: column-major `Mat4`, `Quat` as (x, y, z, w), right-handed rotations. Checked by
//! cpm-core's own tests, which were written against glam.

use std::ops::{Add, AddAssign, Div, DivAssign, Index, IndexMut, Mul, MulAssign, Neg, Sub, SubAssign};

// ---- Vec3 ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self::splat(0.0);
    pub const ONE: Self = Self::splat(1.0);
    pub const X: Self = Self::new(1.0, 0.0, 0.0);
    pub const Y: Self = Self::new(0.0, 1.0, 0.0);
    pub const Z: Self = Self::new(0.0, 0.0, 1.0);

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    pub const fn splat(v: f32) -> Self {
        Self { x: v, y: v, z: v }
    }
    pub const fn from_array(a: [f32; 3]) -> Self {
        Self::new(a[0], a[1], a[2])
    }
    pub const fn to_array(&self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
    pub fn extend(self, w: f32) -> Vec4 {
        Vec4::new(self.x, self.y, self.z, w)
    }
    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: Self) -> Self {
        Self::new(self.y * o.z - o.y * self.z, self.z * o.x - o.z * self.x, self.x * o.y - o.x * self.y)
    }
    pub fn length_squared(self) -> f32 {
        self.dot(self)
    }
    pub fn length(self) -> f32 {
        self.length_squared().sqrt()
    }
    pub fn length_recip(self) -> f32 {
        self.length().recip()
    }
    pub fn distance(self, o: Self) -> f32 {
        (self - o).length()
    }
    pub fn distance_squared(self, o: Self) -> f32 {
        (self - o).length_squared()
    }
    pub fn normalize(self) -> Self {
        self * self.length_recip()
    }
    pub fn normalize_or(self, fallback: Self) -> Self {
        let rcp = self.length_recip();
        if rcp.is_finite() && rcp > 0.0 { self * rcp } else { fallback }
    }
    pub fn normalize_or_zero(self) -> Self {
        self.normalize_or(Self::ZERO)
    }
    pub fn abs(self) -> Self {
        Self::new(self.x.abs(), self.y.abs(), self.z.abs())
    }
    pub fn floor(self) -> Self {
        Self::new(self.x.floor(), self.y.floor(), self.z.floor())
    }
    pub fn round(self) -> Self {
        Self::new(self.x.round(), self.y.round(), self.z.round())
    }
    pub fn min(self, o: Self) -> Self {
        Self::new(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    pub fn max(self, o: Self) -> Self {
        Self::new(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
    pub fn min_element(self) -> f32 {
        self.x.min(self.y.min(self.z))
    }
    pub fn max_element(self) -> f32 {
        self.x.max(self.y.max(self.z))
    }
    pub fn lerp(self, o: Self, s: f32) -> Self {
        self + (o - self) * s
    }
    pub fn abs_diff_eq(self, o: Self, max_abs_diff: f32) -> bool {
        (self - o).abs().max_element() <= max_abs_diff
    }
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}

// The arithmetic each vector type has, written out (a `macro_rules!` here would make the
// Nightly fit scan count every API struct as built by this mod).
impl Add for Vec3 { type Output = Self; fn add(self, o: Self) -> Self { Self { x: self.x + o.x, y: self.y + o.y, z: self.z + o.z } } }
impl Sub for Vec3 { type Output = Self; fn sub(self, o: Self) -> Self { Self { x: self.x - o.x, y: self.y - o.y, z: self.z - o.z } } }
impl Mul for Vec3 { type Output = Self; fn mul(self, o: Self) -> Self { Self { x: self.x * o.x, y: self.y * o.y, z: self.z * o.z } } }
impl Div for Vec3 { type Output = Self; fn div(self, o: Self) -> Self { Self { x: self.x / o.x, y: self.y / o.y, z: self.z / o.z } } }
impl Mul<f32> for Vec3 { type Output = Self; fn mul(self, s: f32) -> Self { Self { x: self.x * s, y: self.y * s, z: self.z * s } } }
impl Mul<Vec3> for f32 { type Output = Vec3; fn mul(self, v: Vec3) -> Vec3 { Vec3 { x: self * v.x, y: self * v.y, z: self * v.z } } }
impl Div<f32> for Vec3 { type Output = Self; fn div(self, s: f32) -> Self { Self { x: self.x / s, y: self.y / s, z: self.z / s } } }
impl Add<f32> for Vec3 { type Output = Self; fn add(self, s: f32) -> Self { Self { x: self.x + s, y: self.y + s, z: self.z + s } } }
impl Sub<f32> for Vec3 { type Output = Self; fn sub(self, s: f32) -> Self { Self { x: self.x - s, y: self.y - s, z: self.z - s } } }
impl Neg for Vec3 { type Output = Self; fn neg(self) -> Self { Self { x: -self.x, y: -self.y, z: -self.z } } }
impl AddAssign for Vec3 { fn add_assign(&mut self, o: Self) { *self = *self + o; } }
impl SubAssign for Vec3 { fn sub_assign(&mut self, o: Self) { *self = *self - o; } }
impl MulAssign for Vec3 { fn mul_assign(&mut self, o: Self) { *self = *self * o; } }
impl MulAssign<f32> for Vec3 { fn mul_assign(&mut self, s: f32) { *self = *self * s; } }
impl DivAssign<f32> for Vec3 { fn div_assign(&mut self, s: f32) { *self = *self / s; } }

impl Add for Vec4 { type Output = Self; fn add(self, o: Self) -> Self { Self { x: self.x + o.x, y: self.y + o.y, z: self.z + o.z, w: self.w + o.w } } }
impl Sub for Vec4 { type Output = Self; fn sub(self, o: Self) -> Self { Self { x: self.x - o.x, y: self.y - o.y, z: self.z - o.z, w: self.w - o.w } } }
impl Mul for Vec4 { type Output = Self; fn mul(self, o: Self) -> Self { Self { x: self.x * o.x, y: self.y * o.y, z: self.z * o.z, w: self.w * o.w } } }
impl Div for Vec4 { type Output = Self; fn div(self, o: Self) -> Self { Self { x: self.x / o.x, y: self.y / o.y, z: self.z / o.z, w: self.w / o.w } } }
impl Mul<f32> for Vec4 { type Output = Self; fn mul(self, s: f32) -> Self { Self { x: self.x * s, y: self.y * s, z: self.z * s, w: self.w * s } } }
impl Mul<Vec4> for f32 { type Output = Vec4; fn mul(self, v: Vec4) -> Vec4 { Vec4 { x: self * v.x, y: self * v.y, z: self * v.z, w: self * v.w } } }
impl Div<f32> for Vec4 { type Output = Self; fn div(self, s: f32) -> Self { Self { x: self.x / s, y: self.y / s, z: self.z / s, w: self.w / s } } }
impl Add<f32> for Vec4 { type Output = Self; fn add(self, s: f32) -> Self { Self { x: self.x + s, y: self.y + s, z: self.z + s, w: self.w + s } } }
impl Sub<f32> for Vec4 { type Output = Self; fn sub(self, s: f32) -> Self { Self { x: self.x - s, y: self.y - s, z: self.z - s, w: self.w - s } } }
impl Neg for Vec4 { type Output = Self; fn neg(self) -> Self { Self { x: -self.x, y: -self.y, z: -self.z, w: -self.w } } }
impl AddAssign for Vec4 { fn add_assign(&mut self, o: Self) { *self = *self + o; } }
impl SubAssign for Vec4 { fn sub_assign(&mut self, o: Self) { *self = *self - o; } }
impl MulAssign for Vec4 { fn mul_assign(&mut self, o: Self) { *self = *self * o; } }
impl MulAssign<f32> for Vec4 { fn mul_assign(&mut self, s: f32) { *self = *self * s; } }
impl DivAssign<f32> for Vec4 { fn div_assign(&mut self, s: f32) { *self = *self / s; } }

impl Add for Vec2 { type Output = Self; fn add(self, o: Self) -> Self { Self { x: self.x + o.x, y: self.y + o.y } } }
impl Sub for Vec2 { type Output = Self; fn sub(self, o: Self) -> Self { Self { x: self.x - o.x, y: self.y - o.y } } }
impl Mul for Vec2 { type Output = Self; fn mul(self, o: Self) -> Self { Self { x: self.x * o.x, y: self.y * o.y } } }
impl Div for Vec2 { type Output = Self; fn div(self, o: Self) -> Self { Self { x: self.x / o.x, y: self.y / o.y } } }
impl Mul<f32> for Vec2 { type Output = Self; fn mul(self, s: f32) -> Self { Self { x: self.x * s, y: self.y * s } } }
impl Mul<Vec2> for f32 { type Output = Vec2; fn mul(self, v: Vec2) -> Vec2 { Vec2 { x: self * v.x, y: self * v.y } } }
impl Div<f32> for Vec2 { type Output = Self; fn div(self, s: f32) -> Self { Self { x: self.x / s, y: self.y / s } } }
impl Add<f32> for Vec2 { type Output = Self; fn add(self, s: f32) -> Self { Self { x: self.x + s, y: self.y + s } } }
impl Sub<f32> for Vec2 { type Output = Self; fn sub(self, s: f32) -> Self { Self { x: self.x - s, y: self.y - s } } }
impl Neg for Vec2 { type Output = Self; fn neg(self) -> Self { Self { x: -self.x, y: -self.y } } }
impl AddAssign for Vec2 { fn add_assign(&mut self, o: Self) { *self = *self + o; } }
impl SubAssign for Vec2 { fn sub_assign(&mut self, o: Self) { *self = *self - o; } }
impl MulAssign for Vec2 { fn mul_assign(&mut self, o: Self) { *self = *self * o; } }
impl MulAssign<f32> for Vec2 { fn mul_assign(&mut self, s: f32) { *self = *self * s; } }
impl DivAssign<f32> for Vec2 { fn div_assign(&mut self, s: f32) { *self = *self / s; } }

impl Index<usize> for Vec3 {
    type Output = f32;
    fn index(&self, i: usize) -> &f32 {
        match i {
            0 => &self.x,
            1 => &self.y,
            2 => &self.z,
            _ => panic!("Vec3 index {i} out of bounds"),
        }
    }
}
impl IndexMut<usize> for Vec3 {
    fn index_mut(&mut self, i: usize) -> &mut f32 {
        match i {
            0 => &mut self.x,
            1 => &mut self.y,
            2 => &mut self.z,
            _ => panic!("Vec3 index {i} out of bounds"),
        }
    }
}
impl std::fmt::Display for Vec3 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}, {}, {}]", self.x, self.y, self.z)
    }
}
impl From<[f32; 3]> for Vec3 {
    fn from(a: [f32; 3]) -> Self {
        Self::from_array(a)
    }
}
impl From<Vec3> for [f32; 3] {
    fn from(v: Vec3) -> Self {
        v.to_array()
    }
}
impl std::iter::Sum for Vec3 {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::ZERO, |a, b| a + b)
    }
}

// ---- Vec2 / Vec4 --------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}
impl Vec2 {
    pub const ZERO: Self = Self::new(0.0, 0.0);
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    pub const fn to_array(&self) -> [f32; 2] {
        [self.x, self.y]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}
impl Vec4 {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0, 0.0);
    pub const fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
        Self { x, y, z, w }
    }
    pub const fn from_array(a: [f32; 4]) -> Self {
        Self::new(a[0], a[1], a[2], a[3])
    }
    pub const fn to_array(&self) -> [f32; 4] {
        [self.x, self.y, self.z, self.w]
    }
    pub fn truncate(self) -> Vec3 {
        Vec3::new(self.x, self.y, self.z)
    }
    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z + self.w * o.w
    }
    pub fn abs(self) -> Self {
        Self::new(self.x.abs(), self.y.abs(), self.z.abs(), self.w.abs())
    }
    pub fn max_element(self) -> f32 {
        self.x.max(self.y).max(self.z.max(self.w))
    }
    pub fn abs_diff_eq(self, o: Self, max_abs_diff: f32) -> bool {
        (self - o).abs().max_element() <= max_abs_diff
    }
}

// ---- Quat ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

/// Euler angle orders. Only the ones cpm-core uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EulerRot {
    ZYX,
    XYZ,
}

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Self = Self { x: 0.0, y: 0.0, z: 0.0, w: 1.0 };

    pub const fn from_xyzw(x: f32, y: f32, z: f32, w: f32) -> Self {
        Self { x, y, z, w }
    }
    pub fn from_rotation_x(a: f32) -> Self {
        let (s, c) = (a * 0.5).sin_cos();
        Self::from_xyzw(s, 0.0, 0.0, c)
    }
    pub fn from_rotation_y(a: f32) -> Self {
        let (s, c) = (a * 0.5).sin_cos();
        Self::from_xyzw(0.0, s, 0.0, c)
    }
    pub fn from_rotation_z(a: f32) -> Self {
        let (s, c) = (a * 0.5).sin_cos();
        Self::from_xyzw(0.0, 0.0, s, c)
    }
    /// glam's `from_euler`: the rotations applied as `order` names them, left to right
    /// (ZYX: `Rz(a) * Ry(b) * Rx(c)`).
    pub fn from_euler(order: EulerRot, a: f32, b: f32, c: f32) -> Self {
        match order {
            EulerRot::ZYX => Self::from_rotation_z(a) * Self::from_rotation_y(b) * Self::from_rotation_x(c),
            EulerRot::XYZ => Self::from_rotation_x(a) * Self::from_rotation_y(b) * Self::from_rotation_z(c),
        }
    }
    pub fn length(self) -> f32 {
        (self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w).sqrt()
    }
    pub fn normalize(self) -> Self {
        let r = self.length().recip();
        Self::from_xyzw(self.x * r, self.y * r, self.z * r, self.w * r)
    }
    /// From a pure rotation matrix's columns (glam's `from_rotation_axes`).
    fn from_axes(x: Vec3, y: Vec3, z: Vec3) -> Self {
        let (m00, m01, m02) = (x.x, x.y, x.z);
        let (m10, m11, m12) = (y.x, y.y, y.z);
        let (m20, m21, m22) = (z.x, z.y, z.z);
        if m22 <= 0.0 {
            let dif10 = m11 - m00;
            let omm22 = 1.0 - m22;
            if dif10 <= 0.0 {
                let four_xsq = omm22 - dif10;
                let inv4x = 0.5 / four_xsq.sqrt();
                Self::from_xyzw(four_xsq * inv4x, (m01 + m10) * inv4x, (m02 + m20) * inv4x, (m12 - m21) * inv4x)
            } else {
                let four_ysq = omm22 + dif10;
                let inv4y = 0.5 / four_ysq.sqrt();
                Self::from_xyzw((m01 + m10) * inv4y, four_ysq * inv4y, (m12 + m21) * inv4y, (m20 - m02) * inv4y)
            }
        } else {
            let sum10 = m11 + m00;
            let opm22 = 1.0 + m22;
            if sum10 <= 0.0 {
                let four_zsq = opm22 - sum10;
                let inv4z = 0.5 / four_zsq.sqrt();
                Self::from_xyzw((m02 + m20) * inv4z, (m12 + m21) * inv4z, four_zsq * inv4z, (m01 - m10) * inv4z)
            } else {
                let four_wsq = opm22 + sum10;
                let inv4w = 0.5 / four_wsq.sqrt();
                Self::from_xyzw((m12 - m21) * inv4w, (m20 - m02) * inv4w, (m01 - m10) * inv4w, four_wsq * inv4w)
            }
        }
    }
    /// glam's `to_euler`, for the orders above.
    pub fn to_euler(self, order: EulerRot) -> (f32, f32, f32) {
        let (x, y, z, w) = (self.x, self.y, self.z, self.w);
        match order {
            EulerRot::ZYX => {
                // R = Rz(a) Ry(b) Rx(c)
                let sinr_cosp = 2.0 * (w * x + y * z);
                let cosr_cosp = 1.0 - 2.0 * (x * x + y * y);
                let c = sinr_cosp.atan2(cosr_cosp);
                let sinp = (2.0 * (w * y - z * x)).clamp(-1.0, 1.0);
                let b = sinp.asin();
                let siny_cosp = 2.0 * (w * z + x * y);
                let cosy_cosp = 1.0 - 2.0 * (y * y + z * z);
                let a = siny_cosp.atan2(cosy_cosp);
                (a, b, c)
            }
            EulerRot::XYZ => {
                // R = Rx(a) Ry(b) Rz(c)
                let sinb = (2.0 * (x * z + w * y)).clamp(-1.0, 1.0);
                let b = sinb.asin();
                let a = (2.0 * (w * x - y * z)).atan2(1.0 - 2.0 * (x * x + y * y));
                let c = (2.0 * (w * z - x * y)).atan2(1.0 - 2.0 * (y * y + z * z));
                (a, b, c)
            }
        }
    }
    pub fn mul_vec3(self, v: Vec3) -> Vec3 {
        let q = Vec3::new(self.x, self.y, self.z);
        let t = q.cross(v) * 2.0;
        v + t * self.w + q.cross(t)
    }
}

impl Mul for Quat {
    type Output = Self;
    fn mul(self, r: Self) -> Self {
        let (x0, y0, z0, w0) = (self.x, self.y, self.z, self.w);
        let (x1, y1, z1, w1) = (r.x, r.y, r.z, r.w);
        Self::from_xyzw(
            w0 * x1 + x0 * w1 + y0 * z1 - z0 * y1,
            w0 * y1 - x0 * z1 + y0 * w1 + z0 * x1,
            w0 * z1 + x0 * y1 - y0 * x1 + z0 * w1,
            w0 * w1 - x0 * x1 - y0 * y1 - z0 * z1,
        )
    }
}
impl Mul<Vec3> for Quat {
    type Output = Vec3;
    fn mul(self, v: Vec3) -> Vec3 {
        self.mul_vec3(v)
    }
}

// ---- Mat4 ---------------------------------------------------------------------------------------

/// Column-major, as glam: `x_axis`..`w_axis` are the columns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4 {
    pub x_axis: Vec4,
    pub y_axis: Vec4,
    pub z_axis: Vec4,
    pub w_axis: Vec4,
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat4 {
    pub const IDENTITY: Self = Self::from_cols(
        Vec4::new(1.0, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 1.0, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 1.0, 0.0),
        Vec4::new(0.0, 0.0, 0.0, 1.0),
    );
    pub const ZERO: Self = Self::from_cols(Vec4::ZERO, Vec4::ZERO, Vec4::ZERO, Vec4::ZERO);

    pub const fn from_cols(x_axis: Vec4, y_axis: Vec4, z_axis: Vec4, w_axis: Vec4) -> Self {
        Self { x_axis, y_axis, z_axis, w_axis }
    }
    pub const fn from_cols_array(m: &[f32; 16]) -> Self {
        Self::from_cols(
            Vec4::new(m[0], m[1], m[2], m[3]),
            Vec4::new(m[4], m[5], m[6], m[7]),
            Vec4::new(m[8], m[9], m[10], m[11]),
            Vec4::new(m[12], m[13], m[14], m[15]),
        )
    }
    pub const fn to_cols_array(&self) -> [f32; 16] {
        let (x, y, z, w) = (self.x_axis, self.y_axis, self.z_axis, self.w_axis);
        [x.x, x.y, x.z, x.w, y.x, y.y, y.z, y.w, z.x, z.y, z.z, z.w, w.x, w.y, w.z, w.w]
    }
    pub const fn to_cols_array_2d(&self) -> [[f32; 4]; 4] {
        [self.x_axis.to_array(), self.y_axis.to_array(), self.z_axis.to_array(), self.w_axis.to_array()]
    }
    pub fn from_cols_array_2d(m: &[[f32; 4]; 4]) -> Self {
        Self::from_cols(Vec4::from_array(m[0]), Vec4::from_array(m[1]), Vec4::from_array(m[2]), Vec4::from_array(m[3]))
    }
    pub fn col(&self, i: usize) -> Vec4 {
        match i {
            0 => self.x_axis,
            1 => self.y_axis,
            2 => self.z_axis,
            3 => self.w_axis,
            _ => panic!("Mat4 column {i} out of bounds"),
        }
    }
    pub fn from_translation(t: Vec3) -> Self {
        let mut m = Self::IDENTITY;
        m.w_axis = t.extend(1.0);
        m
    }
    pub fn from_scale(s: Vec3) -> Self {
        Self::from_cols(
            Vec4::new(s.x, 0.0, 0.0, 0.0),
            Vec4::new(0.0, s.y, 0.0, 0.0),
            Vec4::new(0.0, 0.0, s.z, 0.0),
            Vec4::new(0.0, 0.0, 0.0, 1.0),
        )
    }
    pub fn from_rotation_x(a: f32) -> Self {
        let (s, c) = a.sin_cos();
        Self::from_cols(
            Vec4::new(1.0, 0.0, 0.0, 0.0),
            Vec4::new(0.0, c, s, 0.0),
            Vec4::new(0.0, -s, c, 0.0),
            Vec4::new(0.0, 0.0, 0.0, 1.0),
        )
    }
    pub fn from_rotation_y(a: f32) -> Self {
        let (s, c) = a.sin_cos();
        Self::from_cols(
            Vec4::new(c, 0.0, -s, 0.0),
            Vec4::new(0.0, 1.0, 0.0, 0.0),
            Vec4::new(s, 0.0, c, 0.0),
            Vec4::new(0.0, 0.0, 0.0, 1.0),
        )
    }
    pub fn from_rotation_z(a: f32) -> Self {
        let (s, c) = a.sin_cos();
        Self::from_cols(
            Vec4::new(c, s, 0.0, 0.0),
            Vec4::new(-s, c, 0.0, 0.0),
            Vec4::new(0.0, 0.0, 1.0, 0.0),
            Vec4::new(0.0, 0.0, 0.0, 1.0),
        )
    }
    /// The rotation matrix of a unit quaternion (glam's `quat_to_axes`).
    pub fn from_quat(q: Quat) -> Self {
        let (x2, y2, z2) = (q.x + q.x, q.y + q.y, q.z + q.z);
        let (xx, xy, xz) = (q.x * x2, q.x * y2, q.x * z2);
        let (yy, yz, zz) = (q.y * y2, q.y * z2, q.z * z2);
        let (wx, wy, wz) = (q.w * x2, q.w * y2, q.w * z2);
        Self::from_cols(
            Vec4::new(1.0 - (yy + zz), xy + wz, xz - wy, 0.0),
            Vec4::new(xy - wz, 1.0 - (xx + zz), yz + wx, 0.0),
            Vec4::new(xz + wy, yz - wx, 1.0 - (xx + yy), 0.0),
            Vec4::new(0.0, 0.0, 0.0, 1.0),
        )
    }
    pub fn from_rotation_translation(q: Quat, t: Vec3) -> Self {
        let mut m = Self::from_quat(q);
        m.w_axis = t.extend(1.0);
        m
    }
    pub fn from_scale_rotation_translation(s: Vec3, q: Quat, t: Vec3) -> Self {
        let r = Self::from_quat(q);
        Self::from_cols(r.x_axis * s.x, r.y_axis * s.y, r.z_axis * s.z, t.extend(1.0))
    }
    pub fn determinant(&self) -> f32 {
        let [m00, m01, m02, m03] = self.x_axis.to_array();
        let [m10, m11, m12, m13] = self.y_axis.to_array();
        let [m20, m21, m22, m23] = self.z_axis.to_array();
        let [m30, m31, m32, m33] = self.w_axis.to_array();
        let a2323 = m22 * m33 - m23 * m32;
        let a1323 = m21 * m33 - m23 * m31;
        let a1223 = m21 * m32 - m22 * m31;
        let a0323 = m20 * m33 - m23 * m30;
        let a0223 = m20 * m32 - m22 * m30;
        let a0123 = m20 * m31 - m21 * m30;
        m00 * (m11 * a2323 - m12 * a1323 + m13 * a1223) - m01 * (m10 * a2323 - m12 * a0323 + m13 * a0223)
            + m02 * (m10 * a1323 - m11 * a0323 + m13 * a0123)
            - m03 * (m10 * a1223 - m11 * a0223 + m12 * a0123)
    }
    /// The inverse (general 4x4, cofactors). A singular matrix gives non-finite values, as glam.
    pub fn inverse(&self) -> Self {
        let m = self.to_cols_array();
        let mut inv = [0.0f32; 16];
        inv[0] = m[5] * m[10] * m[15] - m[5] * m[11] * m[14] - m[9] * m[6] * m[15] + m[9] * m[7] * m[14] + m[13] * m[6] * m[11]
            - m[13] * m[7] * m[10];
        inv[4] = -m[4] * m[10] * m[15] + m[4] * m[11] * m[14] + m[8] * m[6] * m[15] - m[8] * m[7] * m[14] - m[12] * m[6] * m[11]
            + m[12] * m[7] * m[10];
        inv[8] = m[4] * m[9] * m[15] - m[4] * m[11] * m[13] - m[8] * m[5] * m[15] + m[8] * m[7] * m[13] + m[12] * m[5] * m[11]
            - m[12] * m[7] * m[9];
        inv[12] = -m[4] * m[9] * m[14] + m[4] * m[10] * m[13] + m[8] * m[5] * m[14] - m[8] * m[6] * m[13] - m[12] * m[5] * m[10]
            + m[12] * m[6] * m[9];
        inv[1] = -m[1] * m[10] * m[15] + m[1] * m[11] * m[14] + m[9] * m[2] * m[15] - m[9] * m[3] * m[14] - m[13] * m[2] * m[11]
            + m[13] * m[3] * m[10];
        inv[5] = m[0] * m[10] * m[15] - m[0] * m[11] * m[14] - m[8] * m[2] * m[15] + m[8] * m[3] * m[14] + m[12] * m[2] * m[11]
            - m[12] * m[3] * m[10];
        inv[9] = -m[0] * m[9] * m[15] + m[0] * m[11] * m[13] + m[8] * m[1] * m[15] - m[8] * m[3] * m[13] - m[12] * m[1] * m[11]
            + m[12] * m[3] * m[9];
        inv[13] = m[0] * m[9] * m[14] - m[0] * m[10] * m[13] - m[8] * m[1] * m[14] + m[8] * m[2] * m[13] + m[12] * m[1] * m[10]
            - m[12] * m[2] * m[9];
        inv[2] = m[1] * m[6] * m[15] - m[1] * m[7] * m[14] - m[5] * m[2] * m[15] + m[5] * m[3] * m[14] + m[13] * m[2] * m[7]
            - m[13] * m[3] * m[6];
        inv[6] = -m[0] * m[6] * m[15] + m[0] * m[7] * m[14] + m[4] * m[2] * m[15] - m[4] * m[3] * m[14] - m[12] * m[2] * m[7]
            + m[12] * m[3] * m[6];
        inv[10] = m[0] * m[5] * m[15] - m[0] * m[7] * m[13] - m[4] * m[1] * m[15] + m[4] * m[3] * m[13] + m[12] * m[1] * m[7]
            - m[12] * m[3] * m[5];
        inv[14] = -m[0] * m[5] * m[14] + m[0] * m[6] * m[13] + m[4] * m[1] * m[14] - m[4] * m[2] * m[13] - m[12] * m[1] * m[6]
            + m[12] * m[2] * m[5];
        inv[3] = -m[1] * m[6] * m[11] + m[1] * m[7] * m[10] + m[5] * m[2] * m[11] - m[5] * m[3] * m[10] - m[9] * m[2] * m[7]
            + m[9] * m[3] * m[6];
        inv[7] = m[0] * m[6] * m[11] - m[0] * m[7] * m[10] - m[4] * m[2] * m[11] + m[4] * m[3] * m[10] + m[8] * m[2] * m[7]
            - m[8] * m[3] * m[6];
        inv[11] = -m[0] * m[5] * m[11] + m[0] * m[7] * m[9] + m[4] * m[1] * m[11] - m[4] * m[3] * m[9] - m[8] * m[1] * m[7]
            + m[8] * m[3] * m[5];
        inv[15] = m[0] * m[5] * m[10] - m[0] * m[6] * m[9] - m[4] * m[1] * m[10] + m[4] * m[2] * m[9] + m[8] * m[1] * m[6]
            - m[8] * m[2] * m[5];
        let det = m[0] * inv[0] + m[1] * inv[4] + m[2] * inv[8] + m[3] * inv[12];
        let r = det.recip();
        Self::from_cols_array(&inv.map(|v| v * r))
    }
    pub fn transpose(&self) -> Self {
        let c = self.to_cols_array_2d();
        Self::from_cols_array_2d(&[
            [c[0][0], c[1][0], c[2][0], c[3][0]],
            [c[0][1], c[1][1], c[2][1], c[3][1]],
            [c[0][2], c[1][2], c[2][2], c[3][2]],
            [c[0][3], c[1][3], c[2][3], c[3][3]],
        ])
    }
    pub fn mul_vec4(&self, v: Vec4) -> Vec4 {
        self.x_axis * v.x + self.y_axis * v.y + self.z_axis * v.z + self.w_axis * v.w
    }
    pub fn mul_mat4(&self, o: &Self) -> Self {
        Self::from_cols(self.mul_vec4(o.x_axis), self.mul_vec4(o.y_axis), self.mul_vec4(o.z_axis), self.mul_vec4(o.w_axis))
    }
    /// An affine point transform (w = 1; the projective row is ignored, as glam).
    pub fn transform_point3(&self, p: Vec3) -> Vec3 {
        (self.x_axis * p.x + self.y_axis * p.y + self.z_axis * p.z + self.w_axis).truncate()
    }
    pub fn transform_vector3(&self, v: Vec3) -> Vec3 {
        (self.x_axis * v.x + self.y_axis * v.y + self.z_axis * v.z).truncate()
    }
    /// glam's `to_scale_rotation_translation`: a negative determinant flips the x scale.
    pub fn to_scale_rotation_translation(&self) -> (Vec3, Quat, Vec3) {
        let det = self.determinant();
        let scale = Vec3::new(
            self.x_axis.truncate().length() * if det < 0.0 { -1.0 } else { 1.0 },
            self.y_axis.truncate().length(),
            self.z_axis.truncate().length(),
        );
        let inv = Vec3::new(scale.x.recip(), scale.y.recip(), scale.z.recip());
        let rotation = Quat::from_axes(
            self.x_axis.truncate() * inv.x,
            self.y_axis.truncate() * inv.y,
            self.z_axis.truncate() * inv.z,
        );
        (scale, rotation, self.w_axis.truncate())
    }
    pub fn abs_diff_eq(&self, o: Self, max_abs_diff: f32) -> bool {
        self.x_axis.abs_diff_eq(o.x_axis, max_abs_diff)
            && self.y_axis.abs_diff_eq(o.y_axis, max_abs_diff)
            && self.z_axis.abs_diff_eq(o.z_axis, max_abs_diff)
            && self.w_axis.abs_diff_eq(o.w_axis, max_abs_diff)
    }
    pub fn is_finite(&self) -> bool {
        self.to_cols_array().iter().all(|v| v.is_finite())
    }
}

impl std::fmt::Display for Mat4 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let c = self.to_cols_array_2d();
        write!(f, "[{:?}, {:?}, {:?}, {:?}]", c[0], c[1], c[2], c[3])
    }
}

impl Mul for Mat4 {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        self.mul_mat4(&o)
    }
}
impl MulAssign for Mat4 {
    fn mul_assign(&mut self, o: Self) {
        *self = self.mul_mat4(&o);
    }
}
impl Mul<Vec4> for Mat4 {
    type Output = Vec4;
    fn mul(self, v: Vec4) -> Vec4 {
        self.mul_vec4(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inverse_undoes() {
        let m = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0)) * Mat4::from_rotation_y(0.7) * Mat4::from_scale(Vec3::splat(2.0));
        assert!((m * m.inverse()).abs_diff_eq(Mat4::IDENTITY, 1e-5));
    }

    #[test]
    fn quat_and_matrix_agree() {
        let q = Quat::from_rotation_z(0.3) * Quat::from_rotation_y(-1.1) * Quat::from_rotation_x(0.4);
        let m = Mat4::from_rotation_z(0.3) * Mat4::from_rotation_y(-1.1) * Mat4::from_rotation_x(0.4);
        assert!(Mat4::from_quat(q).abs_diff_eq(m, 1e-5));
        let (a, b, c) = q.to_euler(EulerRot::ZYX);
        assert!((a - 0.3).abs() < 1e-5 && (b + 1.1).abs() < 1e-5 && (c - 0.4).abs() < 1e-5);
        let (s, r, t) = (Mat4::from_translation(Vec3::X) * m).to_scale_rotation_translation();
        assert!(s.abs_diff_eq(Vec3::ONE, 1e-5) && t.abs_diff_eq(Vec3::X, 1e-6));
        assert!(Mat4::from_quat(r).abs_diff_eq(m, 1e-5));
    }
}
