//! More windows, for example on another screen. Each shows some berry kinds with a camera of its own.
//! There is only one mouse: over such a window it is at places that are not in the first one.

use crate::{Camera, KindId};
use glam::Vec2;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use winit::{dpi::{PhysicalPosition, PhysicalSize}, event_loop::ActiveEventLoop, window::Window};

/// A window that will be opened.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) struct Wish {
    pub id: u32,
    pub title: String,
    pub place: Option<Place>,
    pub size: [i32; 2],
}

/// What one of the other windows shows in this picture.
#[derive(Clone, Debug)]
pub struct SideView {
    pub id: u32,
    pub kinds: Vec<KindId>,
    pub camera: Camera,
    /// The mouse is here when it is in the upper left corner of that window. In pixels.
    pub from: Vec2,
    /// Something is dragged from one window to the other. Otherwise the mouse stays with the window
    /// in which a button went down.
    pub crosses: bool,
}

/// Upper left corner on all screens together, and the size. In pixels.
pub type Place = [i32; 4];

#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct Side {
    pub id: u32,
    pub window: Arc<Window>,
    pub glass: crate::gpu::Glass,
}

#[cfg(not(target_arch = "wasm32"))]
impl Side {
    pub fn open(event_loop: &ActiveEventLoop, main: &Window, gpu: &crate::gpu::Gpu, wish: &Wish, icon: Option<winit::window::Icon>) -> Result<Self, String> {
        let screens: Vec<Place> = event_loop.available_monitors().map(|m| {
            let (at, size) = (m.position(), m.size());
            [at.x, at.y, size.width as i32, size.height as i32]
        }).collect();
        let here = main.current_monitor().map(|m| [m.position().x, m.position().y]);
        let place = wish.place.filter(|p| can_be_seen(*p, &screens)).unwrap_or_else(|| usual_place(&screens, here, wish.size));
        let attributes = Window::default_attributes()
            .with_title(&wish.title)
            // The mouse can still hold the tab in the first window.
            .with_active(false)
            .with_window_icon(icon)
            .with_theme(Some(winit::window::Theme::Dark))
            .with_position(PhysicalPosition::new(place[0], place[1]))
            .with_inner_size(PhysicalSize::new(place[2] as u32, place[3] as u32));
        let window = Arc::new(event_loop.create_window(attributes).map_err(|e| e.to_string())?);
        let glass = gpu.glass(window.clone())?;
        Ok(Self { id: wish.id, window, glass })
    }

    /// None while it is not shown at all.
    pub fn place(&self) -> Option<Place> {
        let (at, size) = (self.window.outer_position().ok()?, self.window.inner_size());
        let shown = size.width > 0 && size.height > 0 && self.window.is_minimized() != Some(true);
        shown.then_some([at.x, at.y, size.width as i32, size.height as i32])
    }
}

/// Is enough of its upper edge on a screen, so that one can take it with the mouse?
fn can_be_seen([x, y, wide, high]: Place, screens: &[Place]) -> bool {
    wide >= 200 && high >= 150 && screens.iter().any(|s| {
        let across = (x + wide).min(s[0] + s[2]) - x.max(s[0]);
        across >= 100 && (s[1] - 10..s[1] + s[3] - 40).contains(&y)
    })
}

/// In the middle of another screen, or on the only one a little to the side.
fn usual_place(screens: &[Place], here: Option<[i32; 2]>, [wide, high]: [i32; 2]) -> Place {
    let other = screens.iter().find(|s| Some([s[0], s[1]]) != here);
    let Some(s) = other.or(screens.first()) else { return [80, 80, wide, high] };
    let (wide, high) = (wide.min(s[2] * 9 / 10), high.min(s[3] * 8 / 10));
    [s[0] + (s[2] - wide) / 2, s[1] + (s[3] - high) / 2, wide, high]
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: [Place; 2] = [[0, 0, 1920, 1080], [1920, 0, 2560, 1440]];

    #[test]
    fn it_opens_on_the_other_screen() {
        let [x, y, wide, high] = usual_place(&TWO, Some([0, 0]), [800, 5000]);
        assert!(x >= 1920 && x + wide <= 1920 + 2560 && y >= 0 && y + high <= 1440);
        assert!(usual_place(&TWO, Some([1920, 0]), [300, 300])[0] < 1920);
        assert!(can_be_seen(usual_place(&TWO[..1], Some([0, 0]), [300, 600]), &TWO[..1]));
        assert!(can_be_seen(usual_place(&[], None, [300, 600]), &TWO));
    }

    #[test]
    fn a_place_on_a_screen_that_is_gone_does_not_count() {
        let old = [2500, 100, 900, 700];
        assert!(can_be_seen(old, &TWO));
        assert!(!can_be_seen(old, &TWO[..1]));
        assert!(!can_be_seen([100, 100, 0, 0], &TWO));
        assert!(!can_be_seen([100, 1075, 900, 700], &TWO));
    }
}
