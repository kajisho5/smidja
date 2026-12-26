//! 部品の土台（FD）

pub mod ctrl;
pub mod event;
pub mod ink;
pub mod part;
pub mod signs;
pub mod song;
pub mod ui;
pub mod value;
pub mod words;

/// 部品を書くときに使う物を全部
pub mod prelude {
    pub use crate::base::ctrl::{BOLD, Cell, Col, Face, Item, LINE, Listed, MenuItem, Picks, THIN, Table, Time};
    pub use crate::base::event::*;
    pub use crate::base::ink::Place;
    pub use crate::base::part::{Entry, Kind, Part, Rig, rig};
    pub use crate::base::signs::Sign;
    pub use crate::base::song;
    pub use crate::base::ui::{Hand, Text, Ui, wrap};
    pub use crate::base::value::{self, Curve, Range, Show};
    pub use crate::base::words::{Lang, Word, same};
    pub use crate::catalog;
    pub use volund::view::motion::{mix, span};
    pub use volund::view::sheet::{ALARM, FAINT, GROUND, HINT, INK, MARKS, NAME, PLAIN, SOFT, Shade, Side, TITLE, UNIT, VALUE, wide};
    pub use volund::view::{Area, Point, Type, at};
}
