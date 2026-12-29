//! Boltberry: a small, very fast 2D engine core.
//!
//! How it stays fast:
//! * Every value has its own list, so moving things only touches the memory it needs.
//! * Only lists that changed are sent to the graphics card: 8 bytes for a berry that
//!   moves, nothing for one that stands still.
//! * All berries of one kind sit together in one table, and each table is one draw call.
//! * Touch checks and physics only look at berries that are near each other.
//!
//! How it stays ready for 3D: positions are x, y, z, the camera is a normal 4x4 matrix,
//! and there is a depth buffer. 2D is a flat camera looking at that 3D space.

mod aseprite;
mod berries;
mod camera;
mod inset;
pub mod cores;
mod effects;
mod eye;
mod form;
mod gamepad;
mod crowd;
mod gpu;
mod letters;
mod lights;
mod mesh;
mod moment;
mod music;
mod near;
mod pace;
#[cfg(target_arch = "wasm32")]
mod page;
mod physics;
mod pivot;
mod picture;
mod rays;
mod run;
mod screen;
pub mod shaders;
mod stick;
mod stretch;
mod relief;
mod shadows;
mod side;
mod trails;
mod water;
mod sound;
mod sprites;
mod touch;
mod video;

pub use aseprite::{Aseprite, Tag, is_aseprite};
pub use berries::{ANGLE, Berries, Berry, Far, Kind, KindId, OWN, Stand, Table, X, Y, Z};
pub use camera::Camera;
pub use inset::Inset;
pub use effects::{Burst, Effect, Effects};
pub use eye::{Relief, Shade, Sight};
pub use gamepad::{Gamepad, Pad};
pub use glam::{Mat4, Vec2, Vec3};
pub use gpu::{Blend, Filter, GpuInfo, TextureId};
pub use letters::{Align, Font, FontFile, Letters, View, Writing};
pub use lights::{Light, Lights, Sun};
pub use mesh::{Mesh, MeshPart, MeshVertex, Mix};
pub use moment::Moment;
pub use music::Song;
pub use form::CORNERS;
pub use physics::{Body, Moves, Shape, Tie};
pub use picture::{Frames, Picture};
pub use rays::Rays;
pub use run::{Config, Engine, Finger, FrameTimes, Game, Press, Zone, run};
pub use screen::{Middle, Screen};
pub use shaders::ShaderId;
pub use shadows::Blocks;
pub use side::{Place, SideView};
pub use trails::{Trail, Trails};
pub use water::{RIPPLES, Ripple};
pub use sound::{Sounding, Clip, SOUNDS, SoundId, Speaker};
pub use sprites::Look;
pub use stick::{Heir, Spot};
pub use stretch::{Stretch, Stretches};
pub use video::VideoPicture;
pub use winit::event::MouseButton as Mouse;
pub use winit::keyboard::KeyCode as Key;
pub use winit::window::CursorIcon as Pointer;
