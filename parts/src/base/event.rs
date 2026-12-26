//! 部品に届く操作と、部品から出る通知（FD-01、FD-02、FD-06〜FD-09）

use crate::base::words::Word;
use volund::view::Point;
pub use volund::view::piece::Key;

/// 一緒に押しているキー
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub cmd: bool,
}
impl Mods {
    pub const NONE: Mods = Mods { shift: false, ctrl: false, alt: false, cmd: false };
    pub const SHIFT: Mods = Mods { shift: true, ..Mods::NONE };
    pub const ALT: Mods = Mods { alt: true, ..Mods::NONE };
    pub const CTRL: Mods = Mods { ctrl: true, ..Mods::NONE };
    /// Windows と Linux は Ctrl、macOS は Cmd
    pub fn main(self) -> bool {
        self.ctrl || self.cmd
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Button {
    #[default]
    Left,
    Right,
    Middle,
}

/// 届く操作 1 つ。場所は 100% のときの画素
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Over(Point),
    Down {
        at: Point,
        button: Button,
        taps: u32,
    },
    Move(Point),
    Up(Point),
    Leave,
    /// 1 目盛りが 1
    Wheel {
        at: Point,
        turn: Point,
    },
    /// 2 本指で広げる。1 が変化なし
    Pinch {
        at: Point,
        by: f32,
    },
    Key(Key),
    /// 変換が確定した文字
    Text(String),
    /// 変換中の文字。空なら変換が終わった
    Compose(String),
    /// パソコンからファイルを引いてきた。`drop` で落とす
    Files {
        at: Point,
        names: Vec<String>,
        drop: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub input: Input,
    pub mods: Mods,
}

/// 部品の値
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    On(bool),
    Pick(usize),
    Text(String),
    /// 始まりと終わり、または横と縦
    Pair(f64, f64),
}

/// 何が起きたか
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// つかんだ。ここから `Done` か `Cancel` までが、取り消しの 1 回分
    Grab,
    Change(Value),
    Done,
    /// Esc で取りやめた。値はつかむ前に戻っている
    Cancel,
    /// 押して離した
    Press,
    /// 右クリックか長押し
    Menu,
    /// 引いてきた物を落とした
    Drop(Load),
}

/// 部品から出る通知。`name` は部品の中の操作できる物の名前（英語）、`at` はその番号
#[derive(Clone, Debug, PartialEq)]
pub struct Say {
    pub name: &'static str,
    pub at: usize,
    pub act: Act,
}

/// 引いて運ぶ物、写した物（FD-07、FD-08）
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Load {
    /// "file"、"text"、"clip"、"note"、"point"、"device" など
    pub kind: &'static str,
    pub what: String,
    pub at: usize,
}
impl Load {
    pub fn new(kind: &'static str, what: impl Into<String>, at: usize) -> Self {
        Load { kind, what: what.into(), at }
    }
}

/// 操作できる物の役割。読み上げと、キーの受け方が決まる（FD-14）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// 押す物
    Press,
    /// 入り切り
    Toggle,
    /// 値を引いて動かす物
    Drag,
    /// ホイールでも動く値（つまみ、フェーダー、数値）
    Dial,
    /// 文字を打つ所
    Field,
    /// スクロールする面。キーの対象にならない
    Scroll,
    /// 落とす場所。キーの対象にならない
    Drop,
    /// 欄の下に出る候補の行。キーの対象にならないので、上下キーと Enter は欄の側で受け取る
    Row,
    /// 後ろを押せなくする幕。キーの対象にならない
    Shut,
}
impl Role {
    pub fn focuses(self) -> bool {
        !matches!(self, Role::Scroll | Role::Drop | Role::Row | Role::Shut)
    }
    pub fn drags(self) -> bool {
        matches!(self, Role::Drag | Role::Dial)
    }
}

/// ポインターの絵（CO）
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cursor {
    #[default]
    Arrow,
    Finger,
    Open,
    Closed,
    Sides,
    UpDown,
    Length,
    Repeat,
    Stretch,
    FadeIn,
    FadeOut,
    Cross,
    Scissors,
    Pencil,
    Eraser,
    Zoom,
    Turn,
    Ride,
    No,
    Wait,
    Text,
}

/// 画面にある操作できる物
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: u64,
    pub name: Word,
    pub at: usize,
    pub role: Role,
    /// 部品全体の座標。見えている所だけ
    pub area: volund::view::Area,
    /// 切り抜く前の所
    pub full: volund::view::Area,
    pub layer: u8,
    pub off: bool,
    /// スクロールする面の中にある
    pub inside: bool,
    /// 読み上げる値
    pub value: String,
    /// 落とせる物の種類（`Role::Drop` だけ）
    pub takes: &'static [&'static str],
}
