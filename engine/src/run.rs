use crate::{Berries, Camera, Sight, Filter, Gamepad, GpuInfo, Letters, Picture, ShaderId, Speaker, TextureId, gpu::Gpu, letters::SHEET, pace::Pace};
use crate::{Place, SideView, side::Wish};
#[cfg(not(target_arch = "wasm32"))]
use crate::side::Side;
use glam::Vec2;
use std::{collections::{HashMap, HashSet}, path::PathBuf, sync::Arc};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton as Mouse, MouseScrollDelta, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key as Meaning, KeyCode as Key, PhysicalKey},
    window::{Fullscreen, Window, WindowId},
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
    /// Called once before the window closes. In a browser also when the player goes to another page:
    /// one may come back to this one, so then it can be called more than once.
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

/// A place of the window that belongs to fingers, like a button on the screen of a phone. In pixels.
#[derive(Clone, Copy, Debug)]
pub struct Zone {
    pub middle: Vec2,
    pub half: Vec2,
    pub round: bool,
}

impl Zone {
    pub fn has(&self, at: Vec2) -> bool {
        let far = (at - self.middle).abs() / self.half.max(Vec2::ONE);
        if self.round { far.length_squared() <= 1.0 } else { far.max_element() <= 1.0 }
    }
}

/// A finger, or the mouse with its left button, that went down in a [`Zone`].
#[derive(Clone, Copy, Debug)]
pub struct Finger {
    pub id: u64,
    /// Where it went down, and where it is now.
    pub began: Vec2,
    pub at: Vec2,
    /// It is gone after this frame.
    pub up: bool,
}

/// The mouse among the fingers.
const MOUSE: u64 = u64::MAX;

/// Everything a game can touch. Pictures and berries are named by plain ids,
/// so a script can call these same functions later.
pub struct Engine {
    /// At most so many pictures in each second. None is as many as the screen can show.
    pub most: Option<f32>,
    rest: f32,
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
    /// Here fingers and the left mouse button are in [`Engine::fingers`], and not the mouse of the game. It is
    /// empty again after each frame, so a game says it every time.
    pub zones: Vec<Zone>,
    zones_now: Vec<Zone>,
    fingers: Vec<Finger>,
    touches: bool,
    /// What the second window shows. It is empty again after each picture, and then the mouse does
    /// nothing over that window, and it keeps its last picture.
    pub side_views: Vec<SideView>,
    /// More cameras. Empty again after each picture.
    pub insets: Vec<crate::Inset>,
    /// The camera of the window does not see these kinds. Empty again after each picture.
    pub hidden: Vec<crate::KindId>,
    /// The same for the last picture.
    side_now: Vec<SideView>,
    #[cfg(not(target_arch = "wasm32"))]
    sides: Vec<Side>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    side_wishes: Vec<Wish>,
    side_ended: Vec<(u32, String)>,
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

    /// Adds a picture that one more camera draws, see [`Engine::insets`].
    pub fn add_inset(&mut self) -> TextureId {
        self.gpu.add_inset()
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

    /// All fingers that went down in one of the [`Engine::zones`].
    pub fn fingers(&self) -> &[Finger] {
        &self.fingers
    }

    /// True if the player uses a touch screen.
    pub fn touches(&self) -> bool {
        self.touches
    }

    /// True if this finger belongs to a zone.
    fn finger(&mut self, id: u64, at: Vec2, begins: bool, up: bool) -> bool {
        if begins && self.zones_now.iter().any(|z| z.has(at)) {
            self.fingers.retain(|f| f.id != id);
            self.fingers.push(Finger { id, began: at, at, up: false });
            return true;
        }
        let Some(finger) = self.fingers.iter_mut().find(|f| f.id == id && !f.up) else { return false };
        (finger.at, finger.up) = (at, up);
        true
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
        // The title of the page.
        #[cfg(target_arch = "wasm32")]
        crate::page::set_title(title);
    }

    /// Changes how the mouse looks over the window.
    pub fn set_pointer(&self, pointer: winit::window::CursorIcon) {
        self.window.set_cursor(pointer);
        #[cfg(not(target_arch = "wasm32"))]
        for side in &self.sides {
            side.window.set_cursor(pointer);
        }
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

    /// Nothing moves right now: the next picture may come so many seconds later. A key or the mouse
    /// ends that at once. It counts for one picture, so say it again in each.
    pub fn rest(&mut self, seconds: f32) {
        self.rest = seconds;
    }

    /// Is this the window that gets the keys?
    pub fn is_in_front(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.sides.iter().any(|s| s.window.has_focus()) {
            return true;
        }
        self.window.has_focus()
    }

    /// Opens one more window soon, if there is none with this number. Without a place it comes on another
    /// screen, if there is one. Not in a browser. What it shows is in [`Engine::side_views`].
    pub fn open_side(&mut self, id: u32, title: &str, place: Option<Place>, size: [i32; 2]) {
        if self.side_size(id).is_none() && self.side_wishes.iter().all(|w| w.id != id) {
            self.side_wishes.push(Wish { id, title: title.into(), place, size });
        }
    }

    pub fn close_side(&mut self, id: u32) {
        self.side_wishes.retain(|w| w.id != id);
        self.side_now.retain(|v| v.id != id);
        self.side_views.retain(|v| v.id != id);
        #[cfg(not(target_arch = "wasm32"))]
        self.sides.retain(|s| s.id != id);
    }

    /// How big this window is, in pixels. None if it is not open.
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
    pub fn side_size(&self, id: u32) -> Option<Vec2> {
        #[cfg(not(target_arch = "wasm32"))]
        return self.sides.iter().find(|s| s.id == id).map(|s| Vec2::new(s.window.inner_size().width as f32, s.window.inner_size().height as f32));
        #[cfg(target_arch = "wasm32")]
        None
    }

    /// Where this window is, to open it there again.
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
    pub fn side_place(&self, id: u32) -> Option<Place> {
        #[cfg(not(target_arch = "wasm32"))]
        return self.sides.iter().find(|s| s.id == id)?.place();
        #[cfg(target_arch = "wasm32")]
        None
    }

    /// Moves this window: its left upper corner on all screens together.
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
    pub fn move_side(&self, id: u32, to: Vec2) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(side) = self.sides.iter().find(|s| s.id == id) {
            side.window.set_outer_position(winit::dpi::PhysicalPosition::new(to.x as i32, to.y as i32));
        }
    }

    /// Where a place of the first window is on all screens together.
    pub fn on_screens(&self, at: Vec2) -> Option<Vec2> {
        self.window.inner_position().ok().map(|p| Vec2::new(p.x as f32, p.y as f32) + at)
    }

    /// A window that the user closed, with an empty text, or one that could not be opened, and why.
    /// Tells each of them once.
    pub fn side_ended(&mut self) -> Option<(u32, String)> {
        self.side_ended.pop()
    }

    /// Where the mouse is, if it is here in this window. None if that window does not listen now.
    #[cfg(not(target_arch = "wasm32"))]
    fn place_of(&self, window: WindowId, at: Vec2) -> Option<Vec2> {
        // All windows that listen, and where their corners are for the game.
        let all = || std::iter::once((&self.window, Vec2::ZERO)).chain(self.side_now.iter().filter_map(|v| {
            Some((&self.sides.iter().find(|s| s.id == v.id)?.window, v.from))
        }));
        let (this, from) = all().find(|w| w.0.id() == window)?;
        let inside = |at: Vec2, w: &Window| {
            let size = w.inner_size();
            at.cmpge(Vec2::ZERO).all() && at.cmplt(Vec2::new(size.width as f32, size.height as f32)).all()
        };
        if !self.side_now.iter().any(|v| v.crosses) || inside(at, this) {
            return Some(from + at);
        }
        // Windows sends the mouse to the window where the button went down, wherever it is now.
        let corner = |w: &Window| w.inner_position().ok().map(|p| Vec2::new(p.x as f32, p.y as f32));
        let on_screens = corner(this)? + at;
        let there = all().filter(|w| w.0.id() != window).find_map(|(w, from)| {
            let at = on_screens - corner(w)?;
            inside(at, w).then_some(from + at)
        });
        Some(there.unwrap_or(from + at))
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

    /// Ends the game after this frame. In a browser the last picture stays on the page.
    pub fn quit(&mut self) {
        self.quit = true;
    }

    fn mouse_button(&mut self, button: Mouse, state: ElementState) {
        let down = state == ElementState::Pressed;
        if button == Mouse::Left && self.finger(MOUSE, self.mouse, down, !down) {
            return;
        }
        if state == ElementState::Pressed {
            self.buttons.insert(button);
            self.clicked.insert(button, self.mouse);
        } else {
            self.buttons.remove(&button);
            self.released.insert(button, self.mouse);
        }
    }
}

struct App<G> {
    config: Config,
    game: G,
    engine: Option<Engine>,
    last: Instant,
    pace: Pace,
    error: Option<String>,
    /// The finger that is the mouse now.
    finger: Option<u64>,
    #[cfg(target_arch = "wasm32")]
    coming: Option<Coming>,
}

/// A browser gives access to the graphics card some time later, and the page goes on until then.
#[cfg(target_arch = "wasm32")]
struct Coming {
    window: Arc<Window>,
    gpu: std::rc::Rc<std::cell::RefCell<Option<Result<Gpu, String>>>>,
}

impl<G: Game> App<G> {
    fn frame(&mut self) {
        let Some(engine) = &mut self.engine else { return };
        let size = engine.window.inner_size();
        if size.width == 0 || size.height == 0 {
            #[cfg(not(target_arch = "wasm32"))]
            std::thread::sleep(std::time::Duration::from_millis(10));
            self.last = Instant::now();
            return;
        }
        // Not earlier, because a new size makes the canvas empty until something is drawn.
        #[cfg(target_arch = "wasm32")]
        if engine.gpu.size() != [size.width, size.height] {
            engine.gpu.resize(size.width, size.height);
        }
        let start = Instant::now();
        let total = (start - self.last).as_secs_f32();
        self.last = start;
        engine.times.total = total;

        engine.gamepad.look();
        // After a long stall, move the game a little instead of jumping far ahead.
        self.game.update(engine, total.min(0.1));
        self.pace.drawn(start, engine.most, std::mem::take(&mut engine.rest));
        engine.berries.tidy();
        engine.speaker.send();
        engine.pressed.clear();
        engine.presses.clear();
        engine.dropped.clear();
        engine.clicked.clear();
        engine.released.clear();
        engine.wheel = 0.0;
        engine.fingers.retain(|f| !f.up);
        engine.zones_now = std::mem::take(&mut engine.zones);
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
            engine.gpu.whole.clear();
            for view in &engine.side_views {
                engine.gpu.whole.extend(&view.kinds);
            }
            for inset in std::mem::take(&mut engine.insets) {
                engine.gpu.draw_inset(engine.background, &inset, &mut engine.berries.tables, &mut engine.eye);
            }
            let unseen = std::mem::take(&mut engine.hidden);
            let unseen = crate::inset::hide(&mut engine.berries.tables, |i, _| unseen.iter().any(|k| k.0 as usize == i));
            engine.gpu.draw(frame, engine.background, [&engine.camera, &engine.screen], &mut engine.berries.tables, &mut engine.eye);
            crate::inset::show(&mut engine.berries.tables, unseen);
            #[cfg(not(target_arch = "wasm32"))]
            for view in &engine.side_views {
                let Some(side) = engine.sides.iter().find(|s| s.id == view.id && s.window.inner_size().width > 0) else { continue };
                engine.gpu.draw_glass(&side.glass, engine.background, view, &engine.berries.tables);
            }
            engine.letters.new_frame();
            engine.frames += 1;
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        engine.side_now = std::mem::take(&mut engine.side_views);
        engine.times.update = (updated - start).as_secs_f32();
        engine.times.wait = (ready - updated).as_secs_f32();
        engine.times.draw = ready.elapsed().as_secs_f32();
    }

    fn begin(&mut self, mut gpu: Gpu, window: Arc<Window>) {
        let sheet = gpu.add_sheet(SHEET);
        let mut engine = Engine {
            most: None,
            rest: 0.0,
            berries: Berries::default(),
            letters: Letters::new(sheet),
            speaker: Speaker::default(),
            gamepad: Gamepad::new(),
            eye: Sight::default(),
            camera: Camera::flat(Vec2::ZERO, Vec2::ONE),
            screen: Camera::flat(Vec2::ZERO, Vec2::ONE),
            background: [0.01, 0.01, 0.02],
            auto_camera: true,
            zones: Vec::new(),
            zones_now: Vec::new(),
            fingers: Vec::new(),
            #[cfg(target_arch = "wasm32")]
            touches: crate::page::touches(),
            #[cfg(not(target_arch = "wasm32"))]
            touches: false,
            side_views: Vec::new(),
            insets: Vec::new(),
            hidden: Vec::new(),
            side_now: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            sides: Vec::new(),
            side_wishes: Vec::new(),
            side_ended: Vec::new(),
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
        #[cfg(not(target_arch = "wasm32"))]
        let speed = engine.window.current_monitor().and_then(|m| m.refresh_rate_millihertz()).map_or(60.0, |r| r as f32 / 1000.0);
        #[cfg(target_arch = "wasm32")]
        let speed = 60.0;
        self.pace = Pace::new(self.config.vsync.then_some(speed), Instant::now());
        self.engine = Some(engine);
        self.last = Instant::now();
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl<G: Game> App<G> {
    /// Opens the window and starts the game.
    fn open(&mut self, event_loop: &ActiveEventLoop) {
        use winit::{dpi::PhysicalSize, window::{Icon, Theme}};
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
            .and_then(|w| Ok((pollster::block_on(Gpu::new(w.clone(), self.config.vsync))?, w)));
        match made {
            Ok((gpu, window)) => self.begin(gpu, window),
            Err(e) => {
                self.error = Some(e);
                event_loop.exit();
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl<G: Game> App<G> {
    /// Takes the canvas of the page and asks for the graphics card.
    fn ask(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        use winit::platform::web::WindowAttributesExtWebSys;
        // The page says how big it is, so nothing of the settings is needed.
        let attributes = Window::default_attributes().with_title(&self.config.title).with_canvas(Some(crate::page::canvas()?));
        let window = Arc::new(event_loop.create_window(attributes).map_err(|e| e.to_string())?);
        let gpu = std::rc::Rc::default();
        self.coming = Some(Coming { window: window.clone(), gpu: std::rc::Rc::clone(&gpu) });
        let vsync = self.config.vsync;
        wasm_bindgen_futures::spawn_local(async move {
            let new = Gpu::new(window.clone(), vsync).await;
            *gpu.borrow_mut() = Some(new);
            window.request_redraw();
        });
        Ok(())
    }

    /// Starts the game when everything is there.
    fn start_if_ready(&mut self, event_loop: &ActiveEventLoop) {
        let Some(coming) = &self.coming else { return };
        let size = coming.window.inner_size();
        // The browser tells the size a little later. A game may ask for it when it starts.
        if size.width == 0 || size.height == 0 {
            return;
        }
        let Some(gpu) = coming.gpu.take() else { return };
        let window = coming.window.clone();
        self.coming = None;
        match gpu {
            Ok(mut gpu) => {
                gpu.resize(size.width, size.height);
                self.begin(gpu, window);
            }
            Err(e) => {
                self.error = Some(e);
                event_loop.exit();
            }
        }
    }
}

impl<G: Game> ApplicationHandler for App<G> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.engine.is_some() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.open(event_loop);
        #[cfg(target_arch = "wasm32")]
        if self.coming.is_none() && let Err(e) = self.ask(event_loop) {
            self.error = Some(e);
            event_loop.exit();
        }
    }

    /// The player goes to another page. The browser may keep this one, or throw it away without a word.
    #[cfg(target_arch = "wasm32")]
    fn suspended(&mut self, _: &ActiveEventLoop) {
        if let Some(engine) = &mut self.engine {
            self.game.end(engine);
        }
    }

    /// The page is closed, or the game ended.
    #[cfg(target_arch = "wasm32")]
    fn exiting(&mut self, _: &ActiveEventLoop) {
        if let Some(e) = self.error.take() {
            crate::page::stopped(&e);
        }
        if let Some(mut engine) = self.engine.take().filter(|e| !e.quit) {
            self.game.end(&mut engine);
        }
    }

    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if !matches!(event, WindowEvent::RedrawRequested) {
            self.pace.happened(Instant::now());
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(engine) = &mut self.engine
            && id != engine.window.id()
        {
            let Some(side) = engine.sides.iter_mut().find(|s| s.window.id() == id) else { return };
            match event {
                WindowEvent::CloseRequested => {
                    let id = side.id;
                    engine.close_side(id);
                    engine.side_ended.push((id, String::new()));
                    return;
                }
                WindowEvent::Resized(size) => return engine.gpu.resize_glass(&mut side.glass, size.width, size.height),
                // It is drawn together with the first window.
                WindowEvent::RedrawRequested => return,
                WindowEvent::MouseInput { state: ElementState::Pressed, .. } | WindowEvent::MouseWheel { .. } | WindowEvent::Touch(_)
                    if engine.side_now.is_empty() => return,
                _ => {}
            }
        }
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
            // In a browser this is done right before drawing.
            WindowEvent::Resized(size) if cfg!(not(target_arch = "wasm32")) => {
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
                    let at = Vec2::new(position.x as f32, position.y as f32);
                    #[cfg(not(target_arch = "wasm32"))]
                    let Some(at) = engine.place_of(id, at) else { return };
                    engine.mouse = at;
                    engine.finger(MOUSE, engine.mouse, false, false);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if let Some(engine) = &mut self.engine {
                    engine.mouse_button(button, state);
                }
            }
            // A finger that belongs to a zone stays with it. Of the others, the first one is the mouse with its
            // left button, and the rest do nothing.
            WindowEvent::Touch(touch) => {
                let Some(engine) = &mut self.engine else { return };
                engine.touches = true;
                let at = Vec2::new(touch.location.x as f32, touch.location.y as f32);
                #[cfg(not(target_arch = "wasm32"))]
                let Some(at) = engine.place_of(id, at) else { return };
                let up = matches!(touch.phase, TouchPhase::Ended | TouchPhase::Cancelled);
                if engine.finger(touch.id, at, touch.phase == TouchPhase::Started, up) {
                    return;
                }
                let begins = touch.phase == TouchPhase::Started && self.finger.is_none();
                if !begins && self.finger != Some(touch.id) {
                    return;
                }
                engine.mouse = at;
                match touch.phase {
                    TouchPhase::Started => {
                        self.finger = Some(touch.id);
                        engine.mouse_button(Mouse::Left, ElementState::Pressed);
                    }
                    TouchPhase::Moved => {}
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        self.finger = None;
                        engine.mouse_button(Mouse::Left, ElementState::Released);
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
                self.finger = None;
                if let Some(engine) = &mut self.engine {
                    engine.keys.clear();
                    engine.buttons.clear();
                    engine.fingers.iter_mut().for_each(|f| f.up = true);
                }
            }
            WindowEvent::RedrawRequested => {
                #[cfg(target_arch = "wasm32")]
                self.start_if_ready(event_loop);
                // A browser asks for a picture whenever its screen shows one.
                if !cfg!(target_arch = "wasm32") || self.pace.wait(Instant::now()).is_none() {
                    self.frame();
                }
                if self.engine.as_ref().is_some_and(|e| e.quit) {
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(engine) = &mut self.engine {
            for wish in std::mem::take(&mut engine.side_wishes) {
                let icon = self.config.icon.as_ref().and_then(|p| winit::window::Icon::from_rgba(p.rgba.clone(), p.width, p.height).ok());
                match Side::open(event_loop, &engine.window, &engine.gpu, &wish, icon) {
                    Ok(side) => engine.sides.push(side),
                    Err(e) => engine.side_ended.push((wish.id, e)),
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(until) = self.pace.wait(Instant::now()) {
            return event_loop.set_control_flow(ControlFlow::WaitUntil(until));
        } else {
            event_loop.set_control_flow(ControlFlow::Poll);
        }
        if let Some(engine) = &self.engine {
            engine.window.request_redraw();
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(coming) = self.coming.as_ref().filter(|c| c.gpu.borrow().is_some()) {
            coming.window.request_redraw();
        }
    }
}

/// Opens the window and runs the game until it is closed.
#[cfg(not(target_arch = "wasm32"))]
pub fn run(config: Config, game: impl Game) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App { config, game, engine: None, last: Instant::now(), pace: Pace::new(None, Instant::now()), error: None, finger: None };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    app.error.map_or(Ok(()), Err)
}

/// Runs the game in the canvas with the id "game" of the page. This comes back at once, and the game
/// goes on by itself. What goes wrong later is written to the console, and the page gets the event
/// "boltberry-error" with the text in `detail`.
#[cfg(target_arch = "wasm32")]
pub fn run(config: Config, game: impl Game + 'static) -> Result<(), String> {
    use winit::platform::web::EventLoopExtWebSys;
    std::panic::set_hook(Box::new(|e| crate::page::stopped(&e.to_string())));
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    // The browser says when it is time for the next picture.
    event_loop.set_control_flow(ControlFlow::Wait);
    event_loop.spawn_app(App { config, game, engine: None, last: Instant::now(), pace: Pace::new(None, Instant::now()), error: None, finger: None, coming: None });
    Ok(())
}
