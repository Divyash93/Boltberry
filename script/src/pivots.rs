//! The point that a berry turns and grows around: `pivot left`, `pivot bottom right` or `pivot -20 0`.

use crate::Error;
use crate::read::{At, Setting};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pivot {
    /// Seen from the middle of the berry.
    At([f32; 2]),
    /// A side or a corner: -1 is left or down, 1 is right or up.
    Side([f32; 2]),
}

const SIDES: [(&str, [f32; 2]); 5] =
    [("left", [-1.0, 0.0]), ("right", [1.0, 0.0]), ("top", [0.0, 1.0]), ("bottom", [0.0, -1.0]), ("center", [0.0, 0.0])];

pub fn read(at: At, setting: &Setting, text: bool) -> Result<Pivot, Error> {
    let fail = |message: &str| Err(Error { at, message: message.into() });
    match setting {
        Setting::Numbers(n) if n.len() == 2 => Ok(Pivot::At([n[0], n[1]])),
        Setting::Words(words) if (1..=2).contains(&words.len()) => {
            let mut side = [0.0f32; 2];
            for word in words {
                let Some((_, [x, y])) = SIDES.iter().find(|s| s.0 == word) else {
                    return fail("Write where it turns around, like: pivot left, pivot bottom right, or in numbers from its middle: pivot -20 0");
                };
                if (*x != 0.0 && side[0] != 0.0) || (*y != 0.0 && side[1] != 0.0) {
                    return fail("It can not be at both sides. Write only one of them, like: pivot left");
                }
                side = [side[0] + x, side[1] + y];
            }
            if text && side[0] != 0.0 {
                return fail("The width of a text changes with its words. Write: align left, and it turns around its beginning");
            }
            Ok(Pivot::Side(side))
        }
        _ => fail("Write where it turns around, like: pivot left, pivot bottom right, or in numbers from its middle: pivot -20 0"),
    }
}
