//! Breakout rooms and the whiteboard of a call for the apps
//! (hearth-core-talk breakouts.rs and board.rs): the plan the app follows
//! (moving to its room with a new token and the same key), and the board
//! the app shows, fed the room's data channel packets as they come.

use hearth_core_talk as core_talk;
use std::sync::Mutex;

/// The plan of a call's breakout rooms as this device sees it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BreakoutPlan {
    /// The call is split now.
    pub open: bool,
    /// How many breakout rooms (0: never split).
    pub rooms: u32,
    /// The room this person belongs in (0: the main room).
    pub room: u32,
    /// When everyone comes back (Unix ms), if timed.
    pub ends_at_ms: Option<i64>,
    /// Moves on with every change.
    pub version: i64,
    /// This person hosts the call and may end it for everyone.
    pub host: bool,
}

impl From<core_talk::Breakouts> for BreakoutPlan {
    fn from(b: core_talk::Breakouts) -> Self {
        BreakoutPlan {
            open: b.open,
            rooms: b.rooms,
            room: b.room,
            ends_at_ms: b.ends_at_ms,
            version: b.version,
            host: b.host,
        }
    }
}

/// LiveKit's address and a token for one of the call's rooms.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CallRoomTicket {
    /// LiveKit's address.
    pub url: String,
    /// LiveKit's token for the room.
    pub token: String,
}

/// One point of a line or stroke, on the board.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct BoardPoint {
    /// Across, board units (a point's, or a shape's left edge).
    pub x: f64,
    /// Down, board units (a point's, or a shape's top edge).
    pub y: f64,
}

/// One shape to draw, in board units.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BoardShape {
    /// "rectangle", "ellipse", "diamond", "line", "arrow", "freedraw", "text".
    pub kind: String,
    /// Across, board units (a point's, or a shape's left edge).
    pub x: f64,
    /// Down, board units (a point's, or a shape's top edge).
    pub y: f64,
    /// Width, board units.
    pub width: f64,
    /// Height, board units.
    pub height: f64,
    /// Turned about its centre, radians.
    pub angle: f64,
    /// "#rrggbb", "" for none.
    pub stroke: String,
    /// "#rrggbb", "" for none.
    pub fill: String,
    /// The line's width, board units.
    pub stroke_width: f64,
    /// A line's, an arrow's or a stroke's points, on the board.
    pub points: Vec<BoardPoint>,
    /// A text's words ("" for other shapes).
    pub text: String,
    /// A text's size, board units.
    pub font_size: f64,
}

/// The board: its shapes in drawing order and the box they fill.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BoardScene {
    /// The shapes, in drawing order.
    pub shapes: Vec<BoardShape>,
    /// The box the shapes fill: its left,
    pub min_x: f64,
    /// top,
    pub min_y: f64,
    /// right
    pub max_x: f64,
    /// and bottom (all 0 when empty).
    pub max_y: f64,
    /// Someone in the room opened the board.
    pub shown: bool,
}

impl From<core_talk::BoardScene> for BoardScene {
    fn from(s: core_talk::BoardScene) -> Self {
        BoardScene {
            shapes: s
                .shapes
                .into_iter()
                .map(|x| BoardShape {
                    kind: x.kind,
                    x: x.x,
                    y: x.y,
                    width: x.width,
                    height: x.height,
                    angle: x.angle,
                    stroke: x.stroke,
                    fill: x.fill,
                    stroke_width: x.stroke_width,
                    points: x.points.into_iter().map(|p| BoardPoint { x: p.x, y: p.y }).collect(),
                    text: x.text,
                    font_size: x.font_size,
                })
                .collect(),
            min_x: s.min_x,
            min_y: s.min_y,
            max_x: s.max_x,
            max_y: s.max_y,
            shown: s.shown,
        }
    }
}

/// One room's whiteboard: a new one for each room the app is in.
#[derive(uniffi::Object)]
pub struct CallBoard {
    inner: Mutex<core_talk::Board>,
}

impl Default for CallBoard {
    fn default() -> Self {
        CallBoard { inner: Mutex::new(core_talk::Board::new()) }
    }
}

#[uniffi::export]
impl CallBoard {
    /// An empty board.
    #[uniffi::constructor]
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes a packet of the room's data channel on the board's topic;
    /// true when the board changed.
    pub fn take(&self, data: Vec<u8>) -> bool {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take(&data)
    }

    /// What to draw.
    pub fn scene(&self) -> BoardScene {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).scene().into()
    }
}

/// The packet that asks a room for its board, sent on coming into it.
#[uniffi::export]
pub fn board_ask() -> Vec<u8> {
    core_talk::board::ask()
}

/// A host's broadcast's words, or None for anything else.
#[uniffi::export]
pub fn breakout_said(data: Vec<u8>) -> Option<String> {
    core_talk::breakouts::said(&data)
}
