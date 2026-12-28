//! The web page a game runs in.

use wasm_bindgen::{JsCast, JsValue};
use web_sys::{CustomEvent, CustomEventInit, HtmlCanvasElement, console, window};

/// The element with the id "game", where everything is drawn.
pub fn canvas() -> Result<HtmlCanvasElement, String> {
    let found = window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("game"));
    let canvas = found.and_then(|e| e.dyn_into::<HtmlCanvasElement>().ok()).ok_or("The page has no canvas with the id \"game\"")?;
    let style = canvas.style();
    // Fingers belong to the game, and do not move the page. Nothing behind the game shines
    // through, and there is no line around it when it gets the keys.
    for (what, how) in [("touch-action", "none"), ("background-color", "#000"), ("outline", "none")] {
        let _ = style.set_property(what, how);
    }
    Ok(canvas)
}

/// Is a finger what people use here, like on a phone?
pub fn touches() -> bool {
    window().and_then(|w| w.match_media("(pointer: coarse)").ok().flatten()).is_some_and(|m| m.matches())
}

pub fn set_title(title: &str) {
    if let Some(page) = window().and_then(|w| w.document()) {
        page.set_title(title);
    }
}

/// Only for those who look into the console of the browser.
pub fn log(text: &str) {
    console::error_1(&text.into());
}

/// The game can not go on. The page hears it as the event "boltberry-error" of the window, with the
/// text in `event.detail`, and can show it.
pub fn stopped(text: &str) {
    log(text);
    let more = CustomEventInit::new();
    more.set_detail(&JsValue::from_str(text));
    if let (Some(window), Ok(event)) = (window(), CustomEvent::new_with_event_init_dict("boltberry-error", &more)) {
        let _ = window.dispatch_event(&event);
    }
}
