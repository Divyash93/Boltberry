//! The held game: a bar to go back in time, and the script next to the game to change it.

use super::why_part::Why;
use super::*;

/// How high the bar at the top is.
pub(super) const HIGH: f32 = 38.0;
pub(super) const OLD_WAY: Color = [150, 152, 148, 190];

/// What is open while a game is held.
pub(super) struct Held {
    /// What [`Play::made`] said when the tables of the editor were made.
    made: u32,
    pub script: bool,
    /// The bar is being dragged.
    pub drags: bool,
    /// The keys write into the script. Otherwise the arrow keys move the time.
    pub writes: bool,
    pub why: Why,
    /// The line of the answer that the mouse is over.
    pub why_over: Option<usize>,
}

impl Default for Held {
    fn default() -> Self {
        Self { made: 0, script: true, drags: false, writes: false, why: Why::default(), why_over: None }
    }
}

impl Editor {
    /// Takes away what is drawn over the game.
    pub(super) fn clear_held(&mut self, engine: &mut Engine) {
        if let Some(tables) = self.tables.as_ref().filter(|_| self.held.made == self.play.made) {
            tables.clear(&mut engine.berries);
        }
        (self.held.drags, self.held.writes) = (false, false);
        self.held.why = Why::closed_or_not(self.held.why.open);
    }

    /// Where the script of a held game is.
    pub(super) fn script_side(&self) -> Rect {
        let size = self.ui.size;
        let wide = if self.held.script { (size.x * 0.36).clamp(300.0, 560.0) } else { 0.0 };
        Rect::new(size.x - wide, HIGH, wide, size.y - HIGH)
    }

    /// Where the picture of the held game is. It gets smaller, so the script hides nothing of it.
    pub(super) fn game_place(&self) -> Rect {
        let size = self.ui.size;
        if !self.held.script {
            return Rect::new(0.0, 0.0, size.x, size.y);
        }
        let room = Rect::new(0.0, HIGH, self.script_side().at.x, size.y - HIGH).shrink(10.0);
        let size = size * (room.size / size).min_element();
        Rect { at: room.middle() - size * 0.5, size }
    }

    /// How the window shows the world, or with 1 what is fixed on the screen.
    pub(super) fn held_eye(&self, view: usize) -> Eye {
        let (place, s) = (self.game_place(), self.ui.scale);
        let window = self.ui.size * s;
        let view = self.play.world.as_ref().unwrap().views(window)[view];
        let zoom = place.size.x * s / view.width;
        let off = (place.middle() * s - window * 0.5) * Vec2::new(1.0, -1.0);
        let way = Vec2::from_angle(view.angle.to_radians()).rotate(off / zoom);
        Eye { zoom, center: view.center - way, window, angle: view.angle }
    }

    /// How one sees the world there. With two cameras side by side it is the one under the mouse, or the first one.
    pub(super) fn held_look(&self, mouse: bool) -> Eye {
        let screen = self.held_eye(1);
        let at = mouse.then(|| screen.world(self.ui.mouse * self.ui.scale));
        let Some((middle, eye, zoom, angle)) = self.play.world.as_ref().unwrap().half_at(at) else { return self.held_eye(0) };
        let way = Vec2::from_angle(angle.to_radians()).rotate((screen.center - middle) / zoom);
        Eye { zoom: screen.zoom * zoom, center: eye + way, window: screen.window, angle }
    }

    /// The same for one kind of berry. A far layer is seen at another place.
    pub(super) fn held_eye_of(&self, info: &boltberry_script::KindInfo) -> Eye {
        let eye = if info.fixed { self.held_eye(1) } else { self.held_look(true) };
        let world = self.play.world.as_ref().unwrap();
        let camera = world.half_at(None).map_or(world.views(Vec2::ONE)[0].center, |h| h.1);
        Eye { center: eye.center - Vec2::from(info.drift(camera.into())), ..eye }
    }

    /// Opens the script where the berry stands that the game is about.
    fn find_hero(&mut self) {
        if self.code.path.as_ref().is_some_and(|p| self.book.texts.contains_key(p)) {
            return;
        }
        let hero = self.play.tape().and_then(|t| t.hero.clone()).map(|h| format!("berry {h}"));
        let line = |text: &str| text.lines().position(|l| hero.as_deref() == Some(l.trim_end()));
        let found = self.book.texts.iter().find_map(|(path, text)| Some((path.clone(), line(text)?)));
        let first = || self.book.texts.keys().next().map(|p| (p.clone(), 0));
        if let Some((path, line)) = found.or_else(first) {
            self.code.open(path.clone(), &self.book.texts[&path], line);
        }
    }

    /// Everything over the held game. The game itself was drawn by [`Play::frame`].
    pub(super) fn held_page(&mut self, engine: &mut Engine, dt: f32) {
        self.clock += dt;
        if self.held.made != self.play.made || self.tables.is_none() {
            let tables = Tables::over(engine, self.boxes);
            self.tables = Some(tables);
            self.held.made = self.play.made;
            self.find_hero();
        }
        self.fit_size(engine);
        if self.book.tick(dt) {
            self.save();
        }
        if let Some(left) = &mut self.try_in {
            *left -= dt;
            if *left <= 0.0 {
                self.try_held(engine);
            }
        }

        self.ui.begin(engine, dt);
        self.held_keys(engine);
        self.ask_why(engine, dt);
        self.draw_ways();
        self.draw_why(engine);
        self.held_states(engine);
        if self.held.script {
            self.held_script();
        }
        self.time_bar();
        for act in std::mem::take(&mut self.acts) {
            act(self, engine);
        }
        if self.ui.released {
            self.book.end_group();
        }
        if self.held.made != self.play.made {
            // The game was put together again just now.
            self.tables = Some(Tables::over(engine, self.boxes));
            self.held.made = self.play.made;
        }
        self.tables.as_ref().unwrap().clear(&mut engine.berries);
        if self.play.holds() {
            let eyes = [0, 1].map(|i| self.held_eye(i));
            [engine.camera, engine.screen] = eyes.map(|e| e.camera());
            // The far layers stay where they are in the game.
            engine.camera.middle = self.play.world.as_ref().unwrap().views(Vec2::ONE)[0].center;
            let tables = self.tables.as_mut().unwrap();
            self.ui.draw(engine, tables, eyes[1]);
            engine.hidden = self.play.world.iter().flat_map(|w| w.unseen()).collect();
            engine.insets.iter_mut().for_each(|i| i.hidden.extend(tables.all()));
            engine.eye.over = tables.all().chain(self.play.world.iter().flat_map(|w| w.clear())).collect();
            // The screen effects shrink together with the game.
            let (place, s) = (self.game_place(), self.ui.scale);
            engine.eye.screen.area = Some([place.at.x * s, place.at.y * s, place.size.x * s, place.size.y * s]);
            engine.eye.screen.unit = eyes[1].zoom;
        }
    }

    /// Pause and Stop over a running game. They are there at the start, and when the mouse comes to
    /// the top of the window, so they hide nothing of the game.
    pub(super) fn run_pill(&mut self, engine: &mut Engine, dt: f32) {
        const SHOWS: f32 = 2.5;
        self.run_time += dt;
        self.fit_size(engine);
        let (s, size) = (self.ui.scale, engine.size() / self.ui.scale);
        let bed = Rect::new((size.x * 0.5 - 76.0).round(), 5.0, 152.0, 25.0);
        let mouse = engine.mouse() / s;
        let near = bed.shrink(-12.0).has(mouse) && (self.pill || mouse.y < 7.0);
        let was = std::mem::replace(&mut self.pill, near || self.run_time < SHOWS);
        if !self.pill {
            if was && let Some(tables) = self.tables.as_ref().filter(|_| self.held.made == self.play.made) {
                tables.clear(&mut engine.berries);
            }
            return;
        }
        if self.held.made != self.play.made || self.tables.is_none() {
            self.tables = Some(Tables::over(engine, self.boxes));
            self.held.made = self.play.made;
        }
        self.ui.begin(engine, dt);
        self.ui.framed(bed, PANEL, LINE);
        let r = |i: usize| Rect::new(bed.at.x + 3.0 + i as f32 * 74.0, bed.at.y + 3.0, 72.0, 19.0);
        if self.ui.sign_button(r(0), Some(Sign::Pause), "Pause", Style::Ghost) {
            self.play.stop_time();
        }
        if self.ui.sign_button(r(1), Some(Sign::Stop), "Stop", Style::Ghost) {
            self.stops = true;
        }
        let tables = self.tables.as_mut().unwrap();
        tables.clear(&mut engine.berries);
        let window = engine.size().max(Vec2::ONE);
        let view = self.play.world.as_ref().unwrap().views(window)[1];
        let eye = Eye { zoom: window.x / view.width, center: view.center, window, angle: view.angle };
        self.ui.draw(engine, tables, eye);
        engine.eye.over.extend(tables.all());
    }

    /// Tries the script that was changed while the game is held.
    fn try_held(&mut self, engine: &mut Engine) {
        self.try_in = None;
        let mut files = Files::new(&self.play.place, &self.book.texts);
        let loaded = files.load(&mut self.play.album);
        self.play.watch(&files.used);
        match loaded {
            Ok(loaded) => {
                self.broken = None;
                self.play.change(engine, loaded);
            }
            Err(e) => {
                let place = files.paths.get(e.at.file).filter(|_| e.at.line > 0);
                let place = place.map(|p| (p.clone(), e.at.line - 1));
                self.broken = Some(Broken { message: files.explain(&e), place });
            }
        }
    }

    fn held_keys(&mut self, engine: &mut Engine) {
        let (z, y) = self.asks_undo(engine);
        if z || y {
            self.ui.presses.clear();
            let path = self.book.go(z);
            if let Some((path, at)) = path {
                if let Some(text) = self.book.texts.get(&path) {
                    self.code.path = Some(path);
                    self.code.go_to(text, at);
                }
                self.try_in = Some(0.0);
            }
        }
        if self.desk.keys.asked(engine, self.ui.held, Does::Save) {
            self.save();
        }
        if self.ui.press.is_some() {
            let mut side = self.script_side();
            side.size.y -= self.why_high();
            self.held.writes = self.held.script && self.ui.pressed(side);
        }
        if self.held.writes && engine.key_pressed(Key::Escape) {
            self.held.writes = false;
        }
        if self.held.writes {
            return;
        }
        let steps = if self.ui.held.shift { 10 } else { 1 };
        let way = [Key::ArrowLeft, Key::ArrowRight].map(|k| self.ui.presses.iter().filter(|p| p.key == Some(k)).count() as u64 * steps);
        self.ui.presses.clear();
        if let Some(at) = self.play.tape().map(|t| t.at).filter(|_| way != [0, 0]) {
            self.play.show_moment(engine, (at + way[1]).saturating_sub(way[0]));
        }
    }

    /// The way of the hero: what happened first, and what happens now.
    fn draw_ways(&mut self) {
        let place = self.game_place();
        if self.held.script {
            // The edge of what players see.
            let (a, b) = (place.at - 1.0, place.end());
            for r in [Rect::new(a.x, a.y, b.x - a.x, 1.0), Rect::new(a.x, b.y, b.x - a.x, 1.0), Rect::new(a.x, a.y, 1.0, b.y - a.y), Rect::new(b.x, a.y, 1.0, b.y - a.y)] {
                self.ui.rect(r, LIT);
            }
        }
        let Some(tape) = self.play.tape() else { return };
        let window = self.ui.size;
        let (eye, s) = (self.held_look(false), self.ui.scale);
        let on_screen = |p: Vec2| eye.pixel(p) / s;
        let at = tape.at;
        // A few seconds are enough, and more would hide the game.
        let most = (240, 240);
        let near = |i: u64| i + most.0 >= at && i <= at + most.1;
        let line = |places: Vec<(u64, Vec2)>| -> Vec<(Vec2, Vec2)> {
            let mut all = Vec::new();
            let mut last: Option<Vec2> = None;
            for (i, p) in places {
                if !p.is_finite() || !near(i) {
                    last = None;
                    continue;
                }
                let p = on_screen(p);
                match last {
                    // Farther than this in one frame is a jump to another place.
                    Some(l) if l.distance(p) > window.x * 0.2 => last = Some(p),
                    Some(l) if l.distance(p) < 3.0 => {}
                    Some(l) => {
                        all.push((l, p));
                        last = Some(p);
                    }
                    None => last = Some(p),
                }
            }
            all
        };
        let old = line(tape.before.1.iter().enumerate().map(|(i, p)| (tape.before.0 + i as u64, *p)).collect());
        let places: Vec<(u64, Vec2)> = tape.path().enumerate().map(|(i, p)| (tape.first() + i as u64, p)).collect();
        let now = places.iter().find(|p| p.0 + 1 == at).map(|p| on_screen(p.1)).filter(|p| p.is_finite());
        let new = line(places);
        self.ui.only_in(Rect::new(0.0, HIGH, self.script_side().at.x, window.y - HIGH));
        for (lines, color, thick) in [(old, OLD_WAY, 1.5), (new, LEMON, 2.0)] {
            for (a, b) in lines {
                self.ui.line(a, b, thick, color);
            }
        }
        if let Some(p) = now {
            self.ui.round(Rect::new(p.x - 4.0, p.y - 4.0, 8.0, 8.0), LEMON, 4.0);
        }
        self.ui.free();
    }

    fn held_script(&mut self) {
        let side = self.script_side();
        self.ui.rect(side, PANEL);
        self.ui.rect(Rect::new(side.at.x, HIGH, 1.0, side.size.y), LINE);
        self.ui.only_in(side);
        let files: Vec<PathBuf> = self.book.texts.keys().cloned().collect();
        let mut x = side.at.x + 8.0;
        for path in files {
            let name = self.name_of(&path);
            let wide = self.ui.width(&name, SMALL) + 18.0;
            let on = self.code.path.as_ref() == Some(&path);
            if self.ui.button(Rect::new(x, HIGH + 5.0, wide, 20.0), &name, if on { Style::On } else { Style::Ghost }) {
                self.later(move |e, _| {
                    if let Some(text) = e.book.texts.get(&path) {
                        e.code.open(path, text, 0);
                    }
                });
            }
            x += wide + 3.0;
        }
        self.ui.free();
        let why = self.why_high();
        self.code_area(Rect::new(side.at.x + 1.0, HIGH + 30.0, side.size.x - 1.0, side.size.y - 30.0 - why));
        if why > 0.0 {
            self.why_part(Rect::new(side.at.x + 1.0, side.end().y - why, side.size.x - 1.0, why));
        }
    }

    /// The buttons and the slider at the top.
    fn time_bar(&mut self) {
        let size = self.ui.size;
        let bar = Rect::new(0.0, 0.0, size.x, HIGH);
        self.ui.rect(bar, PANEL);
        self.ui.rect(Rect::new(0.0, HIGH - 1.0, size.x, 1.0), LINE);
        let Some(tape) = self.play.tape() else { return };
        let (first, at, end) = (tape.first(), tape.at, tape.end());
        let back = tape.seconds(at, end);
        let changed = tape.before.0;
        let any_change = !tape.before.1.is_empty();
        let y = bar.at.y + (HIGH - 21.0) * 0.5;

        let watches = self.play.watches();
        if self.ui.sign_button(Rect::new(GAP, y, 76.0, 21.0), Some(Sign::Play), "Go on", Style::Main) {
            self.later(|e, _| e.play.go_on());
        }
        let (sign, name) = if watches { (Sign::Pause, "Pause") } else { (Sign::Repeat, "Again") };
        if self.ui.sign_button(Rect::new(GAP + 82.0, y, 76.0, 21.0), Some(sign), name, if watches { Style::On } else { Style::Plain }) {
            self.later(move |e, g| if watches { e.play.stop_watching() } else { e.play.watch_again(g) });
        }
        if self.ui.sign_button(Rect::new(GAP + 164.0, y, 62.0, 21.0), Some(Sign::Stop), "Stop", Style::Ghost) {
            self.stops = true;
        }
        let script = Rect::new(size.x - GAP - 76.0, y, 76.0, 21.0);
        let on = self.held.script;
        if self.ui.sign_button(script, Some(Sign::Code), "Script", if on { Style::On } else { Style::Ghost }) {
            self.held.script = !on;
        }

        let why = Rect::new(script.at.x - 72.0, y, 66.0, 21.0);
        let asks = on && self.held.why.open;
        if self.ui.sign_button(why, Some(Sign::Search), "Why?", if asks { Style::On } else { Style::Ghost }) {
            (self.held.why.open, self.held.script) = (!asks, on || !asks);
        }

        // The slider.
        let line = Rect::new(GAP + 244.0, bar.at.y, why.at.x - GAP - 244.0 - 78.0, HIGH);
        let many = (end - first).max(1) as f32;
        let place = |frame: u64| line.at.x + (frame.max(first) - first) as f32 / many * line.size.x;
        let middle = line.middle().y;
        let thin = |from: f32, to: f32| Rect::new(from, middle - 1.0, (to - from).max(0.0), 2.0);
        self.ui.round(thin(line.at.x, line.end().x), LIT, 1.0);
        self.ui.round(thin(line.at.x, place(at)), LEMON_SOFT, 1.0);
        if any_change {
            // Where the script was changed.
            self.ui.rect(Rect::new(place(changed) - 0.5, middle - 5.0, 1.0, 10.0), LEMON);
        }
        let over = self.ui.over(line);
        // A quick click is already over in the same frame.
        let clicked = self.ui.pressed(line);
        if clicked {
            self.held.drags = true;
            self.ui.leave_field();
        }
        self.held.drags &= self.ui.down;
        let lit = over || self.held.drags;
        self.ui.round(Rect::new(place(at) - 4.0, middle - 4.0, 8.0, 8.0), if lit { LEMON } else { TEXT }, 4.0);
        let time = if back < 0.005 { "now".into() } else { format!("-{back:.2} s") };
        self.ui.text(&time, line.end().x + 70.0, middle, SMALL, DIM, Align::Right);

        let mut to = None;
        if self.held.drags || clicked {
            let part = ((self.ui.mouse.x - line.at.x) / line.size.x).clamp(0.0, 1.0);
            to = Some(first + (part * many).round() as u64);
        }
        if let Some(to) = to.filter(|to| *to != at) {
            self.later(move |e, g| e.play.show_moment(g, to));
        }
    }
}
