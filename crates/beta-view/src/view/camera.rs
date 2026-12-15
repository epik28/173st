use glam::{Mat4, Vec3, Vec4};

use crate::view::error::ViewError;

/// Free-fly perspective camera. Yaw zero looks toward +Z; positive pitch looks upward.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub fov_y_degrees: f32,
    pub near: f32,
    pub far: f32,
}
impl Camera {
    pub fn new(
        position: Vec3,
        yaw: f32,
        pitch: f32,
        fov_y_degrees: f32,
        near: f32,
        far: f32,
    ) -> Result<Self, ViewError> {
        let camera = Self {
            position,
            yaw,
            pitch,
            fov_y_degrees,
            near,
            far,
        };
        camera.validate()?;
        Ok(camera)
    }
    pub fn beta_start(spawn: [i32; 3]) -> Self {
        Self {
            position: Vec3::new(
                spawn[0] as f32 + 12.0,
                spawn[1] as f32 + 18.0,
                spawn[2] as f32 - 22.0,
            ),
            yaw: 0.0,
            pitch: -0.35,
            fov_y_degrees: 70.0,
            near: 0.05,
            far: 128.0,
        }
    }
    pub fn validate(self) -> Result<(), ViewError> {
        if !self.position.is_finite()
            || !self.yaw.is_finite()
            || !self.pitch.is_finite()
            || !self.fov_y_degrees.is_finite()
            || !(1.0..179.0).contains(&self.fov_y_degrees)
            || !self.near.is_finite()
            || !self.far.is_finite()
            || self.near <= 0.0
            || self.far <= self.near
        {
            return Err(ViewError::InvalidCamera);
        }
        Ok(())
    }
    #[must_use]
    pub fn forward(self) -> Vec3 {
        let cp = self.pitch.cos();
        Vec3::new(self.yaw.sin() * cp, self.pitch.sin(), self.yaw.cos() * cp).normalize()
    }
    #[must_use]
    pub fn right(self) -> Vec3 {
        Vec3::new(-self.yaw.cos(), 0.0, self.yaw.sin())
    }
    pub fn rotate(&mut self, yaw_delta: f32, pitch_delta: f32) -> Result<(), ViewError> {
        self.yaw += yaw_delta;
        self.pitch = (self.pitch + pitch_delta).clamp(-1.553343, 1.553343);
        self.validate()
    }
    pub fn move_local(
        &mut self,
        forward: f32,
        strafe: f32,
        vertical: f32,
        speed: f32,
        dt: f32,
    ) -> Result<(), ViewError> {
        if ![forward, strafe, vertical, speed, dt]
            .into_iter()
            .all(f32::is_finite)
            || speed < 0.0
            || dt < 0.0
        {
            return Err(ViewError::InvalidCamera);
        }
        let horizontal = Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos());
        let right = self.right();
        self.position += (horizontal * forward + right * strafe + Vec3::Y * vertical) * speed * dt;
        self.validate()
    }
    pub fn view_projection(self, aspect: f32) -> Result<Mat4, ViewError> {
        self.validate()?;
        if !aspect.is_finite() || aspect <= 0.0 {
            return Err(ViewError::InvalidCamera);
        }
        let forward = self.forward();
        let right = self.right();
        let up = right.cross(forward).normalize();
        let position = self.position;
        let view = Mat4::from_cols(
            Vec4::new(right.x, up.x, -forward.x, 0.0),
            Vec4::new(right.y, up.y, -forward.y, 0.0),
            Vec4::new(right.z, up.z, -forward.z, 0.0),
            Vec4::new(
                -right.dot(position),
                -up.dot(position),
                forward.dot(position),
                1.0,
            ),
        );
        let f = (self.fov_y_degrees.to_radians() * 0.5).tan().recip();
        let range = self.near - self.far;
        // Right-handed zero-to-one depth range, as used by wgpu.
        let projection = Mat4::from_cols(
            Vec4::new(f / aspect, 0.0, 0.0, 0.0),
            Vec4::new(0.0, f, 0.0, 0.0),
            Vec4::new(0.0, 0.0, self.far / range, -1.0),
            Vec4::new(0.0, 0.0, self.near * self.far / range, 0.0),
        );
        Ok(projection * view)
    }
}
