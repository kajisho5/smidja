//! どの部品からも使う操作部品。`Ui` のメソッドとして置く

mod key;
mod list;
mod panel;
mod scroll;
mod text;
mod time;
mod turn;

pub use key::Face;
pub use list::{Cell, Col, Listed, Picks, Table};
pub use panel::{Item, MenuItem};
pub use time::Time;

/// 動ける範囲の細い線と、値の太い線
pub const THIN: f32 = 1.2;
pub const BOLD: f32 = 5.0;
/// 1 行の高さ、操作部品の標準の高さ
pub const LINE: f32 = 28.0;
