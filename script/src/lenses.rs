//! More cameras. A berry with the line `camera Player` shows what a camera sees that follows the Player:
//! half of the screen, a small map, or a television in the world.

use crate::check::{follow, numbers};
use crate::read::Setting;
use crate::{At, Error, Follow, KindInfo};

/// What the berry shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lens {
    /// Place among all such kinds.
    pub place: usize,
    /// Kinds that its camera follows. Without any, it stays where its values say.
    pub follows: Vec<usize>,
    pub follow: Follow,
    /// The whole world is in the picture.
    pub whole: bool,
    /// These kinds are not in the picture. If there is something in `shows`, only those are.
    pub hides: Vec<usize>,
    pub shows: Vec<usize>,
    /// It always fills this part of the window: from the left and the top, to the right and the bottom.
    pub fills: Option<[f32; 4]>,
}

/// The values of its camera. The first four are `camera.x` and so on for its own script, and the game needs the others.
pub const LENS: [(&str, f32); 13] = [
    ("camera x", 0.0),
    ("camera y", 0.0),
    ("camera zoom", 1.0),
    ("camera angle", 0.0),
    ("camera fit", 1.0),
    ("camera lead x", 0.0),
    ("camera lead y", 0.0),
    ("camera last x", 0.0),
    ("camera last y", 0.0),
    // 0 until it was at its berry once.
    ("camera on", 0.0),
    ("camera round", 0.0),
    ("camera wide", 0.0),
    ("camera high", 0.0),
];

pub const FILLS: [(&str, [f32; 4]); 9] = [
    ("left", [0.0, 0.0, 0.5, 1.0]),
    ("right", [0.5, 0.0, 1.0, 1.0]),
    ("top", [0.0, 0.0, 1.0, 0.5]),
    ("bottom", [0.0, 0.5, 1.0, 1.0]),
    ("topleft", [0.0, 0.0, 0.5, 0.5]),
    ("topright", [0.5, 0.0, 1.0, 0.5]),
    ("bottomleft", [0.0, 0.5, 0.5, 1.0]),
    ("bottomright", [0.5, 0.5, 1.0, 1.0]),
    ("all", [0.0, 0.0, 1.0, 1.0]),
];

/// Names of other berries, which are looked up when all of them are known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Wants {
    Follows,
    Hides,
    Shows,
    SeenBy,
}

/// What one berry says about its camera while its settings are read.
#[derive(Default)]
pub(crate) struct Draft {
    lens: Option<Lens>,
    first: [Option<f32>; 4],
    follow: Follow,
    /// The first line that only makes sense with a camera.
    needs: Option<(At, String)>,
    fills: Option<[f32; 4]>,
    pub names: Vec<(At, Wants, String)>,
}

fn fail<T>(at: At, message: impl Into<String>) -> Result<T, Error> {
    Err(Error { at, message: message.into() })
}

/// Takes a setting of a berry. False if it is about something else.
pub(crate) fn read(draft: &mut Draft, at: At, name: &str, setting: &Setting) -> Result<bool, Error> {
    let mut all = |what: Wants, words: &[String]| draft.names.extend(words.iter().map(|w| (at, what, w.clone())));
    match (name, setting) {
        ("camera", Setting::Words(w)) if matches!(&w[..], [w] if w == "world") => {
            draft.lens.get_or_insert_default().whole = true;
        }
        ("camera", Setting::Words(w)) if !w.is_empty() => {
            all(Wants::Follows, w);
            draft.lens.get_or_insert_default();
        }
        ("camera", Setting::Numbers(n)) if n.len() == 2 => {
            (draft.first[0], draft.first[1]) = (Some(n[0]), Some(n[1]));
            draft.lens.get_or_insert_default();
        }
        ("camera", _) => {
            return fail(at, "Write what this camera shows: camera Player follows the Player, camera world shows the whole world, camera 500 0 looks at one place");
        }
        ("camera.zoom", _) => {
            let [zoom] = numbers(at, name, setting, "camera.zoom 0.2")?;
            if zoom <= 0.0 {
                return fail(at, "The zoom must be more than 0: 1 is normal, and 0.2 shows five times as much");
            }
            draft.first[2] = Some(zoom);
        }
        ("camera.angle", _) => draft.first[3] = Some(numbers::<1>(at, name, setting, "camera.angle 90")?[0]),
        ("camera.hides", Setting::Words(w)) if !w.is_empty() => all(Wants::Hides, w),
        ("camera.hides", _) => return fail(at, "Write what this camera does not show, like: camera.hides Cloud Tree"),
        ("camera.shows", Setting::Words(w)) if !w.is_empty() => all(Wants::Shows, w),
        ("camera.shows", _) => return fail(at, "Write the only berries that this camera shows, like: camera.shows Wall Player"),
        ("seen", Setting::Words(w)) if !w.is_empty() => {
            all(Wants::SeenBy, w);
            return Ok(true);
        }
        ("seen", _) => return fail(at, "Write which camera berry shows it, like: seen Map. Then nobody else does"),
        ("fills", Setting::Words(w)) if w.len() == 1 && FILLS.iter().any(|f| f.0 == w[0]) => {
            draft.fills = FILLS.iter().find(|f| f.0 == w[0]).map(|f| f.1);
        }
        ("fills", _) => return fail(at, "Write which part of the window it fills: fills left, right, top, bottom, topleft, topright, bottomleft, bottomright or all"),
        _ if follow(&mut draft.follow, at, name, setting)? => {}
        _ => return Ok(false),
    }
    draft.needs.get_or_insert((at, name.to_string()));
    Ok(true)
}

/// All settings of the berry are known.
pub(crate) fn finish(draft: &mut Draft, kind: &mut KindInfo, given: &[&str], place: usize) -> Result<(), Error> {
    let Some((at, name)) = draft.needs.clone() else { return Ok(()) };
    let Some(mut lens) = draft.lens.take() else {
        return fail(at, format!("\"{name}\" needs one more line that says what this camera shows, like: camera Player"));
    };
    let not = ["text", "picture", "bones", "video", "frames", "corners", "water", "shader", "relief", "endless", "parallax", "stands", "label", "slider", "switch", "bar", "field", "options"];
    if let Some(other) = not.iter().find(|n| given.contains(n)) {
        return fail(at, format!("This berry shows what its camera sees, so it can not have \"{other}\" too. Make two berries"));
    }
    if lens.whole && draft.names.iter().any(|n| n.1 == Wants::Follows) {
        return fail(at, "A camera follows a berry, or it shows the whole world. Write only one line with \"camera\"");
    }
    (lens.place, lens.follow, lens.fills) = (place, std::mem::take(&mut draft.follow), draft.fills);
    if lens.fills.is_some() {
        kind.fixed = true;
    } else if !given.contains(&"size") {
        kind.size = [240.0, 160.0];
        kind.wanted = crate::Wanted::Exact;
    }
    kind.picture = crate::Picture::Camera(place);
    // A white berry, so that the picture has its own colors.
    if !given.contains(&"color") {
        kind.color = [255; 4];
    }
    kind.lens = Some(lens);
    Ok(())
}

/// Its values, with what the script says about them.
pub(crate) fn columns(draft: &Draft, kind: &KindInfo) -> Vec<(String, f32)> {
    if kind.lens.is_none() {
        return Vec::new();
    }
    let first = |i: usize, usual: f32| match LENS[i].0 {
        "camera round" => kind.round.unwrap_or(0.0),
        _ => draft.first.get(i).copied().flatten().unwrap_or(usual),
    };
    LENS.iter().enumerate().map(|(i, (name, usual))| (name.to_string(), first(i, *usual))).collect()
}

/// Cameras that fill the window are in front of the world, and everything else that is `fixed` is in front of them,
/// if the script does not say it in another way. `free` are the kinds without a layer.
pub(crate) fn sort(kinds: &mut [KindInfo], free: &[usize], game: [f32; 2]) {
    // In the editor they are small. In the game they get as big as their part of the window.
    for k in kinds.iter_mut() {
        if let Some([left, top, right, bottom]) = k.lens.as_ref().and_then(|l| l.fills) {
            k.size = [(right - left) * game[0] * 0.2, (bottom - top) * game[1] * 0.2];
            k.wanted = crate::Wanted::Exact;
        }
    }
    let on_screen = |k: &KindInfo| k.lens.is_some() && k.fixed;
    if !free.iter().any(|i| on_screen(&kinds[*i])) {
        return;
    }
    let world = kinds.iter().filter(|k| !k.fixed).map(|k| k.layer).fold(0.0, f32::max);
    for i in free.iter().filter(|i| kinds[**i].fixed).copied().collect::<Vec<_>>() {
        kinds[i].layer = world + if kinds[i].lens.as_ref().is_some_and(|l| l.fills.is_some()) { 1.0 } else { 2.0 };
    }
}

impl KindInfo {
    /// The first column of [`LENS`], if it shows what a camera sees.
    pub fn lens_values(&self) -> Option<usize> {
        self.lens.as_ref()?;
        self.columns.iter().position(|c| c.0 == LENS[0].0)
    }
}
