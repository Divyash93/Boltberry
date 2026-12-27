//! Bone animation for Boltberry. It plays, makes and saves characters in the file form of Osteon 2D (Spine 4.2 JSON).
//!
//! `Skeleton` holds what never changes. It is loaded once and shared. A `Character` is one of many that use it.
//!
//! ```
//! use boltberry_bones::{Character, Project, Row, Ease, Local, Skeleton, Triangles};
//! use std::sync::Arc;
//!
//! // Made here. A finished one comes from `Skeleton::load("hero.json")`.
//! let mut project = Project::new();
//! let arm = Local { y: 20.0, ..Local::default() };
//! project.add_bone("arm", "root", &arm, 30.0)?;
//! project.add_picture("arm", "sleeve", glam::vec2(30.0, 8.0), &Local { x: 15.0, ..Local::default() })?;
//! project.add_animation("wave")?;
//! project.set_key("wave", Row::Rotate("arm"), 0.0, &[0.0], Ease::SMOOTH)?;
//! project.set_key("wave", Row::Rotate("arm"), 0.5, &[90.0], Ease::SMOOTH)?;
//! let skeleton: Arc<Skeleton> = Arc::new(project.build(None)?);
//!
//! let mut hero = Character::new(skeleton);
//! hero.play("wave", true);
//! let mut triangles = Triangles::new();
//! // Every frame:
//! hero.update(1.0 / 60.0);
//! triangles.clear();
//! hero.draw(&mut triangles);
//! let sword_goes_here = hero.bone_position("arm");
//! # assert!(sword_goes_here.is_some() && triangles.batches.len() == 1);
//! # Ok::<(), String>(())
//! ```

mod anim;
mod atlas;
mod character;
mod data;
mod draw;
mod edit;
#[cfg(test)]
mod golden;
mod keys;
mod machine;
mod order;
mod player;
mod pose;
mod read;
mod world;

pub use atlas::Atlas;
pub use character::{BoxKind, Character, Event};
pub use data::{Blend, Bone, EventInfo, Inherit, Local, Page, Skeleton, Slot};
pub use draw::{Batch, Triangles, Vertex};
pub use edit::{Project, Row};
pub use keys::Ease;
pub use machine::{StateMachine, StateRunner};
