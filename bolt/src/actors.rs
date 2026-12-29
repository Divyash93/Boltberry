//! Berries with bones: a small character for every one of them.

use crate::files::Rig;
use boltberry::{ANGLE, Berries, KindId, Mesh, MeshPart, MeshVertex, Mix, TextureId, Vec2, View, X, Y};
use boltberry_bones::{Blend, Character, Triangles, Vertex};
use boltberry_script::{Picture, Program};
use std::sync::Arc;

/// A character file and its pictures on the graphics card.
#[derive(Clone)]
pub struct Puppet {
    pub rig: Arc<Rig>,
    pub textures: Vec<TextureId>,
}

/// The character of one berry.
#[derive(Clone)]
struct Actor {
    character: Character,
    /// The animation that plays again and again, and the one that plays once on top of it.
    looped: Option<usize>,
    once: Option<usize>,
    /// Its berry was there in this frame.
    seen: bool,
}

/// All berries of one kind with bones.
#[derive(Clone)]
pub struct Cast {
    pub kind: KindId,
    fixed: bool,
    /// How far the feet are below its place, if whoever is lower is in front.
    foot: Option<f32>,
    parallax: Vec2,
    puppet: Puppet,
    scale: Vec2,
    skin: Option<String>,
    /// Columns.
    flip: usize,
    animate: usize,
    busy: usize,
    looped: usize,
    once: usize,
    /// How many seconds it takes to get into those two.
    blends: [usize; 2],
    id: usize,
    /// For every animation in the script: its number in the file of this kind.
    names: Vec<Option<usize>>,
    /// What plays before the script says anything.
    first: Option<usize>,
    actors: Vec<Option<Actor>>,
    triangles: Triangles,
}

pub fn find(program: &Program, kinds: &[KindId], puppets: &[Puppet]) -> Vec<Cast> {
    let one = |(i, k): (usize, &boltberry_script::KindInfo)| {
        let Picture::Bones(place) = k.picture else { return None };
        let puppet = puppets[place].clone();
        let skeleton = &puppet.rig.skeleton;
        let column = |name: &str| k.columns.iter().position(|c| c.0 == name).expect("always there");
        let name = |a: &boltberry_script::Animation| if a.kind == i { skeleton.animation(&a.name) } else { None };
        let first = skeleton.animation("idle").or((skeleton.animation_names().len() > 0).then_some(0));
        Some(Cast {
            kind: kinds[i],
            fixed: k.fixed,
            foot: k.foot(),
            parallax: k.parallax.into(),
            scale: Vec2::from(k.size) / puppet.rig.size,
            skin: k.skin.clone(),
            flip: column("flip"),
            animate: column("animate"),
            busy: column("busy"),
            looped: column("bones loop"),
            once: column("bones once"),
            blends: ["blend loop", "blend once"].map(column),
            id: column("bones id"),
            names: program.animations.iter().map(name).collect(),
            first,
            actors: Vec::new(),
            triangles: Triangles::new(),
            puppet,
        })
    };
    program.kinds.iter().enumerate().filter_map(one).collect()
}

impl Cast {
    fn new_actor(&self, at: Vec2) -> Actor {
        let mut character = Character::new(self.puppet.rig.skeleton.clone());
        if let Some(skin) = &self.skin {
            character.set_skin(skin);
        }
        character.teleport(at);
        Actor { character, looped: None, once: None, seen: true }
    }

    /// The actor of a berry with this id, or a new one. Gives back its id, counted from 1.
    fn actor(&mut self, id: f32, at: Vec2) -> usize {
        if let Some(Some(actor)) = (id as usize).checked_sub(1).and_then(|i| self.actors.get_mut(i))
            && !actor.seen
        {
            actor.seen = true;
            return id as usize;
        }
        let new = Some(self.new_actor(at));
        match self.actors.iter().position(Option::is_none) {
            Some(free) => {
                self.actors[free] = new;
                free + 1
            }
            None => {
                self.actors.push(new);
                self.actors.len()
            }
        }
    }

    /// About how many bytes everybody needs.
    pub fn weight(&self) -> usize {
        self.actors.len() * self.puppet.rig.skeleton.bones().len() * 700
    }

    pub fn pages(&self) -> Vec<usize> {
        self.triangles.batches.iter().map(|b| b.page as usize).collect()
    }

    /// Moves everybody on by `dt` seconds and makes the triangles of those that can be seen.
    pub fn step(&mut self, berries: &mut Berries, dt: f32, views: [View; 2], more: &[(Vec2, f32)], same: bool) {
        let table = berries.table_mut(self.kind);
        let mut mesh = table.mesh.take().unwrap_or_default();
        // The same bytes under another name, so nothing is copied.
        self.triangles.vertices = bytemuck::allocation::cast_vec::<MeshVertex, Vertex>(std::mem::take(&mut mesh.vertices));
        self.triangles.indices = std::mem::take(&mut mesh.indices);
        self.triangles.clear();
        mesh.feet.clear();
        for actor in self.actors.iter_mut().flatten() {
            actor.seen = false;
        }
        let view = views[self.fixed as usize];
        // What sticks out of a berry, like a long sword, is still drawn.
        let far = self.puppet.rig.size.length() * self.scale.abs().max_element() * 1.5;
        for row in 0..table.len() {
            let at = Vec2::new(table.column(X)[row], table.column(Y)[row]);
            if !at.is_finite() {
                continue;
            }
            let flip = if table.column(self.flip)[row] > 0.0 { -1.0 } else { 1.0 };
            let scale = self.scale * Vec2::new(flip, 1.0);
            // The middle of the character is the middle of the berry.
            let foot = at - self.puppet.rig.middle * scale;
            let old = if same { row as f32 + 1.0 } else { table.column(self.id)[row] };
            let id = self.actor(old, foot);
            if id as f32 != old {
                table.column_mut(self.id)[row] = id as f32;
            }
            let wanted = |column: usize| (table.column(column)[row] as i32).try_into().ok().and_then(|i: usize| *self.names.get(i)?);
            let (looped, once): (Option<usize>, Option<usize>) = (wanted(self.looped).or(self.first), wanted(self.once));
            let blends = self.blends.map(|c| table.column(c)[row]).map(|s| if s.is_finite() { s.max(0.0) } else { 0.0 });
            let skeleton = self.puppet.rig.skeleton.clone();
            let name = |i: usize| skeleton.animation_names().nth(i).unwrap_or_default();
            let actor = self.actors[id - 1].as_mut().expect("just looked for");
            if actor.once.is_some() && actor.character.finished(0) {
                (actor.once, actor.looped) = (None, None);
            }
            if let Some(new) = once {
                table.column_mut(self.once)[row] = -1.0;
                if actor.once != Some(new) {
                    actor.once = Some(new);
                    actor.character.set_default_fade(blends[1]);
                    actor.character.play(name(new), false);
                }
            }
            if actor.once.is_none() && actor.looped != looped {
                actor.looped = looped;
                if let Some(new) = looped {
                    actor.character.set_default_fade(blends[0]);
                    actor.character.play(name(new), true);
                }
            }
            let busy = actor.once.is_some() as u8 as f32;
            if table.column(self.busy)[row] != busy {
                table.column_mut(self.busy)[row] = busy;
            }
            let speed = table.column(self.animate)[row];
            let c = &mut actor.character;
            c.color = table.looks()[row].color.map(|c| c as f32 / 255.0);
            c.set_scale(scale);
            c.set_position(foot);
            c.set_speed(if speed.is_finite() { speed } else { 1.0 });
            c.update(dt);

            let stretch = table.stretch(row);
            let away = (at - view.center * self.parallax).abs() - far * stretch.map_or(1.0, |s| s.most());
            // A turned camera sees farther to the sides.
            let out = away.x > view.width * if view.angle == 0.0 { 0.5 } else { 1.0 } || away.y > view.width;
            let most = far * stretch.map_or(1.0, |s| s.most());
            if out && !more.iter().any(|(eye, reach)| (at - *eye * self.parallax).length() < reach + most) {
                continue;
            }
            if let Some(foot) = self.foot {
                self.triangles.part();
                mesh.feet.push((at.y - foot * stretch.map_or(1.0, |s| s.scale.y.abs()), self.triangles.batches.len()));
            }
            let begin = self.triangles.vertices.len();
            c.draw(&mut self.triangles);
            let angle = table.column(ANGLE)[row];
            if let Some(s) = stretch {
                for v in &mut self.triangles.vertices[begin..] {
                    v.position = (at + s.put(Vec2::from(v.position) - at)).into();
                }
            }
            if angle != 0.0 {
                let turn = Vec2::from_angle(angle.to_radians());
                for v in &mut self.triangles.vertices[begin..] {
                    v.position = (at + turn.rotate(Vec2::from(v.position) - at)).into();
                }
            }
        }
        for actor in &mut self.actors {
            if actor.as_ref().is_some_and(|a| !a.seen) {
                *actor = None;
            }
        }
        while self.actors.last().is_some_and(Option::is_none) {
            self.actors.pop();
        }

        mesh.parts.clear();
        mesh.parts.extend(self.triangles.batches.iter().map(|b| MeshPart {
            texture: self.puppet.textures.get(b.page as usize).copied().unwrap_or_default(),
            mix: match b.blend {
                Blend::Normal => Mix::Normal,
                Blend::Additive => Mix::Add,
                Blend::Multiply => Mix::Multiply,
                Blend::Screen => Mix::Screen,
            },
            dark: b.dark,
            first: b.first_index,
            count: b.index_count,
        }));
        mesh.vertices = bytemuck::allocation::cast_vec::<Vertex, MeshVertex>(std::mem::take(&mut self.triangles.vertices));
        mesh.indices = std::mem::take(&mut self.triangles.indices);
        table.mesh = Some::<Mesh>(mesh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::{Album, Files, Loaded};
    use crate::pack::Pack;
    use crate::world::{Pictures, World};
    use std::path::{Path, PathBuf};

    struct Folder(PathBuf);

    impl Folder {
        /// With the showcase character of the bones library in a folder of its own.
        fn new(name: &str, script: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("boltberry-bones-{name}-{}", std::process::id()));
            std::fs::create_dir_all(folder.join("hero")).unwrap();
            let rigs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bones/tests/data/rigs");
            for file in ["showcase.json", "showcase.atlas", "showcase.png"] {
                std::fs::copy(rigs.join(file), folder.join("hero").join(file)).unwrap();
            }
            std::fs::write(folder.join("game.berry"), script).unwrap();
            Self(folder)
        }

        fn load(&self) -> Result<Loaded, String> {
            let mut files = Files::read(&self.0)?;
            files.load(&mut Album::default()).map_err(|e| e.message)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn world(loaded: Loaded, berries: &mut Berries) -> World {
        let puppets = loaded.rigs.iter().map(|r| Puppet { rig: r.clone(), textures: vec![TextureId::default()] }).collect();
        let mut world = World::new(loaded.program, berries, &Pictures { puppets, ..Default::default() }, 1);
        world.point(Vec2::new(960.0, 640.0), Vec2::ZERO, 0.0);
        world
    }

    fn value(world: &World, berries: &Berries, name: &str) -> Vec<f32> {
        let column = world.program().kinds[0].columns.iter().position(|c| c.0 == name).unwrap();
        berries.table(world.kinds()[0]).column(column).to_vec()
    }

    const SCRIPT: &str = "game\n  start\n    make Hero at -100, 50\n    make Hero at 100, 50\n    make Hero at 90000, 0\n\
        berry Hero\n  bones \"hero/showcase.json\"\n  size 200\n  t = 0\n  every frame\n    animate \"walk\"\n    t += 1\n    if t == 3 and x < 0\n      animate \"jump\" once\n    if t == 200\n      remove me\n";

    #[test]
    fn each_character_that_stands_has_its_own_parts() {
        let folder = Folder::new("stand", &SCRIPT.replace("  size 200\n", "  size 200\n  stands 10\n"));
        let mut berries = Berries::default();
        let mut world = world(folder.load().unwrap(), &mut berries);
        world.step(&mut berries, 1.0 / 60.0);
        let mesh = berries.table(world.kinds()[0]).mesh.as_ref().unwrap();
        assert_eq!(mesh.feet.iter().map(|f| f.0).collect::<Vec<_>>(), [40.0; 2]);
        assert!(mesh.feet[0].1 == 0 && mesh.feet[1].1 * 2 == mesh.parts.len(), "{:?} {}", mesh.feet, mesh.parts.len());
    }

    #[test]
    fn characters_move_and_only_those_on_the_screen_are_drawn() {
        let folder = Folder::new("move", SCRIPT);
        let loaded = folder.load().unwrap();
        let mut berries = Berries::default();
        let mut world = world(loaded, &mut berries);
        let step = |world: &mut World, berries: &mut Berries| {
            world.step(berries, 1.0 / 60.0);
            berries.tidy();
            assert!(world.problem.is_none());
        };
        step(&mut world, &mut berries);
        let kind = world.kinds()[0];
        let mesh = berries.table(kind).mesh.clone().unwrap();
        assert!(!mesh.parts.is_empty() && mesh.indices.iter().all(|i| (*i as usize) < mesh.vertices.len()));
        assert_eq!(mesh.parts.iter().map(|p| p.count).sum::<u32>() as usize, mesh.indices.len());
        let far = mesh.vertices.iter().map(|v| (Vec2::from(v.place).abs() - Vec2::new(100.0, 50.0)).max_element()).fold(0.0, f32::max);
        assert!((60.0..160.0).contains(&far), "about 100 around the middle of both: {far}");
        assert_eq!(value(&world, &berries, "busy"), [0.0; 3]);
        assert_eq!(value(&world, &berries, "bones id"), [1.0, 2.0, 3.0]);
        for _ in 0..5 {
            step(&mut world, &mut berries);
        }
        assert_eq!(value(&world, &berries, "busy"), [1.0, 0.0, 0.0]);
        let later = berries.table(kind).mesh.clone().unwrap();
        assert_ne!(mesh.vertices, later.vertices);
        for _ in 0..180 {
            step(&mut world, &mut berries);
        }
        assert_eq!(value(&world, &berries, "busy"), [0.0; 3], "the jump is over");
        for _ in 0..30 {
            step(&mut world, &mut berries);
        }
        assert!(berries.table(kind).is_empty() && berries.table(kind).mesh.as_ref().unwrap().parts.is_empty());
    }

    #[test]
    fn animations_blend_as_long_as_the_script_says() {
        // The places of all points, some frames after it changed from one to the other.
        let play = |name: &str, more: &str, how: &str| {
            let script = format!("game\n  start\n    make Hero\nberry Hero\n  bones \"hero/showcase.json\"\n  size 200\n{more}  t = 0\n  every frame\n    t += 1\n    if t < 20\n      animate \"idle\"\n    else\n      animate \"run\"{how}\n");
            let folder = Folder::new(name, &script);
            let mut berries = Berries::default();
            let mut world = world(folder.load().unwrap(), &mut berries);
            let mut seen = Vec::new();
            for _ in 0..90 {
                world.step(&mut berries, 1.0 / 60.0);
                seen.push(berries.table(world.kinds()[0]).mesh.as_ref().unwrap().vertices.iter().map(|v| Vec2::from(v.place)).collect::<Vec<_>>());
            }
            seen
        };
        let (cut, usual, long) = (play("cut", "", " in 0"), play("usual", "", ""), play("long", "", " in 0.8"));
        let far = |a: &[Vec<Vec2>], b: &[Vec<Vec2>], frame: usize| a[frame].iter().zip(&b[frame]).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
        assert!(far(&usual, &cut, 24) > 1.0, "without a word it is soft too");
        assert!(far(&usual, &cut, 38) < far(&long, &cut, 38) * 0.5, "a long one is still on its way");
        assert!(far(&long, &cut, 80) < 1.0, "in the end all are the same: {}", far(&long, &cut, 80));
        // The setting counts for all, and the line for itself.
        let set = play("set", "  blend 0.8\n", "");
        assert_eq!(set[38], long[38]);
        assert_eq!(play("both", "  blend 0.8\n", " in 0")[24], cut[24]);
    }

    #[test]
    fn mistakes_name_what_there_is() {
        let with = |script: &str| Folder::new(&format!("wrong{}", script.len()), script).load().err().unwrap();
        let e = with(&SCRIPT.replace("\"walk\"", "\"wlak\""));
        assert!(e.contains("wlak") && e.contains("run, walk"), "{e}");
        let e = with(&SCRIPT.replace("  size 200\n", "  skin \"nothing here\"\n"));
        assert!(e.contains("nothing here"), "{e}");
        let e = with(&SCRIPT.replace("showcase.json", "gone.json"));
        assert!(e.contains("gone.json"), "{e}");
    }

    #[test]
    fn a_finished_game_has_all_parts_of_a_character() {
        let folder = Folder::new("pack", SCRIPT);
        let (pack, _) = Pack::collect(&folder.0).unwrap();
        let mut names: Vec<_> = pack.media.keys().map(|p| p.to_string_lossy().replace('\\', "/")).collect();
        names.sort();
        assert_eq!(names, ["hero/showcase.atlas", "hero/showcase.json", "hero/showcase.png"]);
        let mut files = Files::new(Path::new(""), &pack.scripts);
        let mut album = Album::packed(pack.media);
        assert_eq!(files.load(&mut album).map_err(|e| e.message).unwrap().rigs.len(), 1);
    }
}
