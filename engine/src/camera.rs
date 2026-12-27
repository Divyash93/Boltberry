use glam::{Mat4, Vec2, Vec3};

/// Turns world positions into screen positions.
///
/// 2D games use [`Camera::flat`]. A 3D game would use [`Camera::perspective`];
/// the renderer only ever sees the final matrix, so it does not care which.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub matrix: Mat4,
    /// Where it stands. Far layers go along with it, see [`crate::Far`]. At 0 they are at their place.
    pub middle: Vec2,
}

impl Camera {
    /// Farthest z (in either direction) a flat camera can see.
    pub const FLAT_DEPTH: f32 = 1000.0;

    /// A 2D camera. One unit is one pixel when `view_size` is the window size.
    /// `center` is the middle of the screen, y points up, and a higher z is in front.
    pub fn flat(center: Vec2, view_size: Vec2) -> Self {
        Self::turned(center, view_size, 0.0)
    }

    /// A 2D camera that is turned to the left by this many degrees. The world seems to turn right.
    pub fn turned(center: Vec2, view_size: Vec2, angle: f32) -> Self {
        let half = view_size.max(Vec2::ONE) * 0.5;
        let d = Self::FLAT_DEPTH;
        // Depth 0 is nearest: z = +d maps to 0 and z = -d maps to 1.
        let matrix = Mat4::from_scale(Vec3::new(1.0 / half.x, 1.0 / half.y, -0.5 / d))
            * Mat4::from_rotation_z(-angle.to_radians())
            * Mat4::from_translation(Vec3::new(-center.x, -center.y, -d));
        Self { matrix, middle: center }
    }

    /// A 3D camera at `eye` looking at `target`.
    pub fn perspective(eye: Vec3, target: Vec3, fov_y: f32, aspect: f32) -> Self {
        let (near, far) = (0.1, 10_000.0);
        let forward = (target - eye).normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let up = right.cross(forward);
        let view = Mat4::from_cols(
            glam::Vec4::new(right.x, up.x, -forward.x, 0.0),
            glam::Vec4::new(right.y, up.y, -forward.y, 0.0),
            glam::Vec4::new(right.z, up.z, -forward.z, 0.0),
            glam::Vec4::new(-right.dot(eye), -up.dot(eye), forward.dot(eye), 1.0),
        );
        let f = 1.0 / (fov_y * 0.5).tan();
        let r = far / (near - far);
        let proj = Mat4::from_cols(
            glam::Vec4::new(f / aspect, 0.0, 0.0, 0.0),
            glam::Vec4::new(0.0, f, 0.0, 0.0),
            glam::Vec4::new(0.0, 0.0, r, -1.0),
            glam::Vec4::new(0.0, 0.0, r * near, 0.0),
        );
        Self { matrix: proj * view, middle: eye.truncate() }
    }

    /// The lower left and upper right corner of what a flat camera shows. More, if it is turned.
    pub fn shows(&self) -> [Vec2; 2] {
        let back = self.matrix.inverse();
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| back.project_point3(Vec3::new(x, y, 0.5)).truncate());
        [corners.into_iter().reduce(Vec2::min).unwrap(), corners.into_iter().reduce(Vec2::max).unwrap()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) {
        assert!((a - b).length() < 1e-4, "{a} is not {b}");
    }

    #[test]
    fn flat_maps_corners_and_depth() {
        let c = Camera::flat(Vec2::new(100.0, 50.0), Vec2::new(200.0, 100.0));
        close(c.matrix.project_point3(Vec3::new(100.0, 50.0, 1000.0)), Vec3::ZERO);
        close(c.matrix.project_point3(Vec3::new(200.0, 100.0, 0.0)), Vec3::new(1.0, 1.0, 0.5));
        close(c.matrix.project_point3(Vec3::new(0.0, 0.0, -1000.0)), Vec3::new(-1.0, -1.0, 1.0));
    }

    #[test]
    fn a_turned_camera_turns_the_world_the_other_way() {
        let c = Camera::turned(Vec2::new(100.0, 50.0), Vec2::new(200.0, 100.0), 90.0);
        // What is above the middle is now on the right.
        close(c.matrix.project_point3(Vec3::new(100.0, 100.0, 0.0)), Vec3::new(0.5, 0.0, 0.5));
        let [low, high] = c.shows();
        assert!(low.distance(Vec2::new(50.0, -50.0)) < 0.01 && high.distance(Vec2::new(150.0, 150.0)) < 0.01, "{low} {high}");
    }

    #[test]
    fn perspective_puts_target_in_middle_and_near_things_in_front() {
        let c = Camera::perspective(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, 1.0, 1.5);
        let mid = c.matrix.project_point3(Vec3::ZERO);
        close(Vec3::new(mid.x, mid.y, 0.0), Vec3::ZERO);
        let near = c.matrix.project_point3(Vec3::new(0.0, 0.0, 5.0));
        assert!(near.z < mid.z && near.z > 0.0 && mid.z < 1.0);
        assert!(c.matrix.project_point3(Vec3::X).x > 0.0);
        assert!(c.matrix.project_point3(Vec3::Y).y > 0.0);
    }
}
