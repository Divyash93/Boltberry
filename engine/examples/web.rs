//! A small game for the browser that uses a bit of everything. It also runs in a window.
//!
//!   cargo run --release -p boltberry --example web
//!
//! For the browser it is built like this. Then the folder needs a page with a `<canvas id="game">`.
//!
//!   cargo build --release -p boltberry --example web --target wasm32-unknown-unknown
//!   wasm-bindgen --target no-modules --out-dir <folder> target/wasm32-unknown-unknown/release/examples/web.wasm
//!
//! Move the berry with the arrow keys, the mouse or a finger. Space shows the next page, P holds
//! everything still.

use boltberry::*;

/// Everything moves by itself: a wave through the picture.
const WAVE: &str = "fn pixel(in: Pixel) -> vec4<f32> {
    let c = picture(in.uv + vec2(sin(in.time * 3.0 + in.uv.y * 9.0) * 0.06, 0.0));
    return vec4(mix(c.rgb, rainbow(in.uv.x), in.own.x), c.a * in.color.a);
}";
/// For the whole screen: a bit less light at the left.
const SCREEN: &str = "fn pixel(in: Pixel) -> vec4<f32> { return vec4(picture(in.uv).rgb * (0.6 + 0.4 * in.screen.x), 1.0); }";

const PAGES: [&str; 5] = ["Colours, text and an own shader", "Lamps, shadows, relief and sparks", "Water, trail and who stands in front", "Bones and video", "Glow, blur and a shader for the screen"];

struct Web {
    page: usize,
    time: f32,
    still: bool,
    kinds: Vec<KindId>,
    ripples: Vec<Ripple>,
    /// White, a ball, a wall, and where every pixel of the wall looks to.
    pictures: [TextureId; 4],
    shaders: Vec<ShaderId>,
    letters: Option<KindId>,
    player: Option<Berry>,
}

fn picture(size: u32, color: impl Fn(f32, f32) -> [u8; 4]) -> Vec<u8> {
    let at = |i: u32| (i as f32 + 0.5) / size as f32 * 2.0 - 1.0;
    (0..size * size).flat_map(|i| color(at(i % size), at(i / size))).collect()
}

fn kind(texture: TextureId, blend: Blend, layer: f32, size: f32, color: [u8; 4]) -> Kind {
    let look = Look { color, ..Look::new(Vec2::splat(size)) };
    Kind { texture, blend, layer, look, reach: size * 0.5, half: None, fields: vec![0.0; 3], visible: true, fixed: false }
}

impl Web {
    /// A new kind for this page.
    fn add(&mut self, engine: &mut Engine, kind: Kind, places: &[(f32, f32)]) -> KindId {
        let id = engine.berries.add_kind(kind);
        for (x, y) in places {
            engine.berries.add(id, *x, *y);
        }
        self.kinds.push(id);
        id
    }

    fn open(&mut self, engine: &mut Engine) {
        for id in self.kinds.drain(..) {
            let table = engine.berries.table_mut(id);
            table.clear();
            table.mesh = None;
        }
        self.ripples.clear();
        engine.eye.lights = Lights::default();
        engine.eye.screen = Screen::default();
        engine.eye.shaded.clear();
        engine.eye.trails.clear();
        engine.eye.effects.clear();
        let [white, ball, bricks, bumps] = self.pictures;
        let shade = |kind, shader| Shade { kind, shader, own: [None; 4], corners: [0.0; 4], relief: None, water: None };
        match self.page {
            0 => {
                // Three colours that must be exactly these, one see-through, and one in front by its z.
                for (x, blend, color) in [(-300.0, Blend::Soft, [230, 60, 20, 255]), (-180.0, Blend::Cutout, [20, 130, 200, 255]), (-60.0, Blend::Soft, [255, 255, 255, 128])] {
                    self.add(engine, kind(white, blend, 0.0, 100.0, color), &[(x, 0.0)]);
                }
                self.add(engine, kind(ball, Blend::Cutout, 1.0, 60.0, [255, 210, 60, 255]), &[(-180.0, 50.0), (-120.0, 50.0)]);
                let wave = self.add(engine, kind(ball, Blend::Soft, 0.0, 120.0, [255; 4]), &[(100.0, 0.0)]);
                engine.berries.table_mut(wave).column_mut(OWN)[0] = 0.5;
                engine.eye.shaded.push(Shade { own: [Some(OWN), None, None, None], ..shade(wave, Some(self.shaders[0])) });
                let frame = self.add(engine, kind(bricks, Blend::Soft, 0.0, 120.0, [255; 4]), &[(260.0, 0.0)]);
                engine.eye.shaded.push(Shade { corners: [16.0, 16.0, 30.0, 30.0], ..shade(frame, None) });
            }
            1 => {
                let wall = self.add(engine, kind(bricks, Blend::Soft, -1.0, 600.0, [255; 4]), &[(0.0, 0.0)]);
                engine.eye.shaded.push(Shade { relief: Some(Relief { texture: bumps, strong: 1.5 }), ..shade(wall, None) });
                self.add(engine, kind(white, Blend::Cutout, 0.0, 60.0, [40, 160, 90, 255]), &[(-150.0, 0.0), (150.0, 40.0)]);
                engine.eye.lights.everywhere = [0.1, 0.1, 0.15];
            }
            2 => {
                self.add(engine, kind(white, Blend::Cutout, -2.0, 90.0, [200, 80, 60, 255]), &[(-200.0, 60.0), (0.0, 90.0), (200.0, 40.0)]);
                for (from_above, x) in [(false, -170.0), (true, 170.0)] {
                    let water = self.add(engine, kind(white, Blend::Soft, 1.0, 300.0, [30, 90, 160, 110]), &[(x, -130.0)]);
                    for (column, value) in [(OWN, 6.0), (OWN + 1, 0.6), (OWN + 2, 20.0)] {
                        engine.berries.table_mut(water).column_mut(column)[0] = value;
                    }
                    engine.eye.shaded.push(Shade { own: [Some(OWN), Some(OWN + 1), Some(OWN + 2), None], water: Some(from_above), ..shade(water, None) });
                }
                self.ripples = vec![Ripple { x: 170.0, y: -100.0, age: 0.4, high: 12.0 }];
                for (color, places) in [([90, 200, 90, 255], [(-60.0, 200.0), (-20.0, 170.0)]), ([90, 120, 220, 255], [(-40.0, 185.0), (0.0, 155.0)])] {
                    let stands = self.add(engine, kind(ball, Blend::Soft, 0.0, 70.0, color), &places);
                    engine.berries.table_mut(stands).stands = Some(Stand::Below(35.0));
                }
            }
            3 => {
                let bones = self.add(engine, kind(white, Blend::Soft, 0.0, 1.0, [255; 4]), &[(0.0, 0.0)]);
                let corner = |x: f32, y: f32, color| MeshVertex { place: [x, y], uv: [x.signum() * 0.5 + 0.5, y.signum() * -0.5 + 0.5], color };
                let mut mesh = Mesh::default();
                for (i, mix) in [Mix::Normal, Mix::Add, Mix::Multiply, Mix::Screen].into_iter().enumerate() {
                    let (x, first) = (-300.0 + i as f32 * 90.0, mesh.vertices.len() as u32);
                    mesh.vertices.extend([(-40.0, -40.0), (40.0, -40.0), (40.0, 40.0), (-40.0, 60.0)].map(|(a, b)| {
                        let c = corner(a, b, [250, 140, 40, 200]);
                        MeshVertex { place: [a + x, b], ..c }
                    }));
                    let indices = [0, 1, 2, 0, 2, 3].map(|n| n + first);
                    mesh.parts.push(MeshPart { texture: ball, mix, dark: [0; 3], first: mesh.indices.len() as u32, count: 6 });
                    mesh.indices.extend(indices);
                }
                engine.berries.table_mut(bones).mesh = Some(mesh);
                let film = engine.add_texture(1, 1, &[255; 4], Filter::Smooth);
                // 5 x 3 pixels of the same colour: odd sizes are the hard ones.
                let colors = [[1.0, 0.0, 1.0, -0.5], [1.0, -0.2, -0.2, 0.2], [1.0, 1.0, 0.0, -0.5]];
                engine.update_video(film, &VideoPicture { width: 5, height: 3, bright: &[128; 15], tint: &[180, 100].repeat(6), colors });
                self.add(engine, kind(film, Blend::Soft, 0.0, 120.0, [255; 4]), &[(220.0, 0.0)]);
            }
            _ => {
                self.add(engine, kind(ball, Blend::Soft, 0.0, 100.0, [255, 250, 200, 255]), &[(-150.0, 0.0), (0.0, 60.0)]);
                self.add(engine, kind(bricks, Blend::Soft, 0.0, 180.0, [255; 4]), &[(220.0, 0.0)]);
                let blur = Middle { size: 0.3, softness: 0.5, roundness: 0.5, middle: [0.0; 2] };
                engine.eye.screen = Screen { glow: 1.2, glow_size: 0.8, vignette: 0.7, saturation: 0.4, sharpen: 0.3, blur: 6.0, blur_shape: blur, shader: Some((self.shaders[1], [0.0; 4])), ..Default::default() };
            }
        }
        let player = self.add(engine, kind(ball, Blend::Soft, 5.0, 40.0, [190, 255, 60, 255]), &[]);
        self.player = Some(engine.berries.add(player, 0.0, -100.0));
        engine.eye.effects.set(vec![Effect {
            life: [0.5, 1.0],
            speed: [40.0, 160.0],
            direction: 90.0,
            spread: 60.0,
            size: [10.0, 2.0],
            color: [[255, 200, 80, 255], [255, 60, 20, 0]],
            gravity: 200.0,
            slow: 0.5,
            spin: 0.0,
            texture: None,
            glow: true,
            layer: 0.0,
            fixed: false,
        }]);
    }
}

impl Game for Web {
    fn start(&mut self, engine: &mut Engine) {
        // The screen colour 40, 50, 60 as amounts of light.
        engine.background = [0.021219, 0.031896, 0.045186];
        let white = engine.add_texture(1, 1, &[255; 4], Filter::Sharp);
        let round = picture(64, |x, y| {
            let far = (x * x + y * y).sqrt();
            let light = (255.0 - (x + 0.4).hypot(y + 0.4) * 90.0) as u8;
            [light, light, light, ((1.0 - far) * 32.0 * 255.0).clamp(0.0, 255.0) as u8]
        });
        let ball = engine.add_texture(64, 64, &round, Filter::Smooth);
        let wall = picture(64, |x, y| {
            let (row, side) = ((y * 4.0).floor(), y * 4.0);
            let edge = (side - side.floor()).min((x * 2.0 + row * 0.5).rem_euclid(1.0) * 2.0) < 0.15;
            if edge { [90, 85, 80, 255] } else { [170, 100, 70, 255] }
        });
        let bricks = engine.add_texture(64, 64, &wall, Filter::Smooth);
        let relief = Picture { width: 64, height: 64, rgba: wall }.relief(1, 1);
        let bumps = engine.add_texture(64, 64, &relief.rgba, Filter::Smooth);
        self.pictures = [white, ball, bricks, bumps];
        self.shaders = [WAVE, SCREEN].map(|s| engine.add_shader(s).expect("the shader is fine")).to_vec();
        let letters = Kind { fixed: true, ..kind(engine.letters.texture(), Blend::Soft, 9.0, 1.0, [255; 4]) };
        self.letters = Some(engine.berries.add_kind(letters));
        self.open(engine);
    }

    fn update(&mut self, engine: &mut Engine, dt: f32) {
        if engine.key_pressed(Key::Space) {
            self.page = (self.page + 1) % PAGES.len();
            self.time = 0.0;
            self.open(engine);
        }
        if engine.key_pressed(Key::KeyP) {
            // The same moment every time, to compare pictures.
            (self.still, self.time) = (!self.still, 1.0);
        }
        if engine.key_pressed(Key::KeyQ) {
            engine.quit();
        }
        let dt = if self.still { 0.0 } else { dt };
        self.time += dt;

        let (size, mouse) = (engine.size(), engine.mouse());
        let way = |a, b| engine.key(b) as u8 as f32 - engine.key(a) as u8 as f32;
        let step = Vec2::new(way(Key::ArrowLeft, Key::ArrowRight), way(Key::ArrowDown, Key::ArrowUp)) * 300.0 * dt;
        let held = engine.mouse_down(Mouse::Left) || engine.mouse_pressed(Mouse::Left).is_some();
        let player = self.player.expect("was added");
        let table = engine.berries.table_mut(player.kind());
        let mut at = Vec2::new(table.column(X)[0], table.column(Y)[0]) + step;
        if held {
            at = Vec2::new(mouse.x - size.x * 0.5, size.y * 0.5 - mouse.y);
        }
        if step != Vec2::ZERO || held {
            table.column_mut(X)[0] = at.x;
            table.column_mut(Y)[0] = at.y;
        }

        engine.eye.time = self.time;
        engine.eye.size = size.into();
        engine.eye.ripples.clone_from(&self.ripples);
        if self.page == 1 {
            let lights = &mut engine.eye.lights;
            lights.shining = [vec![Light { at, reach: 350.0, color: [1.4, 1.2, 0.9], beam: Light::AROUND }, Light { at: Vec2::new(-250.0, 150.0), reach: 250.0, color: [0.3, 0.5, 1.5], beam: Light::AROUND }], vec![]];
            lights.blocks.clear();
            for x in [(-150.0, 0.0), (150.0, 40.0)] {
                lights.blocks.add([(-30.0, -30.0), (30.0, -30.0), (30.0, 30.0), (-30.0, 30.0)].map(|(a, b)| Vec2::new(x.0 + a, x.1 + b)), 1.0);
            }
            if !self.still {
                engine.eye.effects.burst(0, Burst { at: Vec2::new(0.0, 150.0), count: 3, direction: None, color: None, over: dt });
            }
            engine.eye.effects.step(dt);
        }
        if self.page == 2 {
            engine.eye.trails.step(dt);
            engine.eye.trails.follow(player, at, Trail { seconds: 0.8, width: 24.0, color: [190, 255, 60, 200], layer: 4.0 });
            engine.eye.trails.finish();
        }

        let info = format!("{}, {} x {}, {:.0} pictures a second", engine.gpu_info().backend, size.x, size.y, 1.0 / engine.times().total.max(0.001));
        let sheet = engine.berries.table_mut(self.letters.expect("was added"));
        sheet.clear();
        let view = View { center: Vec2::ZERO, width: size.x, window: size, angle: 0.0 };
        for (text, y, height) in [(PAGES[self.page], size.y * 0.5 - 40.0, 28.0), (if self.still { "" } else { &info }, 30.0 - size.y * 0.5, 16.0)] {
            engine.letters.write(sheet, view, Writing { text, place: Vec2::new(0.0, y), angle: 0.0, size: height, color: [255; 4], align: Align::Center, font: Font::Bold, room: false });
        }
    }

    fn end(&mut self, engine: &mut Engine) {
        engine.set_title("Goodbye");
    }
}

fn main() {
    let game = Web { page: 0, time: 0.0, still: false, kinds: vec![], ripples: vec![], pictures: Default::default(), shaders: vec![], letters: None, player: None };
    if let Err(e) = run(Config { title: "Boltberry in the browser".into(), ..Default::default() }, game) {
        eprintln!("{e}");
    }
}
