//! Orbit camera. Forza uses a left-handed system with Y up.

use forzacreator_formats::glam::{Mat4, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, PI};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Turns around the model
    Inspect,
    /// Looks around and moves with the keys
    Walk,
    /// Stays in its place and only looks around
    Fixed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Camera {
    pub mode: Mode,
    /// Turns on over the top, as with a ball under the hand
    pub trackball: bool,
    /// Turns around the point under the pointer
    pub around_pointer: bool,
    pub zoom_to_pointer: bool,
    /// Keeps turning a little after letting go
    pub inertia: bool,
    /// Nearest and farthest visible distance in meters, otherwise chosen by the size of the model
    pub clip: Option<[f32; 2]>,
    /// Smallest and largest distance to the target in meters
    pub limits: Option<[f32; 2]>,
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
            mode: Mode::Inspect,
            trackball: false,
            around_pointer: false,
            zoom_to_pointer: false,
            inertia: false,
            clip: None,
            limits: None,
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
        let right = self.top().cross(forward).normalize_or(Vec3::X);
        (right, forward.cross(right))
    }
    /// The side that is up; turned over the top, the model stands on its head.
    fn top(&self) -> Vec3 {
        if self.pitch.cos() < 0.0 { Vec3::NEG_Y } else { Vec3::Y }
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
        let view = Mat4::look_at_lh(self.eye(), self.target, self.top());
        if self.orthographic {
            let h = self.view_height() / 2.0;
            return Mat4::orthographic_lh(-h * aspect, h * aspect, -h, h, -reach, reach) * view;
        }
        let mut near = (self.distance - self.radius * 2.0).max(reach / 5_000.0);
        let mut reach = reach;
        if self.mode != Mode::Inspect {
            near = reach / 5_000.0;
        }
        if let Some([first, last]) = self.clip {
            (near, reach) = (first.max(0.001), last);
        }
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
        if self.trackball && self.mode == Mode::Inspect {
            self.yaw += if self.pitch.cos() < 0.0 { -delta.x } else { delta.x };
            self.pitch = (self.pitch + delta.y + PI).rem_euclid(PI * 2.0) - PI;
            // Exactly from above there is no up.
            if self.pitch.cos().abs() < 1e-3 {
                self.pitch += 2e-3;
            }
            return;
        }
        self.yaw += delta.x;
        self.pitch = (self.pitch + delta.y).clamp(-FRAC_PI_2 + 0.01, FRAC_PI_2 - 0.01);
    }

    /// Turns so that `point` stays where it is on the screen.
    pub fn orbit_around(&mut self, delta: Vec2, point: Vec3) {
        let offset = self.target - point;
        let (right, up) = self.axes();
        let kept = [right, up, self.backward()].map(|a| offset.dot(a));
        self.orbit(delta);
        let (right, up) = self.axes();
        self.target = point + right * kept[0] + up * kept[1] + self.backward() * kept[2];
    }

    /// Turns the head: the eye stays, the target moves.
    pub fn look(&mut self, delta: Vec2) {
        let eye = self.eye();
        self.orbit(Vec2::new(delta.x, delta.y) * 0.5);
        self.target = eye - self.backward() * self.distance;
    }

    /// Steps to the right, up and forward in meters.
    pub fn walk(&mut self, step: Vec3) {
        let (right, _) = self.axes();
        let backward = self.backward();
        let ahead = Vec3::new(-backward.x, 0.0, -backward.z).normalize_or(Vec3::Z);
        self.target += right * step.x + Vec3::Y * step.y + ahead * step.z;
    }

    /// Zooms and keeps the point under the pointer; see [`Self::ray`] for `point`.
    pub fn zoom_at(&mut self, amount: f32, point: Vec2, aspect: f32) {
        let height = self.view_height();
        self.zoom(amount);
        let (right, up) = self.axes();
        let shift = (height - self.view_height()) / 2.0;
        self.target += (right * point.x * aspect + up * point.y) * shift;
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
        if self.mode != Mode::Inspect {
            self.field_of_view = (self.field_of_view * factor).clamp(10.0, 120.0);
            return;
        }
        let [low, high] = self.limits.unwrap_or([self.radius * 0.01, self.radius * 40.0]);
        self.distance = (self.distance * factor).clamp(low, high.max(low));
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
    fn points_and_the_eye_stay_where_they_should() {
        let screen = |c: &Camera, p: Vec3| c.view_projection(1.5).project_point3(p).truncate();
        let point = Vec3::new(0.6, 0.4, -0.3);
        let mut camera = Camera::default();
        let before = screen(&camera, point);
        camera.orbit_around(Vec2::new(40.0, 20.0), point);
        assert!(screen(&camera, point).distance(before) < 1e-3);
        // The point of the target plane under the pointer
        let pointer = Vec2::new(0.4, -0.2);
        let (origin, direction) = camera.ray(pointer, 1.5);
        let under = origin + direction * ((camera.target - origin).dot(camera.backward()) / direction.dot(camera.backward()));
        camera.zoom_at(0.5, pointer, 1.5);
        assert!(screen(&camera, under).distance(pointer) < 1e-3);
        let eye = camera.eye();
        camera.look(Vec2::new(30.0, -10.0));
        assert!(camera.eye().distance(eye) < 1e-4);
        // Over the top nothing jumps.
        camera = Camera { trackball: true, pitch: 1.5, ..Default::default() };
        for _ in 0..200 {
            camera.orbit(Vec2::new(0.0, 5.0));
            assert!(camera.view_projection(1.5).is_finite());
        }
        assert!(camera.pitch.abs() <= PI);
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
