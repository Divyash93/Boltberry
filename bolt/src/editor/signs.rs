//! The small line icons. They are drawn here from a few lines each, exactly as big as they will be
//! on the screen, so they are sharp everywhere. Places are on a field of 13 by 13 points.

/// Points of the big and the small size.
pub const BIG: f32 = 13.0;
pub const LITTLE: f32 = 9.0;
/// How thick the lines are, in points.
const THICK: f32 = 1.15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    Play,
    Stop,
    Locked,
    Unlocked,
    Undo,
    Redo,
    Grid,
    Plus,
    Minus,
    Cross,
    Copy,
    Trash,
    Home,
    Scene,
    Code,
    Settings,
    Folder,
    Music,
    File,
    Eye,
    Values,
    Bolt,
    More,
    Drop,
    Keys,
    Screen,
    Down,
    Bounce,
    Turn,
    Follow,
    Collect,
    Destroyed,
    Shoot,
    Repeat,
    Clock,
    Back,
    Search,
    Book,
    Body,
    Keep,
    Jump,
    Mouse,
    Click,
    Flag,
    World,
    Bones,
    Video,
    Tiles,
    Piece,
    Brush,
    Eraser,
    Area,
    Fill,
    Pick,
    Light,
    Sparks,
    Line,
    Choose,
    Mirror,
    Onion,
    /// Small arrows of a part that is open or folded.
    Opened,
    Folded,
    Pause,
    /// Two states, and the ways between them.
    Machine,
    /// An eye that is closed.
    Hidden,
    Pointer,
    Move,
    Size,
    Front,
    /// The sides of the window.
    Sides,
    /// An arrow into a box.
    Import,
    /// A box with a finished game.
    Package,
    Phone,
    /// Berries line up.
    Magnet,
    Gear,
    /// A box that leans to the right.
    Slant,
    /// Two parts of a chain: what belongs together.
    Chain,
    /// A film camera.
    Camera,
}

/// All of them, in the same order.
pub const ALL: &[Sign] = {
    use Sign::*;
    &[
        Play, Stop, Locked, Unlocked, Undo, Redo, Grid, Plus, Minus, Cross, Copy, Trash,
        Home, Scene, Code, Settings, Folder, Music, File, Eye, Values, Bolt,
        More, Drop, Keys, Screen, Down, Bounce, Turn, Follow, Collect, Destroyed,
        Shoot, Repeat, Clock, Back, Search, Book, Body, Keep, Jump, Mouse,
        Click, Flag, World, Bones, Video, Light, Sparks,
        Tiles, Piece, Brush, Eraser, Area, Fill, Pick,
        Sign::Line, Choose, Mirror, Onion, Opened, Folded, Pause, Machine, Hidden,
        Pointer, Move, Size, Front, Sides, Import, Package, Phone, Magnet, Gear, Slant, Chain, Camera,
    ]
};
pub const COUNT: usize = ALL.len();

enum Stroke {
    Line(&'static [(f32, f32)]),
    /// Middle, radius, and from where to where in degrees. 0 is right, 90 is down.
    Arc(f32, f32, f32, f32, f32),
    Full(&'static [(f32, f32)]),
    Dot(f32, f32, f32),
}

use Stroke::*;

fn circle(x: f32, y: f32, r: f32) -> Stroke {
    Arc(x, y, r, 0.0, 360.0)
}

fn strokes(sign: Sign) -> Vec<Stroke> {
    const FRAME: Stroke = Line(&[(1.5, 1.5), (11.5, 1.5), (11.5, 11.5), (1.5, 11.5), (1.5, 1.5)]);
    match sign {
        Sign::Play => vec![Full(&[(3.5, 1.8), (11.0, 6.5), (3.5, 11.2)])],
        Sign::Stop => vec![Full(&[(3.0, 3.0), (10.0, 3.0), (10.0, 10.0), (3.0, 10.0)])],
        Sign::Undo => vec![
            Line(&[(4.5, 1.5), (1.5, 4.5), (4.5, 7.5)]),
            Line(&[(1.5, 4.5), (8.0, 4.5)]),
            Arc(8.0, 7.5, 3.0, -90.0, 90.0),
            Line(&[(8.0, 10.5), (4.5, 10.5)]),
        ],
        Sign::Redo => vec![
            Line(&[(8.5, 1.5), (11.5, 4.5), (8.5, 7.5)]),
            Line(&[(11.5, 4.5), (5.0, 4.5)]),
            Arc(5.0, 7.5, 3.0, 90.0, 270.0),
            Line(&[(5.0, 10.5), (8.5, 10.5)]),
        ],
        Sign::Grid => vec![
            FRAME,
            Line(&[(4.5, 1.5), (4.5, 11.5)]),
            Line(&[(8.5, 1.5), (8.5, 11.5)]),
            Line(&[(1.5, 4.5), (11.5, 4.5)]),
            Line(&[(1.5, 8.5), (11.5, 8.5)]),
        ],
        Sign::Bones => vec![
            circle(6.5, 2.7, 1.7),
            Line(&[(6.5, 4.4), (6.5, 8.0)]),
            Line(&[(2.5, 5.5), (10.5, 5.5)]),
            Line(&[(3.5, 11.8), (6.5, 8.0), (9.5, 11.8)]),
        ],
        Sign::Video => vec![
            Line(&[(1.5, 2.5), (11.5, 2.5), (11.5, 10.5), (1.5, 10.5), (1.5, 2.5)]),
            Full(&[(5.0, 4.3), (9.0, 6.5), (5.0, 8.7)]),
        ],
        Sign::Camera => vec![
            Line(&[(1.0, 3.5), (8.0, 3.5), (8.0, 9.5), (1.0, 9.5), (1.0, 3.5)]),
            Full(&[(8.8, 6.5), (12.2, 4.0), (12.2, 9.0)]),
        ],
        Sign::Plus => vec![Line(&[(6.5, 2.5), (6.5, 10.5)]), Line(&[(2.5, 6.5), (10.5, 6.5)])],
        Sign::Minus => vec![Line(&[(2.5, 6.5), (10.5, 6.5)])],
        Sign::Cross => vec![Line(&[(3.0, 3.0), (10.0, 10.0)]), Line(&[(10.0, 3.0), (3.0, 10.0)])],
        Sign::Copy => vec![
            Line(&[(4.5, 4.5), (11.5, 4.5), (11.5, 11.5), (4.5, 11.5), (4.5, 4.5)]),
            Line(&[(2.5, 8.5), (1.5, 8.5), (1.5, 1.5), (8.5, 1.5), (8.5, 2.5)]),
        ],
        Sign::Trash => vec![
            Line(&[(1.5, 3.5), (11.5, 3.5)]),
            Line(&[(4.5, 3.5), (4.5, 1.5), (8.5, 1.5), (8.5, 3.5)]),
            Line(&[(2.5, 3.5), (3.5, 11.5), (9.5, 11.5), (10.5, 3.5)]),
        ],
        Sign::Home => vec![
            Line(&[(1.0, 6.5), (6.5, 1.5), (12.0, 6.5)]),
            Line(&[(2.5, 5.5), (2.5, 11.5), (10.5, 11.5), (10.5, 5.5)]),
        ],
        Sign::Scene => vec![FRAME, circle(4.5, 4.5, 1.0), Line(&[(1.5, 9.5), (4.5, 7.0), (6.5, 8.5), (8.5, 6.0), (11.5, 8.5)])],
        Sign::Code => vec![
            Line(&[(4.0, 3.5), (1.0, 6.5), (4.0, 9.5)]),
            Line(&[(9.0, 3.5), (12.0, 6.5), (9.0, 9.5)]),
            Line(&[(7.3, 2.0), (5.7, 11.0)]),
        ],
        Sign::Settings => vec![
            Line(&[(1.0, 3.5), (7.0, 3.5)]),
            circle(8.5, 3.5, 1.5),
            Line(&[(10.0, 3.5), (12.0, 3.5)]),
            Line(&[(1.0, 9.5), (3.0, 9.5)]),
            circle(4.5, 9.5, 1.5),
            Line(&[(6.0, 9.5), (12.0, 9.5)]),
        ],
        Sign::Folder => vec![Line(&[(1.5, 10.5), (1.5, 2.5), (5.0, 2.5), (6.5, 4.5), (11.5, 4.5), (11.5, 10.5), (1.5, 10.5)])],
        Sign::Music => vec![circle(3.0, 9.5, 1.5), Line(&[(4.5, 9.5), (4.5, 2.5), (11.5, 1.5), (11.5, 8.5)]), circle(10.0, 8.5, 1.5)],
        Sign::File => vec![
            Line(&[(7.5, 1.5), (2.5, 1.5), (2.5, 11.5), (10.5, 11.5), (10.5, 4.5), (7.5, 1.5)]),
            Line(&[(7.5, 1.5), (7.5, 4.5), (10.5, 4.5)]),
        ],
        Sign::Eye => vec![Arc(6.5, 9.07, 6.07, -155.0, -25.0), Arc(6.5, 3.93, 6.07, 25.0, 155.0), circle(6.5, 6.5, 1.5)],
        Sign::Values => vec![
            Line(&[(5.0, 1.5), (4.0, 11.5)]),
            Line(&[(9.0, 1.5), (8.0, 11.5)]),
            Line(&[(2.0, 4.5), (11.5, 4.5)]),
            Line(&[(1.5, 8.5), (11.0, 8.5)]),
        ],
        Sign::Bolt => vec![Line(&[(7.5, 1.0), (2.5, 7.5), (6.5, 7.5), (5.5, 12.0), (10.5, 5.5), (6.5, 5.5), (7.5, 1.0)])],
        Sign::More => vec![Dot(2.5, 6.5, 1.0), Dot(6.5, 6.5, 1.0), Dot(10.5, 6.5, 1.0)],
        Sign::Drop => vec![Arc(6.5, 8.0, 3.5, -35.0, 215.0), Line(&[(9.37, 5.99), (6.5, 1.5), (3.63, 5.99)])],
        Sign::Keys => vec![
            Line(&[(6.5, 1.5), (6.5, 11.5)]),
            Line(&[(1.5, 6.5), (11.5, 6.5)]),
            Line(&[(5.0, 3.0), (6.5, 1.5), (8.0, 3.0)]),
            Line(&[(5.0, 10.0), (6.5, 11.5), (8.0, 10.0)]),
            Line(&[(3.0, 5.0), (1.5, 6.5), (3.0, 8.0)]),
            Line(&[(10.0, 5.0), (11.5, 6.5), (10.0, 8.0)]),
        ],
        Sign::Screen => vec![
            Line(&[(1.5, 2.5), (11.5, 2.5), (11.5, 9.5), (1.5, 9.5), (1.5, 2.5)]),
            Line(&[(4.5, 11.5), (8.5, 11.5)]),
        ],
        Sign::Down => vec![Line(&[(6.5, 1.5), (6.5, 11.5)]), Line(&[(3.0, 8.0), (6.5, 11.5), (10.0, 8.0)])],
        Sign::Bounce => vec![
            Line(&[(1.5, 2.5), (5.0, 8.5), (10.5, 2.5)]),
            Line(&[(7.5, 2.5), (10.5, 2.5), (10.5, 5.5)]),
            Line(&[(1.5, 11.5), (11.5, 11.5)]),
        ],
        Sign::Turn => vec![Arc(6.5, 6.5, 4.9, 24.0, 336.0), Line(&[(11.5, 1.5), (11.5, 4.5), (8.5, 4.5)])],
        Sign::Follow => vec![circle(6.5, 6.5, 5.0), circle(6.5, 6.5, 2.4), Dot(6.5, 6.5, 0.8)],
        Sign::Collect => vec![circle(6.5, 6.5, 5.0), Line(&[(6.5, 4.0), (6.5, 9.0)]), Line(&[(4.0, 6.5), (9.0, 6.5)])],
        Sign::Destroyed => vec![circle(6.5, 6.5, 5.0), Line(&[(4.7, 4.7), (8.3, 8.3)]), Line(&[(8.3, 4.7), (4.7, 8.3)])],
        Sign::Shoot => vec![
            circle(6.5, 6.5, 3.8),
            Line(&[(6.5, 0.8), (6.5, 4.4)]),
            Line(&[(6.5, 8.6), (6.5, 12.2)]),
            Line(&[(0.8, 6.5), (4.4, 6.5)]),
            Line(&[(8.6, 6.5), (12.2, 6.5)]),
        ],
        Sign::Repeat => vec![
            Line(&[(1.5, 6.0), (1.5, 3.5), (11.5, 3.5)]),
            Line(&[(9.5, 1.5), (11.5, 3.5), (9.5, 5.5)]),
            Line(&[(11.5, 7.0), (11.5, 9.5), (1.5, 9.5)]),
            Line(&[(3.5, 7.5), (1.5, 9.5), (3.5, 11.5)]),
        ],
        Sign::Clock => vec![circle(6.5, 6.5, 5.0), Line(&[(6.5, 3.5), (6.5, 6.5), (8.8, 7.8)])],
        Sign::Search => vec![circle(5.5, 5.5, 4.0), Line(&[(8.5, 8.5), (11.8, 11.8)])],
        Sign::Book => vec![
            Line(&[(6.5, 3.0), (6.5, 11.5)]),
            Line(&[(6.5, 3.0), (5.0, 1.5), (1.5, 1.5), (1.5, 10.0), (5.0, 10.0), (6.5, 11.5)]),
            Line(&[(6.5, 3.0), (8.0, 1.5), (11.5, 1.5), (11.5, 10.0), (8.0, 10.0), (6.5, 11.5)]),
        ],
        Sign::Body => vec![Line(&[(1.5, 5.5), (7.5, 5.5), (7.5, 11.5), (1.5, 11.5), (1.5, 5.5)]), Arc(8.5, 4.5, 3.0, -190.0, 105.0)],
        Sign::Keep => vec![
            Line(&[(1.5, 1.5), (9.0, 1.5), (11.5, 4.0), (11.5, 11.5), (1.5, 11.5), (1.5, 1.5)]),
            Line(&[(4.5, 1.5), (4.5, 4.5), (8.5, 4.5), (8.5, 1.5)]),
            Line(&[(3.5, 11.5), (3.5, 7.5), (9.5, 7.5), (9.5, 11.5)]),
        ],
        Sign::Jump => vec![
            Arc(6.0, 8.0, 4.5, 180.0, 345.0),
            Line(&[(8.0, 6.8), (10.4, 6.9), (11.3, 4.6)]),
            Line(&[(1.5, 11.5), (11.5, 11.5)]),
        ],
        Sign::Mouse => vec![Line(&[(2.5, 1.5), (2.5, 10.5), (5.0, 8.3), (6.8, 11.8), (8.4, 11.0), (6.8, 7.6), (10.0, 7.4), (2.5, 1.5)])],
        Sign::Click => vec![
            Line(&[(5.5, 5.5), (7.4, 11.5), (8.7, 8.7), (11.5, 7.4), (5.5, 5.5)]),
            Line(&[(5.0, 1.0), (5.0, 2.8)]),
            Line(&[(1.0, 5.0), (2.8, 5.0)]),
            Line(&[(2.2, 2.2), (3.4, 3.4)]),
        ],
        Sign::Flag => vec![Line(&[(2.5, 11.8), (2.5, 1.5), (10.5, 1.5), (8.5, 4.2), (10.5, 7.0), (2.5, 7.0)])],
        Sign::World => vec![
            circle(6.5, 6.5, 5.0),
            Line(&[(1.5, 6.5), (11.5, 6.5)]),
            Arc(11.1, 6.5, 6.8, 133.0, 227.0),
            Arc(1.9, 6.5, 6.8, -47.0, 47.0),
        ],
        Sign::Tiles => vec![
            Line(&[(1.5, 6.5), (6.5, 6.5), (6.5, 11.5), (1.5, 11.5), (1.5, 6.5)]),
            Line(&[(6.5, 6.5), (11.5, 6.5), (11.5, 11.5), (6.5, 11.5)]),
            Line(&[(6.5, 6.5), (6.5, 1.5), (11.5, 1.5), (11.5, 6.5)]),
        ],
        Sign::Piece => vec![
            Line(&[(5.0, 4.5), (1.5, 4.5), (1.5, 11.5), (8.5, 11.5), (8.5, 9.5)]),
            Arc(5.0, 3.2, 1.7, 130.0, 410.0),
            Line(&[(6.0, 4.5), (8.5, 4.5), (8.5, 7.0)]),
            Arc(9.8, 8.2, 1.7, -140.0, 140.0),
        ],
        Sign::Brush => vec![
            Line(&[(11.5, 1.5), (6.0, 7.0)]),
            Line(&[(4.8, 6.0), (7.0, 8.2), (5.5, 10.5), (1.5, 11.5), (2.8, 7.6), (4.8, 6.0)]),
        ],
        Sign::Eraser => vec![
            Line(&[(7.5, 1.5), (11.5, 5.5), (6.0, 11.0), (4.0, 11.0), (1.5, 8.0), (7.5, 1.5)]),
            Line(&[(4.3, 5.2), (8.2, 9.0)]),
            Line(&[(6.0, 11.5), (11.5, 11.5)]),
        ],
        Sign::Area => vec![
            Line(&[(1.5, 2.5), (11.5, 2.5), (11.5, 10.5), (1.5, 10.5), (1.5, 2.5)]),
            Full(&[(3.5, 4.5), (9.5, 4.5), (9.5, 8.5), (3.5, 8.5)]),
        ],
        Sign::Fill => vec![
            Line(&[(5.5, 2.0), (10.0, 6.5), (5.5, 11.0), (1.2, 6.5), (5.5, 2.0)]),
            Line(&[(1.5, 6.5), (10.0, 6.5)]),
            Dot(11.5, 9.8, 1.2),
        ],
        Sign::Pick => vec![
            Line(&[(7.5, 5.5), (2.5, 10.5), (1.5, 11.5)]),
            Line(&[(6.0, 4.0), (9.0, 7.0)]),
            Line(&[(7.5, 5.5), (10.5, 2.5)]),
            Dot(10.3, 2.7, 1.5),
        ],
        Sign::Light => vec![
            Arc(6.5, 5.0, 3.5, 125.0, 415.0),
            Line(&[(4.5, 7.9), (4.5, 9.4), (8.5, 9.4), (8.5, 7.9)]),
            Line(&[(5.3, 11.6), (7.7, 11.6)]),
        ],
        Sign::Sparks => vec![
            Line(&[(5.0, 2.0), (6.0, 5.5), (9.5, 6.5), (6.0, 7.5), (5.0, 11.0), (4.0, 7.5), (0.5, 6.5), (4.0, 5.5), (5.0, 2.0)]),
            Line(&[(10.5, 1.0), (10.5, 4.0)]),
            Line(&[(9.0, 2.5), (12.0, 2.5)]),
            Dot(10.3, 10.3, 0.8),
        ],
        Sign::Line => vec![Line(&[(2.5, 10.5), (10.5, 2.5)]), Dot(2.5, 10.5, 1.4), Dot(10.5, 2.5, 1.4)],
        Sign::Choose => vec![
            Line(&[(1.5, 4.0), (1.5, 1.5), (4.0, 1.5)]),
            Line(&[(9.0, 1.5), (11.5, 1.5), (11.5, 4.0)]),
            Line(&[(11.5, 9.0), (11.5, 11.5), (9.0, 11.5)]),
            Line(&[(4.0, 11.5), (1.5, 11.5), (1.5, 9.0)]),
            Dot(6.5, 6.5, 1.2),
        ],
        Sign::Mirror => vec![
            Line(&[(6.5, 1.0), (6.5, 12.0)]),
            Line(&[(4.5, 3.0), (4.5, 10.0), (0.8, 10.0), (4.5, 3.0)]),
            Full(&[(8.5, 3.0), (12.2, 10.0), (8.5, 10.0)]),
        ],
        Sign::Onion => vec![
            Line(&[(1.5, 1.5), (8.5, 1.5), (8.5, 8.5), (1.5, 8.5), (1.5, 1.5)]),
            Line(&[(10.8, 4.5), (11.5, 4.5), (11.5, 11.5), (4.5, 11.5), (4.5, 10.8)]),
        ],
        Sign::Opened => vec![Line(&[(2.5, 4.5), (6.5, 8.5), (10.5, 4.5)])],
        Sign::Folded => vec![Line(&[(4.5, 2.5), (8.5, 6.5), (4.5, 10.5)])],
        Sign::Pause => vec![Full(&[(3.0, 2.5), (5.2, 2.5), (5.2, 10.5), (3.0, 10.5)]), Full(&[(7.8, 2.5), (10.0, 2.5), (10.0, 10.5), (7.8, 10.5)])],
        Sign::Machine => vec![
            circle(3.3, 3.3, 2.0),
            circle(9.7, 9.7, 2.0),
            Line(&[(5.8, 3.3), (9.7, 3.3), (9.7, 7.2)]),
            Line(&[(8.0, 5.6), (9.7, 7.2), (11.4, 5.6)]),
        ],
        Sign::Hidden => vec![
            Arc(6.5, 2.0, 6.3, 28.0, 152.0),
            Line(&[(6.5, 8.3), (6.5, 10.8)]),
            Line(&[(3.2, 7.5), (2.0, 9.6)]),
            Line(&[(9.8, 7.5), (11.0, 9.6)]),
        ],
        Sign::Locked => vec![
            Line(&[(2.5, 6.0), (10.5, 6.0), (10.5, 11.5), (2.5, 11.5), (2.5, 6.0)]),
            Line(&[(4.2, 6.0), (4.2, 3.4), (5.2, 1.9), (7.8, 1.9), (8.8, 3.4), (8.8, 6.0)]),
        ],
        Sign::Unlocked => vec![
            Line(&[(2.5, 6.0), (10.5, 6.0), (10.5, 11.5), (2.5, 11.5), (2.5, 6.0)]),
            Line(&[(4.2, 6.0), (4.2, 3.4), (5.2, 1.9), (7.8, 1.9), (8.8, 3.4)]),
        ],
        Sign::Pointer => vec![Line(&[(3.5, 1.5), (3.5, 10.3), (6.0, 8.0), (10.3, 8.0), (3.5, 1.5)])],
        Sign::Move => vec![
            Line(&[(6.5, 1.0), (6.5, 12.0)]),
            Line(&[(1.0, 6.5), (12.0, 6.5)]),
            Line(&[(4.7, 2.8), (6.5, 1.0), (8.3, 2.8)]),
            Line(&[(4.7, 10.2), (6.5, 12.0), (8.3, 10.2)]),
            Line(&[(2.8, 4.7), (1.0, 6.5), (2.8, 8.3)]),
            Line(&[(10.2, 4.7), (12.0, 6.5), (10.2, 8.3)]),
        ],
        Sign::Size => vec![
            Line(&[(1.5, 6.5), (1.5, 11.5), (6.5, 11.5), (6.5, 6.5), (1.5, 6.5)]),
            Line(&[(7.5, 5.5), (11.5, 1.5)]),
            Line(&[(7.5, 1.5), (11.5, 1.5), (11.5, 5.5)]),
        ],
        Sign::Slant => vec![Line(&[(4.5, 2.5), (12.0, 2.5), (8.5, 10.5), (1.0, 10.5), (4.5, 2.5)])],
        Sign::Chain => vec![
            Line(&[(5.5, 4.0), (3.5, 4.0), (1.5, 5.2), (1.5, 7.8), (3.5, 9.0), (5.5, 9.0)]),
            Line(&[(7.5, 4.0), (9.5, 4.0), (11.5, 5.2), (11.5, 7.8), (9.5, 9.0), (7.5, 9.0)]),
            Line(&[(4.5, 6.5), (8.5, 6.5)]),
        ],
        Sign::Front => vec![
            Full(&[(1.5, 1.5), (8.0, 1.5), (8.0, 8.0), (1.5, 8.0)]),
            Line(&[(10.0, 5.0), (11.5, 5.0), (11.5, 11.5), (5.0, 11.5), (5.0, 10.0)]),
        ],
        Sign::Gear => vec![
            circle(6.5, 6.5, 3.6),
            Dot(6.5, 6.5, 1.0),
            Line(&[(10.10, 6.50), (11.70, 6.50)]),
            Line(&[(9.05, 9.05), (10.18, 10.18)]),
            Line(&[(6.50, 10.10), (6.50, 11.70)]),
            Line(&[(3.95, 9.05), (2.82, 10.18)]),
            Line(&[(2.90, 6.50), (1.30, 6.50)]),
            Line(&[(3.95, 3.95), (2.82, 2.82)]),
            Line(&[(6.50, 2.90), (6.50, 1.30)]),
            Line(&[(9.05, 3.95), (10.18, 2.82)]),
        ],
        Sign::Magnet => vec![
            Line(&[(2.5, 2.0), (2.5, 6.5)]),
            Line(&[(10.5, 2.0), (10.5, 6.5)]),
            Arc(6.5, 6.5, 4.0, 0.0, 180.0),
            Line(&[(1.2, 4.2), (3.8, 4.2)]),
            Line(&[(9.2, 4.2), (11.8, 4.2)]),
        ],
        Sign::Import => vec![
            Line(&[(1.5, 7.5), (1.5, 11.5), (11.5, 11.5), (11.5, 7.5)]),
            Line(&[(6.5, 1.5), (6.5, 8.5)]),
            Line(&[(3.5, 5.5), (6.5, 8.5), (9.5, 5.5)]),
        ],
        Sign::Package => vec![
            Line(&[(6.5, 1.5), (11.3, 4.0), (11.3, 9.0), (6.5, 11.5), (1.7, 9.0), (1.7, 4.0), (6.5, 1.5)]),
            Line(&[(1.7, 4.0), (6.5, 6.5), (11.3, 4.0)]),
            Line(&[(6.5, 6.5), (6.5, 11.5)]),
        ],
        Sign::Phone => vec![
            Line(&[(3.5, 1.5), (9.5, 1.5), (9.5, 11.5), (3.5, 11.5), (3.5, 1.5)]),
            Line(&[(5.7, 9.6), (7.3, 9.6)]),
        ],
        Sign::Sides => vec![FRAME, Line(&[(4.8, 1.5), (4.8, 11.5)]), Line(&[(8.2, 1.5), (8.2, 11.5)])],
        Sign::Back => vec![Line(&[(5.5, 2.5), (1.5, 6.5), (5.5, 10.5)]), Line(&[(1.5, 6.5), (11.5, 6.5)])],
    }
}

/// How far a place is from a line with these corners.
fn far(points: &[(f32, f32)], (x, y): (f32, f32)) -> f32 {
    let one = |p: &[(f32, f32)]| {
        let ((ax, ay), (bx, by)) = (p[0], p[1]);
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
        (x - ax - dx * t).hypot(y - ay - dy * t)
    };
    points.windows(2).map(one).fold(f32::INFINITY, f32::min)
}

fn inside(points: &[(f32, f32)], (x, y): (f32, f32)) -> bool {
    let mut inside = false;
    for i in 0..points.len() {
        let ((ax, ay), (bx, by)) = (points[i], points[(i + 1) % points.len()]);
        if (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax) {
            inside = !inside;
        }
    }
    inside
}

/// How much of every pixel the sign covers, from 0 to 1. It is `size` pixels wide and high.
pub fn paint(sign: Sign, size: u32, scale: f32) -> Vec<f32> {
    let point = BIG / size as f32;
    // Lines of small signs must not become too thin to see.
    let half = (THICK * scale * 0.5).max(0.5);
    let made = strokes(sign);
    let lines: Vec<Vec<(f32, f32)>> = made
        .iter()
        .map(|s| match s {
            Line(points) => points.to_vec(),
            Full(points) => points.iter().chain(&points[..1]).copied().collect(),
            Arc(x, y, r, from, to) => {
                let on = |i: i32| (from + (to - from) * i as f32 / 40.0).to_radians().sin_cos();
                (0..=40).map(on).map(|(sin, cos)| (x + cos * r, y + sin * r)).collect()
            }
            Dot(x, y, _) => vec![(*x, *y), (*x, *y)],
        })
        .collect();
    (0..size * size)
        .map(|i| {
            let at = (((i % size) as f32 + 0.5) * point, ((i / size) as f32 + 0.5) * point);
            let cover = made.iter().zip(&lines).map(|(stroke, line)| {
                let far = far(line, at) / point;
                match stroke {
                    Full(points) => if inside(points, at) { far + 0.5 } else { 0.5 - far },
                    Dot(_, _, r) => r / point - far + 0.5,
                    _ => half - far + 0.5,
                }
            });
            cover.fold(0.0, f32::max).clamp(0.0, 1.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_are_sharp_and_stay_inside() {
        let plus = paint(Sign::Plus, 13, 1.0);
        assert!(plus[6 * 13 + 6] == 1.0 && plus[6 * 13 + 3] == 1.0 && plus[4 * 13 + 3] == 0.0);
        let little = paint(Sign::Plus, 9, 1.0);
        assert!(little[4 * 9 + 4] == 1.0 && little[4 * 9 + 3] == 1.0 && little[2 * 9 + 2] == 0.0);
        let play = paint(Sign::Play, 26, 2.0);
        assert!(play[13 * 26 + 10] == 1.0 && play[13 * 26 + 2] == 0.0);
    }
}
