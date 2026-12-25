//! Orbit camera. Forza uses a left-handed system with Y up.

use forzacreator_formats::glam::{Mat4, Vec2, Vec3};
use std::f32::consts::FRAC_PI_2;

#[derive(Debug, Clone, PartialEq)]
pub struct Camera {
    pub target: Vec3,
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    /// Degrees
    pub field_of_view: f32,
    pub orthographic: bool,
    pub zoom_speed: f32,
    pub rotation_speed: f32,
    pub pan_speed: f32,
    /// Radius of what is shown; sets zoom limits and clip planes.
    radius: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            distance: 6.0,
            yaw: 0.65,
            pitch: 0.17,
            field_of_view: 45.0,
            orthographic: false,
            zoom_speed: 1.0,
            rotation_speed: 1.0,
            pan_speed: 1.0,
            radius: 2.0,
        }
    }
}

impl Camera {
    /// From the target to the eye.
    pub fn backward(&self) -> Vec3 {
        Vec3::new(self.yaw.sin() * self.pitch.cos(), self.pitch.sin(), self.yaw.cos() * self.pitch.cos())
    }
    /// Right and up direction of the picture.
    pub fn axes(&self) -> (Vec3, Vec3) {
        let forward = -self.backward();
        let right = Vec3::Y.cross(forward).normalize_or(Vec3::X);
        (right, forward.cross(right))
    }
    pub fn eye(&self) -> Vec3 {
        self.target + self.backward() * self.distance
    }
    fn half_angle(&self) -> f32 {
        self.field_of_view.to_radians() / 2.0
    }
    /// Height of the visible area at the target.
    fn view_height(&self) -> f32 {
        2.0 * self.distance * self.half_angle().tan()
    }

    /// How far the view reaches from the eye.
    pub fn reach(&self) -> f32 {
        // The grid reaches 10 m in every direction.
        self.distance + (self.radius * 4.0).max(30.0)
    }

    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        let reach = self.reach();
        let view = Mat4::look_at_lh(self.eye(), self.target, Vec3::Y);
        if self.orthographic {
            let h = self.view_height() / 2.0;
            return Mat4::orthographic_lh(-h * aspect, h * aspect, -h, h, -reach, reach) * view;
        }
        let near = (self.distance - self.radius * 2.0).max(reach / 5_000.0);
        Mat4::perspective_lh(self.half_angle() * 2.0, aspect, near, reach.max(near * 2.0)) * view
    }

    pub fn frame(&mut self, (min, max): (Vec3, Vec3), aspect: f32) {
        self.target = (min + max) / 2.0;
        self.radius = ((max - min).length() / 2.0).max(0.001);
        let half = self.half_angle();
        let half = half.min((half.tan() * aspect).atan());
        self.distance = self.radius / half.sin() * 0.95;
    }

    pub fn orbit(&mut self, delta: Vec2) {
        let delta = delta * 0.008 * self.rotation_speed;
        self.yaw += delta.x;
        self.pitch = (self.pitch + delta.y).clamp(-FRAC_PI_2 + 0.01, FRAC_PI_2 - 0.01);
    }

    /// Looks at the target from a direction, as the sides of the view cube do.
    pub fn look_from(&mut self, direction: Vec3) {
        self.pitch = direction.y.clamp(-1.0, 1.0).asin().clamp(-FRAC_PI_2 + 0.01, FRAC_PI_2 - 0.01);
        if direction.x != 0.0 || direction.z != 0.0 {
            self.yaw = direction.x.atan2(direction.z);
        }
    }

    /// `delta` in units of the view height, so the model stays under the pointer.
    pub fn pan(&mut self, delta: Vec2) {
        let (right, up) = self.axes();
        self.target += (up * delta.y - right * delta.x) * self.view_height() * self.pan_speed;
    }

    pub fn zoom(&mut self, amount: f32) {
        let factor = (-amount * self.zoom_speed).exp();
        self.distance = (self.distance * factor).clamp(self.radius * 0.01, self.radius * 40.0);
    }

    /// Ray through a point of the view, from (-1,-1) at the bottom left to (1,1).
    pub fn ray(&self, point: Vec2, aspect: f32) -> (Vec3, Vec3) {
        let inverse = self.view_projection(aspect).inverse();
        let near = inverse.project_point3(point.extend(0.0));
        let far = inverse.project_point3(point.extend(1.0));
        (near, (far - near).normalize_or(Vec3::Z))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rays_hit_the_target_in_both_projections() {
        for orthographic in [false, true] {
            let mut camera = Camera { orthographic, ..Default::default() };
            camera.frame((Vec3::new(1.0, 0.0, 2.0), Vec3::new(3.0, 1.0, 6.0)), 1.5);
            let (origin, direction) = camera.ray(Vec2::ZERO, 1.5);
            let nearest = origin + direction * (camera.target - origin).dot(direction);
            assert!(nearest.distance(camera.target) < 1e-2, "{nearest} {}", camera.target);
            // A point to the right of the target appears on the right.
            let (right, up) = camera.axes();
            let p = camera.view_projection(1.5).project_point3(camera.target + right * 0.1 + up * 0.1);
            assert!(p.x > 0.0 && p.y > 0.0, "{p}");
        }
    }

    #[test]
    fn view_cube_directions() {
        let mut camera = Camera::default();
        for direction in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
            camera.look_from(direction);
            assert!(camera.backward().dot(direction) > 0.99);
        }
    }
}
