use crate::{Berries, Camera, Sight, Filter, Gamepad, GpuInfo, Letters, Picture, ShaderId, Speaker, TextureId, gpu::Gpu, letters::SHEET};
use glam::Vec2;
use std::{collections::{HashMap, HashSet}, path::PathBuf, sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton as Mouse, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key as Meaning, KeyCode as Key, PhysicalKey},
    window::{Fullscreen, Icon, Theme, Window, WindowId},
};

/// How the game window starts.
#[derive(Clone, Debug)]
pub struct Config {
    pub title: String,
    pub width: u32,
    pub height: u32,
    /// Fills the whole screen but keeps the title bar. Then width and height are only used after.
    pub maximized: bool,
    /// The whole screen, without a title bar.
    pub full: bool,
    /// The player can not change how big the window is.
    pub fixed: bool,
    /// The small picture in the title bar and in the task bar.
    pub icon: Option<Picture>,
    /// A dark title bar.
    pub dark: bool,
    /// True keeps in step with the screen. False runs as fast as possible.
    pub vsync: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self { title: "Boltberry".into(), width: 1280, height: 720, maximized: false, full: false, fixed: false, icon: None, dark: false, vsync: true }
    }
}

/// A game. Fill in `start` and `update`; the engine does the rest.
pub trait Game {
    fn start(&mut self, engine: &mut Engine);
    /// Called once per frame. `dt` is the seconds since the last frame.
    fn update(&mut self, engine: &mut Engine, dt: f32);
    /// Called once before the window closes.
    fn end(&mut self, _: &mut Engine) {}
}

/// A key that went down, or that repeats because it is held.
#[derive(Clone, Debug)]
pub struct Press {
    pub key: Option<Key>,
    /// What stands on the key in this keyboard's language, as a small letter. So Ctrl+Z is always
    /// where it should be.
    pub letter: Option<char>,
    /// What it writes.
    pub text: String,
}

/// How long the last drawn frame took, in seconds.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameTimes {
    /// Start of one frame to the start of the next.
    pub total: f32,
    /// The game's own `update`.
    pub update: f32,
    /// Waiting for the graphics card or the screen.
    pub wait: f32,
    /// Sending sprites and draw calls.
    pub draw: f32,
}

/// Everything a game can touch. Pictures and berries are named by plain ids,
/// so a script can call these same functions later.
pub struct Engine {
    pub berries: Berries,
    pub letters: Letters,
    pub speaker: Speaker,
    pub gamepad: Gamepad,
    /// Particles, lights, screen effects and own shaders.
    pub eye: Sight,
    pub camera: Camera,
    /// The camera for kinds that are `fixed`.
    pub screen: Camera,
    pub background: [f64; 3],
    /// When true, the camera follows the window size (one unit = one pixel).
    pub auto_camera: bool,
    gpu: Gpu,
    window: Arc<Window>,
    keys: HashSet<Key>,
    pressed: HashSet<Key>,
    presses: Vec<Press>,
    dropped: Vec<PathBuf>,
    mouse: Vec2,
    buttons: HashSet<Mouse>,
    /// Where buttons went down and up in this frame.
    clicked: HashMap<Mouse, Vec2>,
    released: HashMap<Mouse, Vec2>,
    wheel: f32,
    times: FrameTimes,
    frames: u64,
    quit: bool,
    pointer_hidden: bool,
}

impl Engine {
    /// Shows a picture of a video in the place of an old picture.
    pub fn update_video(&mut self, id: TextureId, picture: &crate::VideoPicture) {
        self.gpu.update_video(id, picture);
    }

    /// Adds a picture made of red, green, blue, alpha bytes.
    pub fn add_texture(&mut self, width: u32, height: u32, rgba: &[u8], filter: Filter) -> TextureId {
        self.gpu.add_texture(width, height, rgba, filter)
    }

    /// Puts another picture in the place of an old one. Everything that uses it changes.
    pub fn replace_texture(&mut self, id: TextureId, width: u32, height: u32, rgba: &[u8], filter: Filter) {
        self.gpu.replace_texture(id, width, height, rgba, filter)
    }

    /// Paints over a part of a picture that was added with `Filter::Sharp`: its upper left pixel
    /// and its size. Much faster than a whole new picture.
    pub fn update_texture(&mut self, id: TextureId, at: [u32; 2], size: [u32; 2], rgba: &[u8]) {
        self.gpu.update_texture(id, at, size, rgba)
    }

    /// Puts the frames of an animation in the place of an old picture.
    pub fn replace_frames(&mut self, id: TextureId, picture: &Picture, filter: Filter) {
        self.gpu.replace_frames(id, picture, filter)
    }

    /// Adds an own shader. See [`crate::shaders`] for how it is written.
    pub fn add_shader(&mut self, source: &str) -> Result<ShaderId, String> {
        self.gpu.set_shader(None, source)
    }

    /// Changes a shader while everything goes on. If the new one has a mistake, the old one stays.
    pub fn replace_shader(&mut self, id: ShaderId, source: &str) -> Result<(), String> {
        self.gpu.set_shader(Some(id), source).map(|_| ())
    }

    /// True while this key is held down.
    pub fn key(&self, key: Key) -> bool {
        self.keys.contains(&key)
    }

    /// True only in the frame in which this key went down.
    pub fn key_pressed(&self, key: Key) -> bool {
        self.pressed.contains(&key)
    }

    /// All keys of this frame in the order they were pressed, for writing text.
    pub fn presses(&self) -> &[Press] {
        &self.presses
    }

    /// Files that were dropped into the window in this frame.
    pub fn dropped(&self) -> &[PathBuf] {
        &self.dropped
    }

    /// Where the mouse is: pixels from the top left corner of the window, y goes down.
    pub fn mouse(&self) -> Vec2 {
        self.mouse
    }

    /// True while this mouse button is held down.
    pub fn mouse_down(&self, button: Mouse) -> bool {
        self.buttons.contains(&button)
    }

    /// Where the mouse was when this button went down, only in the frame in which it did.
    /// In a fast movement that is not the same place as [`Engine::mouse`].
    pub fn mouse_pressed(&self, button: Mouse) -> Option<Vec2> {
        self.clicked.get(&button).copied()
    }

    /// Where the mouse was when this button was let go, only in the frame in which it was.
    pub fn mouse_released(&self, button: Mouse) -> Option<Vec2> {
        self.released.get(&button).copied()
    }

    /// How far the mouse wheel was turned in this frame. Up is more than 0.
    pub fn wheel(&self) -> f32 {
        self.wheel
    }

    /// How much bigger Windows is asked to show things. 1.25 means 125%.
    pub fn scale(&self) -> f32 {
        self.window.scale_factor() as f32
    }

    /// Window size in pixels.
    pub fn size(&self) -> Vec2 {
        let s = self.window.inner_size();
        Vec2::new(s.width as f32, s.height as f32)
    }

    pub fn set_title(&self, title: &str) {
        self.window.set_title(title);
    }

    /// Changes how the mouse looks over the window.
    pub fn set_pointer(&self, pointer: winit::window::CursorIcon) {
        self.window.set_cursor(pointer);
    }

    /// Shows or hides the mouse over the window.
    pub fn show_pointer(&mut self, shown: bool) {
        if self.pointer_hidden == shown {
            self.pointer_hidden = !shown;
            self.window.set_cursor_visible(shown);
        }
    }

    pub fn is_full(&self) -> bool {
        self.window.fullscreen().is_some()
    }

    /// The whole screen, or a window again.
    pub fn set_full(&mut self, full: bool) {
        if full != self.is_full() {
            self.window.set_fullscreen(full.then_some(Fullscreen::Borderless(None)));
        }
    }

    pub fn times(&self) -> FrameTimes {
        self.times
    }

    /// Frames really shown so far. Frames skipped because the window is hidden do not count.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    pub fn gpu_info(&self) -> &GpuInfo {
        &self.gpu.info
    }

    pub fn quit(&mut self) {
        self.quit = true;
    }
}

struct App<G> {
    config: Config,
    game: G,
    engine: Option<Engine>,
    last: Instant,
    error: Option<String>,
}

impl<G: Game> App<G> {
    fn frame(&mut self) {
        let Some(engine) = &mut self.engine else { return };
        let size = engine.window.inner_size();
        if size.width == 0 || size.height == 0 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            self.last = Instant::now();
            return;
        }
        let start = Instant::now();
        let total = (start - self.last).as_secs_f32();
        self.last = start;
        engine.times.total = total;

        engine.gamepad.look();
        // After a long stall, move the game a little instead of jumping far ahead.
        self.game.update(engine, total.min(0.1));
        engine.berries.tidy();
        engine.speaker.send();
        engine.pressed.clear();
        engine.presses.clear();
        engine.dropped.clear();
        engine.clicked.clear();
        engine.released.clear();
        engine.wheel = 0.0;
        let updated = Instant::now();
        let next = engine.gpu.begin();
        let ready = Instant::now();
        if let Some(frame) = next {
            if engine.auto_camera {
                engine.camera = Camera::flat(Vec2::ZERO, engine.size());
                engine.screen = engine.camera;
            }
            let sheet = engine.letters.texture();
            for p in engine.letters.painted.drain(..) {
                engine.gpu.update_texture(sheet, p.at, p.size, &p.rgba);
            }
            engine.gpu.draw(frame, engine.background, [&engine.camera, &engine.screen], &mut engine.berries.tables, &mut engine.eye);
            engine.letters.new_frame();
            engine.frames += 1;
        } else {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        engine.times.update = (updated - start).as_secs_f32();
        engine.times.wait = (ready - updated).as_secs_f32();
        engine.times.draw = ready.elapsed().as_secs_f32();
    }
}

impl<G: Game> ApplicationHandler for App<G> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.engine.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title(&self.config.title)
            .with_inner_size(PhysicalSize::new(self.config.width, self.config.height))
            .with_maximized(self.config.maximized)
            .with_resizable(!self.config.fixed)
            .with_fullscreen(self.config.full.then_some(Fullscreen::Borderless(None)))
            // A picture that can not be an icon is no reason to stop.
            .with_window_icon(self.config.icon.as_ref().and_then(|p| Icon::from_rgba(p.rgba.clone(), p.width, p.height).ok()))
            .with_theme(self.config.dark.then_some(Theme::Dark));
        let made = event_loop
            .create_window(attributes)
            .map_err(|e| e.to_string())
            .map(Arc::new)
            .and_then(|w| Ok((Gpu::new(w.clone(), self.config.vsync)?, w)));
        match made {
            Ok((mut gpu, window)) => {
                let sheet = gpu.add_sheet(SHEET);
                let mut engine = Engine {
                    berries: Berries::default(),
                    letters: Letters::new(sheet),
                    speaker: Speaker::default(),
                    gamepad: Gamepad::new(),
                    eye: Sight::default(),
                    camera: Camera::flat(Vec2::ZERO, Vec2::ONE),
                    screen: Camera::flat(Vec2::ZERO, Vec2::ONE),
                    background: [0.01, 0.01, 0.02],
                    auto_camera: true,
                    gpu,
                    window,
                    keys: HashSet::new(),
                    pressed: HashSet::new(),
                    presses: Vec::new(),
                    dropped: Vec::new(),
                    mouse: Vec2::ZERO,
                    buttons: HashSet::new(),
                    clicked: HashMap::new(),
                    released: HashMap::new(),
                    wheel: 0.0,
                    times: FrameTimes::default(),
                    frames: 0,
                    quit: false,
                    pointer_hidden: false,
                };
                self.game.start(&mut engine);
                self.engine = Some(engine);
                self.last = Instant::now();
            }
            Err(e) => {
                self.error = Some(e);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                if let Some(engine) = &mut self.engine {
                    self.game.end(engine);
                }
                event_loop.exit()
            }
            WindowEvent::DroppedFile(path) => {
                if let Some(engine) = &mut self.engine {
                    engine.dropped.push(path);
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(engine) = &mut self.engine {
                    engine.gpu.resize(size.width, size.height);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let (Some(engine), ElementState::Pressed) = (&mut self.engine, event.state) {
                    engine.presses.push(Press {
                        key: if let PhysicalKey::Code(key) = event.physical_key { Some(key) } else { None },
                        letter: match &event.logical_key {
                            Meaning::Character(c) => c.to_lowercase().chars().next(),
                            _ => None,
                        },
                        text: event.text.iter().flat_map(|t| t.chars()).filter(|c| !c.is_control()).collect(),
                    });
                }
                if let (Some(engine), PhysicalKey::Code(key)) = (&mut self.engine, event.physical_key) {
                    match event.state {
                        ElementState::Pressed => {
                            // Holding a key repeats it. Only the first one counts as pressed.
                            if engine.keys.insert(key) {
                                engine.pressed.insert(key);
                            }
                        }
                        ElementState::Released => {
                            engine.keys.remove(&key);
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(engine) = &mut self.engine {
                    engine.mouse = Vec2::new(position.x as f32, position.y as f32);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if let Some(engine) = &mut self.engine {
                    if state == ElementState::Pressed {
                        engine.buttons.insert(button);
                        engine.clicked.insert(button, engine.mouse);
                    } else {
                        engine.buttons.remove(&button);
                        engine.released.insert(button, engine.mouse);
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let Some(engine) = &mut self.engine {
                    engine.wheel += match delta {
                        MouseScrollDelta::LineDelta(_, lines) => lines,
                        // Touchpads count pixels.
                        MouseScrollDelta::PixelDelta(p) => p.y as f32 / 50.0,
                    };
                }
            }
            // Keys let go in another window are never reported, so forget them all.
            WindowEvent::Focused(false) => {
                if let Some(engine) = &mut self.engine {
                    engine.keys.clear();
                    engine.buttons.clear();
                }
            }
            WindowEvent::RedrawRequested => {
                self.frame();
                if self.engine.as_ref().is_some_and(|e| e.quit) {
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(engine) = &self.engine {
            engine.window.request_redraw();
        }
    }
}

/// Opens the window and runs the game until it is closed.
pub fn run(config: Config, game: impl Game) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App { config, game, engine: None, last: Instant::now(), error: None };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    app.error.map_or(Ok(()), Err)
}
