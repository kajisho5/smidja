//! CT 基本の操作部品

use crate::base::prelude::*;
use std::f32::consts::TAU;

catalog! {
    "CT-01" ["Knob", "つまみ"] => {
        ["One-sided", "片側"] => rig(Knob::new(["Mix", "ミックス"], value::PERCENT, 0.4)),
        ["Two-sided", "左右対称"] => rig(Knob::new(["Gain", "ゲイン"], value::GAIN, 4.5)),
        ["Stepped", "段階"] => rig(Knob::new(["Octave", "オクターブ"], Range::steps(-3.0, 3.0, 0.0, 1.0, Show::Signed(0, "oct")), 1.0)),
        ["Endless", "無限回転"] => rig(Endless { turn: 2.35 }),
    }
    "CT-02" ["Small knob", "小型つまみ"] => {
        ["24", "直径24"] => rig(Dial { size: 24.0, v: 800.0 }),
        ["32", "32"] => rig(Dial { size: 32.0, v: 2_400.0 }),
        ["40", "40"] => rig(Dial { size: 40.0, v: 160.0 }),
    }
    "CT-03" ["Modulated knob", "モジュレーション付きつまみ"] => {
        ["Amount on the rim", "外周に変化量"] => rig(Moved { v: 0.45, by: vec![0.25], on: true }),
        ["Several sources", "複数の割り当て"] => rig(Moved { v: 0.5, by: vec![0.3, -0.18, 0.1], on: true }),
    }
    "CT-04" ["Double knob", "二重つまみ"] => {
        ["Outer and inner", "外側と内側"] => rig(Double { names: [["Freq", "周波数"], ["Q", "Q"]], ranges: [value::HERTZ, Range::log(0.1, 20.0, 1.0, Show::Plain(2, ""))], v: [1200.0, 1.4] }),
        ["Coarse and fine", "粗調整と微調整"] => rig(Double { names: [["Coarse", "粗調整"], ["Fine", "微調整"]], ranges: [value::SEMI, value::CENTS], v: [7.0, -12.0] }),
    }
    "CT-05" ["Fader", "縦フェーダー"] => {
        ["120", "長さ120"] => rig(Fader { long: 120.0, v: -6.0, stretch: false }),
        ["200", "200"] => rig(Fader { long: 200.0, v: 0.0, stretch: false }),
        ["320", "320"] => rig(Fader { long: 320.0, v: -14.0, stretch: false }),
        ["Any length", "可変"] => rig(Fader { long: 160.0, v: -3.0, stretch: true }),
    }
    "CT-06" ["Slider", "横スライダー"] => {
        ["Standard", "標準"] => rig(Slider { name: ["Send", "センド"], range: value::LEVEL, v: -12.0, small: false }),
        ["Small", "小型"] => rig(Slider { name: ["Send", "センド"], range: value::LEVEL, v: -6.0, small: true }),
        ["Two-sided", "左右対称"] => rig(Slider { name: ["Pan", "パン"], range: value::PAN, v: -0.35, small: false }),
    }
    "CT-07" ["Range slider", "範囲スライダー"] => {
        ["Both ends", "両端"] => rig(Between { from: 180.0, to: 6_000.0 }),
        ["Move by the middle", "中央をつかんで移動"] => rig(Between { from: 400.0, to: 2_000.0 }).pull("Range", 0, 30.0, 0.0),
    }
    "CT-08" ["XY pad", "XYパッド"] => {
        ["One point", "1点"] => rig(Pad { points: vec![(0.35, 0.6)], trail: vec![], record: None }),
        ["Several points", "複数点"] => rig(Pad { points: vec![(0.2, 0.3), (0.55, 0.75), (0.8, 0.4)], trail: vec![], record: None }),
        ["Recorded path", "軌跡の記録"] => rig(Pad { points: vec![(0.5, 0.5)], trail: (0..90).map(|i| { let t = i as f32 / 90.0 * TAU; (0.5 + 0.33 * t.sin(), 0.5 + 0.3 * (t * 2.0).sin()) }).collect(), record: Some(false) }),
    }
    "CT-09" ["Bendable slider", "曲げられる曲線スライダー"] => {
        ["Speed", "速さ"] => rig(Bend { name: ["Speed", "速さ"], v: 0.7, bend: -0.5 }),
        ["Sensitivity", "感度"] => rig(Bend { name: ["Touch", "感度"], v: 0.9, bend: 0.45 }),
        ["Curve", "カーブ"] => rig(Bend { name: ["Curve", "カーブ"], v: 1.0, bend: 0.8 }),
    }
    "CT-10" ["Button", "押しボタン"] => {
        ["Main", "主"] => rig(Button1 { kind: 0, asked: false, done: false }),
        ["Second", "副"] => rig(Button1 { kind: 1, asked: false, done: false }),
        ["Words only", "文字だけ"] => rig(Button1 { kind: 2, asked: false, done: false }),
        ["Dangerous", "危険な操作"] => rig(Button1 { kind: 3, asked: true, done: false }),
    }
    "CT-11" ["Icon button", "アイコンボタン"] => {
        ["24", "24"] => rig(Icons { size: 24.0 }),
        ["32", "32"] => rig(Icons { size: 32.0 }),
        ["40", "40"] => rig(Icons { size: 40.0 }).over(92.0, 40.0).wait(0.8),
    }
    "CT-12" ["On/off button", "入り切りボタン"] => {
        ["Words", "文字"] => rig(OnOff { kind: 0, on: [true, false] }),
        ["Icon", "アイコン"] => rig(OnOff { kind: 1, on: [true, false] }),
        ["With a lamp", "ランプ付き"] => rig(OnOff { kind: 2, on: [true, false] }),
    }
    "CT-13" ["Hold button", "押している間だけのボタン"] => {
        ["Listen", "試聴"] => rig(Hold { name: ["Listen", "試聴"], sign: Sign::Listen, on: false }),
        ["Bypass for now", "一時バイパス"] => rig(Hold { name: ["Bypass", "バイパス"], sign: Sign::Power, on: false }).down(60.0, 24.0).wait(0.3),
    }
    "CT-14" ["Switch", "トグルスイッチ"] => {
        ["Standard", "標準"] => rig(Switches { small: false, on: [true, false, true] }),
        ["Small", "小型"] => rig(Switches { small: true, on: [false, true, false] }),
    }
    "CT-15" ["Checkbox", "チェックボックス"] => {
        ["On", "オン"] => rig(Checks { on: [true, true, true], tree: false }),
        ["Off", "オフ"] => rig(Checks { on: [false, false, false], tree: false }),
        ["Some", "一部だけ"] => rig(Checks { on: [true, false, true], tree: true }),
    }
    "CT-16" ["Radio buttons", "ラジオボタン"] => {
        ["Down", "縦"] => rig(Radio { tall: true, pick: 1 }),
        ["Across", "横"] => rig(Radio { tall: false, pick: 0 }),
    }
    "CT-17" ["Split button", "分割ボタン"] => {
        ["2 to 6 parts", "2〜6個"] => rig(Split { parts: vec!["1/4".into(), "1/8".into(), "1/16".into(), "1/32".into()], pick: 2 }),
        ["Icons and words", "アイコンと文字"] => rig(Split { parts: vec![Sign::Select.into(), Sign::Pencil.into(), Sign::Cut.into(), ["Auto", "自動"].into()], pick: 0 }),
    }
    "CT-18" ["Drop-down", "ドロップダウン"] => {
        ["Words", "文字"] => rig(Drop::words()).press("Output", 0),
        ["With icons", "アイコン付き"] => rig(Drop::icons()).press("Track type", 0),
        ["In groups", "分類付き"] => rig(Drop::groups()).press("Input", 0),
    }
    "CT-19" ["Pick by typing", "検索付きの選択欄"] => {
        ["Plug-ins", "プラグイン"] => rig(Finder::new(0, "co")),
        ["Parameters", "パラメータ"] => rig(Finder::new(1, "f")),
        ["Outputs", "出力先"] => rig(Finder::new(2, "")),
    }
    "CT-20" ["Number", "数値入力"] => {
        ["Whole", "整数"] => rig(Number { name: ["Bars", "小節"], range: Range::steps(1.0, 999.0, 8.0, 1.0, Show::Plain(0, "")), v: 16.0 }),
        ["Decimal", "小数"] => rig(Number { name: ["Ratio", "比"], range: Range::new(1.0, 20.0, 4.0, Show::Plain(2, "")), v: 3.25 }),
        ["With a unit", "単位付き"] => rig(Number { name: ["Tempo", "テンポ"], range: value::TEMPO, v: 128.0 }).twice(110.0, 24.0).typed("120*2/3"),
    }
    "CT-21" ["Number with steps", "増減ボタン付き数値"] => {
        ["By one", "1ずつ"] => rig(Steps { name: ["Semitones", "半音"], range: value::SEMI, v: 5.0, jump: 1.0, wait: 0.0 }),
        ["Bigger steps", "大きな刻み"] => rig(Steps { name: ["Size", "サイズ"], range: Range::steps(32.0, 2048.0, 256.0, 32.0, Show::Plain(0, "")), v: 512.0, jump: 4.0, wait: 0.0 }),
    }
    "CT-22" ["Text", "文字入力"] => {
        ["One line", "1行"] => rig(Line { text: "Blue hour".into() }).press("Song name", 0),
        ["Several lines", "複数行"] => rig(Lines { text: "Verse is too dry.\nTry the short room.".into(), at: 2 }),
        ["Rename in place", "その場で改名"] => rig(Rename { names: ["Kick".into(), "Snare".into(), "Hats".into()], going: None }).twice(70.0, 44.0),
    }
    "CT-23" ["Search", "検索欄"] => {
        ["With filters", "絞り込み条件付き"] => rig(Search::new("bass", [true, false, false])),
        ["With history", "履歴付き"] => rig(Search::new("", [false; 3])).press("Search", 0),
        ["AND", "AND"] => rig(Search::new("warm AND pad", [false; 3])),
        ["OR", "OR"] => rig(Search::new("kick OR snare", [false; 3])),
        ["NOT", "NOT"] => rig(Search::new("bass NOT sub", [false; 3])),
        ["Suggestions", "入力中の候補"] => rig(Search::new("", [false; 3])).press("Search", 0).typed("sn"),
        ["Clear all", "一括解除"] => rig(Search::new("deep", [true, false, true])),
    }
    "CT-24" ["Tags", "タグ"] => {
        ["Choose", "選択"] => rig(Tags::new(&[0, 2])),
        ["Take off", "解除"] => rig(Tags::new(&[0, 2])).press("Tag", 2),
        ["Add", "追加"] => rig(Tags::new(&[1])).press("New tag", 0).typed("Vinyl"),
        ["Parent and child", "親子"] => rig(Tags { tree: true, ..Tags::new(&[3]) }),
        ["Some have it", "一部だけ付いた状態"] => rig(Tags { some: vec![1, 4], ..Tags::new(&[0]) }),
    }
    "CT-25" ["Track colours", "色選び"] => {
        ["16 shades", "トラック色16色"] => rig(Shades { pick: 9, mode: 0, own: 0.4, done: vec![] }),
        ["Any shade", "自由な色"] => rig(Shades { pick: 16, mode: 1, own: 0.62, done: vec![] }),
        ["Sets", "色の組"] => rig(Shades { pick: 2, mode: 2, own: 0.4, done: vec![] }),
        ["Gradient", "グラデーション"] => rig(Shades { pick: 14, mode: 3, own: 0.4, done: vec![] }),
        ["Paint several in turn", "複数へ順に塗る"] => rig(Shades { pick: 5, mode: 4, own: 0.4, done: vec![3, 4] }),
    }
    "CT-26" ["Change many at once", "複数の値の一括編集"] => {
        ["By the same amount", "相対"] => rig(Many { v: vec![-12.0, -6.0, -9.0, -3.0], how: 0 }),
        ["To the same value", "絶対"] => rig(Many { v: vec![-12.0, -6.0, -9.0, -3.0], how: 1 }),
        ["Move the average", "平均を動かす"] => rig(Many { v: vec![-12.0, -6.0, -9.0, -3.0], how: 2 }),
        ["Spread out", "幅を広げる"] => rig(Many { v: vec![-12.0, -6.0, -9.0, -3.0], how: 3 }),
    }
    "CT-27" ["Scales", "値の目盛り"] => {
        ["dB", "dB"] => rig(Scale { kind: 0, at: 0.6 }),
        ["Frequency", "周波数"] => rig(Scale { kind: 1, at: 0.55 }),
        ["Time", "時間"] => rig(Scale { kind: 2, at: 0.4 }),
        ["Percent", "割合"] => rig(Scale { kind: 3, at: 0.7 }),
        ["Pitch", "音程"] => rig(Scale { kind: 4, at: 0.5 }),
    }
    "CT-28" ["Table", "並べ替えできる表"] => {
        ["Sort", "列の並べ替え"] => rig(Rows { table: rows().sorted(3, true).pick(2), menu: None, search: false }),
        ["Column width", "幅"] => rig(Rows { table: rows().pick(0), menu: None, search: false }).pull("Column width", 2, 34.0, 0.0),
        ["Columns to show", "出す列"] => rig(Rows { table: rows().pick(1), menu: Some(at(180.0, 14.0)), search: false }),
        ["Filter", "絞り込み"] => rig(Rows { table: Table { find: "a".into(), ..rows() }, menu: None, search: true }),
    }
    "CT-29" ["Digit by digit", "桁ごとに動かす数値"] => {
        ["Bars and beats", "小節と拍"] => rig(Digits { kind: 0, v: [17, 3, 2, 0] }),
        ["Clock", "時刻"] => rig(Digits { kind: 1, v: [0, 2, 33, 63] }),
        ["Frames", "コマ数"] => rig(Digits { kind: 2, v: [1, 0, 12, 23] }),
    }
    "CT-30" ["Grid of crossings", "交点を押す格子"] => {
        ["Routing", "つなぎ"] => rig(Cross::new(0)),
        ["Linking", "連動"] => rig(Cross::new(1)),
        ["Export", "書き出し"] => rig(Cross::new(2)),
        ["Ports", "端子の対応"] => rig(Cross::new(3)),
    }
    "CT-31" ["Swipe to switch many", "なぞって連続切り替え"] => {
        ["Mute", "ミュート"] => rig(Swipe::new(["Mute", "ミュート"], "M".into(), 0b0011_1000)),
        ["Solo", "ソロ"] => rig(Swipe::new(["Solo", "ソロ"], "S".into(), 0b0000_0110)),
        ["Record arm", "録音待機"] => rig(Swipe::new(["Arm", "録音待機"], "R".into(), 0b0110_0000)),
        ["Show", "表示"] => rig(Swipe::new(["Show", "表示"], Sign::Eye.into(), 0b1110_1111)),
    }
    "CT-32" ["Search by rules", "条件を組む検索"] => {
        ["Item", "項目"] => rig(Rules::new(&[(0, 0, 0, "bass")])).press("Item", 0),
        ["Compare", "比較"] => rig(Rules::new(&[(1, 2, 0, "120")])).press("Compare", 0),
        ["Value", "値"] => rig(Rules::new(&[(2, 1, 0, "D minor")])).press("Value", 0),
        ["AND", "AND"] => rig(Rules::new(&[(0, 0, 0, "pad"), (1, 3, 0, "100")])),
        ["OR", "OR"] => rig(Rules::new(&[(0, 0, 0, "pad"), (0, 0, 1, "strings")])),
        ["NOT", "NOT"] => rig(Rules::new(&[(0, 0, 0, "kick"), (3, 0, 2, "loop")])),
    }
    "CT-33" ["Name builder", "名前の組み立て欄"] => {
        ["Song", "曲名"] => rig(Names { parts: vec![0] }),
        ["Track", "トラック名"] => rig(Names { parts: vec![0, 1] }),
        ["Section", "区間"] => rig(Names { parts: vec![0, 2] }),
        ["Number", "番号"] => rig(Names { parts: vec![3, 1] }),
        ["Date", "日付"] => rig(Names { parts: vec![4, 0, 1, 3] }),
    }
    "CT-34" ["Icon picker", "アイコン選び"] => {
        ["Groups", "分類"] => rig(Pictures { group: 1, find: String::new(), pick: 5, own: false }),
        ["Search", "検索"] => rig(Pictures { group: 0, find: "p".into(), pick: 0, own: false }),
        ["Own picture", "自作の画像"] => rig(Pictures { group: 2, find: String::new(), pick: 0, own: true }),
    }
}

// ---- つまみ ----

#[derive(Clone)]
pub struct Knob {
    pub name: Word,
    pub range: Range,
    pub v: f32,
}
impl Knob {
    pub fn new(name: Word, range: Range, v: f32) -> Self {
        Knob { name, range, v }
    }
}
impl Part for Knob {
    fn size(&self) -> (f32, f32) {
        (114.0, 130.0)
    }
    fn least(&self) -> (f32, f32) {
        (72.0, 86.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        let area = ui.area();
        ui.knob(self.name, area.center(area.w().min(114.0) - 16.0, area.h().min(130.0) - 12.0), &self.range, &mut self.v);
    }
}

/// 端のない回転。何周でも回り、回した量だけを知らせる
#[derive(Clone)]
pub struct Endless {
    pub turn: f32,
}
impl Part for Endless {
    fn size(&self) -> (f32, f32) {
        (114.0, 130.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        const NAME_: Word = ["Browse", "選ぶ"];
        let mid = at(ui.area().mid().x, 56.0);
        let hand = ui.hand(NAME_, Area::of(mid.x - 48.0, 8.0, 96.0, 118.0), Role::Dial);
        let fine = if hand.mods.shift { 0.125 } else { 1.0 };
        let by = (hand.by.x * 0.35 - hand.by.y) / 200.0 * fine + (hand.nudge.x - hand.nudge.y + hand.turn.x - hand.turn.y) / 24.0;
        if by != 0.0 {
            self.turn += by;
            ui.change(NAME_, Value::Number(f64::from(self.turn)));
        }
        let step = (self.turn * 24.0).round() as i32;
        ui.value(step.to_string());
        ui.arc(mid, 46.0, 0.0, 1.0, THIN, FAINT);
        let turn = ui.ease("turn", self.turn, 0.03);
        for i in 0..24 {
            let t = i as f32 / 24.0 + turn;
            let (sin, cos) = (t * TAU).sin_cos();
            ui.line(at(mid.x + sin * 38.0, mid.y - cos * 38.0), at(mid.x + sin * 42.0, mid.y - cos * 42.0), 1.2, HINT);
        }
        ui.arc(mid, 46.0, turn - 0.06, turn + 0.06, if hand.held { 8.0 } else { 6.5 }, INK);
        ui.text(step.to_string().replace('-', "−"), at(mid.x, mid.y + 9.5), VALUE, INK, Side::Middle);
        ui.text(NAME_, at(mid.x, 121.0), NAME, INK, Side::Middle);
        ui.focus_mark(&hand, Area::of(4.0, 108.0, 100.0, 18.0));
    }
}

#[derive(Clone)]
pub struct Dial {
    pub size: f32,
    pub v: f32,
}
impl Part for Dial {
    fn size(&self) -> (f32, f32) {
        (self.size + 60.0, self.size + 32.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        let mid = ui.area().mid();
        ui.dial(["Cutoff", "カットオフ"], Area::of(mid.x - self.size * 0.5 - 26.0, mid.y - self.size * 0.5 - 12.0, self.size + 52.0, self.size + 23.0), &value::HERTZ, &mut self.v);
    }
}

/// 今の値は太い線、揺れている今の値は点、揺れる範囲は外側の弧
#[derive(Clone)]
pub struct Moved {
    pub v: f32,
    /// 割り当てごとの変化量
    pub by: Vec<f32>,
    pub on: bool,
}
impl Part for Moved {
    fn size(&self) -> (f32, f32) {
        (154.0, 156.0 + 22.0 * self.by.len() as f32)
    }
    fn live(&self) -> bool {
        self.on
    }
    fn show(&mut self, ui: &mut Ui) {
        let mid = at(ui.area().mid().x, 66.0);
        ui.knob(["Cutoff", "カットオフ"], Area::of(mid.x - 49.0, mid.y - 46.5, 98.0, 122.0), &value::PERCENT, &mut self.v);
        let time = ui.time as f32;
        let mut now = self.v;
        for (i, by) in self.by.iter().enumerate() {
            let r = 53.0 + 4.0 * i as f32;
            let end = (self.v + by).clamp(0.0, 1.0);
            ui.ring(mid, r, self.v.min(end), self.v.max(end), 2.0, INK.times(0.8 - 0.2 * i as f32));
            now += by * (0.5 + 0.5 * (time * (1.7 + i as f32) + i as f32).sin());
        }
        let turn = (now.clamp(0.0, 1.0) - 0.5) * 0.75;
        let (sin, cos) = (turn * TAU).sin_cos();
        ui.knot(at(mid.x + sin * 42.5, mid.y - cos * 42.5), 5.0, INK);
        const FROM: [Word; 3] = [["LFO 1", "LFO 1"], ["Envelope", "エンベロープ"], ["Velocity", "ベロシティ"]];
        let area = ui.area();
        for (i, by) in self.by.iter_mut().enumerate() {
            let row = Area::of(14.0, 150.0 + 22.0 * i as f32, area.w() - 28.0, 22.0);
            ui.fit(FROM[i], row.left(76.0).0, UNIT, SOFT, Side::Left);
            ui.scope(i, |ui| ui.number_as(["Amount", "変化量"], row.right(46.0).0, &Range::new(-1.0, 1.0, 0.0, Show::Percent), by, UNIT, Side::Right));
        }
    }
}

#[derive(Clone)]
pub struct Double {
    /// 外側、内側
    pub names: [Word; 2],
    pub ranges: [Range; 2],
    pub v: [f32; 2],
}
impl Part for Double {
    fn size(&self) -> (f32, f32) {
        (150.0, 158.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        let mid = at(ui.area().mid().x, 58.0);
        for (i, r) in [46.0, 28.0].into_iter().enumerate() {
            let (name, range) = (self.names[i], self.ranges[i]);
            let hand = ui.hand(name, Area::of(mid.x - r - 3.0, mid.y - r - 3.0, r * 2.0 + 6.0, r * 2.0 + 6.0), Role::Dial);
            ui.move_value(name, &hand, &range, &mut self.v[i], at(0.35, -1.0), 200.0);
            let (from, to) = ui.stretch(name, &range, self.v[i]);
            ui.ring(mid, r, 0.0, 1.0, THIN, FAINT);
            ui.ring(mid, r, from.max(0.0), to.min(1.0), if hand.held { 8.0 } else { 6.5 } - 1.5 * i as f32, INK);
            if hand.focus && ui.ring_shown() {
                ui.dot(at(mid.x, mid.y + r * 0.9), 3.0, INK);
            }
            let y = 122.0 + 18.0 * i as f32;
            ui.text(name, at(14.0, y), UNIT, SOFT, Side::Left);
            ui.text(range.text(self.v[i]), at(ui.area().x1 - 14.0, y), UNIT, INK, Side::Right);
        }
    }
}

// ---- 線 ----

#[derive(Clone)]
pub struct Fader {
    pub long: f32,
    pub v: f32,
    /// 置いた高さに合わせて伸びる
    pub stretch: bool,
}
impl Part for Fader {
    fn size(&self) -> (f32, f32) {
        (112.0, self.long + 62.0)
    }
    fn least(&self) -> (f32, f32) {
        if self.stretch { (112.0, 142.0) } else { self.size() }
    }
    fn show(&mut self, ui: &mut Ui) {
        let area = ui.area();
        let long = if self.stretch { area.h() - 62.0 } else { self.long };
        ui.fader(["Volume", "音量"], Area::of(16.0, 20.0, 36.0, long), &value::LEVEL, &mut self.v);
        ui.level_marks(Area::of(60.0, 20.0, 40.0, long));
        ui.number_as(["Volume number", "音量の数値"], Area::of(12.0, 20.0 + long + 12.0, 88.0, 24.0), &value::LEVEL, &mut self.v, UNIT, Side::Middle);
    }
}

#[derive(Clone)]
pub struct Slider {
    pub name: Word,
    pub range: Range,
    pub v: f32,
    pub small: bool,
}
impl Part for Slider {
    fn size(&self) -> (f32, f32) {
        if self.small { (130.0, 24.0) } else { (240.0, 58.0) }
    }
    fn least(&self) -> (f32, f32) {
        if self.small { (80.0, 24.0) } else { (150.0, 58.0) }
    }
    fn show(&mut self, ui: &mut Ui) {
        let area = ui.area().inset(12.0, 4.0);
        if self.small {
            ui.slide(self.name, area, &self.range, &mut self.v);
        } else {
            let (top, line) = area.top(24.0);
            ui.label(self.name, top);
            ui.fit(self.range.text(self.v), top, UNIT, INK, Side::Right);
            ui.slide(self.name, line, &self.range, &mut self.v);
        }
    }
}

#[derive(Clone)]
pub struct Between {
    pub from: f32,
    pub to: f32,
}
impl Part for Between {
    fn size(&self) -> (f32, f32) {
        (280.0, 66.0)
    }
    fn least(&self) -> (f32, f32) {
        (180.0, 66.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        let area = ui.area().inset(20.0, 0.0);
        let (range, y) = (value::HERTZ, 24.0);
        let x = |v: f32| area.x0 + area.w() * range.place(v);
        let (a, b) = (x(self.from), x(self.to));
        let middle = ui.hand(["Range", "範囲"], Area { x0: a + 6.0, x1: (b - 6.0).max(a + 7.0), y0: y - 12.0, y1: y + 12.0 }, Role::Drag);
        let low = ui.hand(["Low end", "下の端"], Area { x0: a - 10.0, x1: a + 6.0, y0: y - 12.0, y1: y + 12.0 }, Role::Drag);
        let high = ui.hand(["High end", "上の端"], Area { x0: b - 6.0, x1: b + 10.0, y0: y - 12.0, y1: y + 12.0 }, Role::Drag);
        let before = (self.from, self.to);
        let by = |hand: &Hand| hand.by.x / area.w() * if hand.mods.shift { 0.125 } else { 1.0 } + (hand.nudge.x - hand.nudge.y) * 0.01;
        let (mut p, mut q) = (range.place(self.from), range.place(self.to));
        let both = by(&middle).clamp(-p, 1.0 - q);
        // 2 つの端は入れ替わらない
        p = (p + by(&low)).clamp(0.0, q - 0.01) + both;
        q = (q + by(&high)).clamp(p + 0.01, 1.0) + both;
        if by(&middle) + by(&low) + by(&high) != 0.0 {
            (self.from, self.to) = (range.at(p), range.at(q));
        }
        if (self.from, self.to) != before {
            ui.change(["Range", "範囲"], Value::Pair(f64::from(self.from), f64::from(self.to)));
        }
        if low.over || high.over {
            ui.cursor = Cursor::Sides;
        }
        let (a, b) = (x(self.from), x(self.to));
        ui.line(at(area.x0, y), at(area.x1, y), THIN, FAINT);
        ui.line(at(a, y), at(b, y), if middle.held || middle.focus { 8.0 } else { BOLD }, INK);
        for (x, hand) in [(a, low), (b, high)] {
            let high = if hand.held || hand.focus { 11.0 } else { 8.0 };
            ui.line(at(x, y - high), at(x, y + high), 3.0, INK);
        }
        ui.text(range.text(self.from), at(area.x0, 56.0), UNIT, INK, Side::Left);
        ui.text(range.text(self.to), at(area.x1, 56.0), UNIT, INK, Side::Right);
    }
}

#[derive(Clone)]
pub struct Pad {
    /// 右と上が 1
    pub points: Vec<(f32, f32)>,
    pub trail: Vec<(f32, f32)>,
    /// 軌跡の再生。None なら軌跡を使わない
    pub record: Option<bool>,
}
impl Part for Pad {
    fn size(&self) -> (f32, f32) {
        (204.0, if self.record.is_some() { 262.0 } else { 226.0 })
    }
    fn live(&self) -> bool {
        self.record == Some(true)
    }
    fn show(&mut self, ui: &mut Ui) {
        const POINT: Word = ["Point", "点"];
        let area = Area::of(14.0, 14.0, ui.area().w() - 28.0, ui.area().h() - if self.record.is_some() { 82.0 } else { 46.0 });
        ui.frame(area, THIN, FAINT);
        if self.record == Some(true) && !self.trail.is_empty() {
            self.points[0] = self.trail[(ui.time * 30.0) as usize % self.trail.len()];
        }
        ui.path(self.trail.iter().map(|p| area.at(p.0, 1.0 - p.1)), 1.5, FAINT);
        let one = self.points.len() == 1;
        let mut now = 0;
        for (i, point) in self.points.iter_mut().enumerate() {
            let p = area.at(point.0, 1.0 - point.1);
            let hand = ui.scope(i, |ui| ui.hand(POINT, if one { area } else { Area::of(p.x - 12.0, p.y - 12.0, 24.0, 24.0) }, Role::Drag));
            let step = if hand.mods.shift { 0.002 } else { 0.01 };
            let mut to = (point.0 + hand.by.x / area.w() + hand.nudge.x * step, point.1 - hand.by.y / area.h() - hand.nudge.y * step);
            if hand.grab && one && !hand.twice {
                to = ((hand.at.x - area.x0) / area.w(), 1.0 - (hand.at.y - area.y0) / area.h());
            }
            if hand.twice || hand.delete {
                to = (0.5, 0.5);
            }
            to = (to.0.clamp(0.0, 1.0), to.1.clamp(0.0, 1.0));
            if to != *point {
                *point = to;
                ui.scope(i, |ui| ui.change(POINT, Value::Pair(f64::from(to.0), f64::from(to.1))));
            }
            let p = area.at(point.0, 1.0 - point.1);
            if one || hand.held || hand.focus {
                now = i;
                ui.line(at(p.x, area.y0), at(p.x, area.y1), 1.0, HINT);
                ui.line(at(area.x0, p.y), at(area.x1, p.y), 1.0, HINT);
            }
            ui.knot(p, if hand.held || hand.focus { 9.0 } else { 7.0 }, INK);
        }
        let (x, y) = self.points[now];
        let foot = area.y1 + 21.0;
        ui.text(format!("X {}", value::PERCENT.text(x)), at(area.x0, foot), UNIT, INK, Side::Left);
        ui.text(format!("Y {}", value::PERCENT.text(y)), at(area.x1, foot), UNIT, INK, Side::Right);
        if let Some(on) = &mut self.record {
            ui.key(["Play the path", "軌跡を再生"], Area::of(area.x0, foot + 10.0, area.w(), 28.0), ["Play path", "軌跡を再生"], on);
        }
    }
}

/// 横に引くと値、縦に引くと曲がり
#[derive(Clone)]
pub struct Bend {
    pub name: Word,
    pub v: f32,
    /// −1〜1
    pub bend: f32,
}
impl Part for Bend {
    fn size(&self) -> (f32, f32) {
        (190.0, 118.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        let area = Area::of(16.0, 16.0, ui.area().w() - 32.0, 64.0);
        let hand = ui.hand(self.name, area.grown(6.0), Role::Drag);
        let before = (self.v, self.bend);
        let fine = if hand.mods.shift { 0.125 } else { 1.0 };
        self.v = (self.v + hand.by.x / area.w() * fine + hand.nudge.x * 0.01).clamp(0.0, 1.0);
        self.bend = (self.bend - hand.by.y / 80.0 * fine - hand.nudge.y * 0.02).clamp(-1.0, 1.0);
        if hand.twice || hand.delete {
            self.bend = 0.0;
        }
        if before != (self.v, self.bend) {
            ui.change(self.name, Value::Pair(f64::from(self.v), f64::from(self.bend)));
        }
        let power = 6.0_f32.powf(self.bend);
        let y = |t: f32| t.powf(power);
        ui.line(at(area.x0, area.y1), at(area.x1, area.y1), THIN, HINT);
        ui.path((0..=48).map(|i| i as f32 / 48.0).map(|t| area.at(t, 1.0 - y(t))), THIN, FAINT);
        let end = self.v.max(0.01);
        ui.path((0..=48).map(|i| i as f32 / 48.0 * end).map(|t| area.at(t, 1.0 - y(t))), if hand.held { 7.0 } else { BOLD }, INK);
        ui.knot(area.at(self.v, 1.0 - y(self.v)), 7.0, INK);
        let foot = Area::of(16.0, 90.0, area.w(), 20.0);
        ui.label(self.name, foot);
        ui.fit(value::PERCENT.text(self.v), foot, UNIT, INK, Side::Right);
        ui.focus_mark(&hand, foot.grown(6.0));
    }
}

// ---- 押す物 ----

#[derive(Clone)]
pub struct Button1 {
    /// 主、副、文字だけ、危険
    pub kind: usize,
    pub asked: bool,
    pub done: bool,
}
impl Part for Button1 {
    fn size(&self) -> (f32, f32) {
        if self.kind == 3 { (340.0, 200.0) } else { (156.0, 56.0) }
    }
    fn show(&mut self, ui: &mut Ui) {
        let one = Area::of(14.0, 12.0, 128.0, 32.0);
        match self.kind {
            0 => {
                ui.main(["Export", "書き出す"], one, ["Export", "書き出す"]);
            }
            1 => {
                ui.push(["Cancel", "キャンセル"], one, ["Cancel", "キャンセル"]);
            }
            2 => {
                let hand = ui.hand(["More", "詳しく"], one, Role::Press);
                let word = ["Show more", "詳しく見る"];
                ui.fit(word, one, NAME, if hand.held { SOFT } else { INK }, Side::Left);
                if hand.over || hand.focus {
                    let long = wide(&word.text(ui.lang), NAME);
                    ui.line(at(one.x0, one.y1 - 7.0), at(one.x0 + long, one.y1 - 7.0), THIN, INK);
                    ui.cursor = Cursor::Finger;
                }
            }
            _ => {
                if ui.push(["Delete track", "トラックを削除"], Area::of(14.0, 12.0, 150.0, 32.0), ["Delete track…", "トラックを削除…"]) {
                    self.asked = true;
                }
                if self.asked {
                    let whole = ui.whole();
                    let mut out = None;
                    ui.above(|ui| {
                        ui.hand(["Behind", "後ろ"], whole, Role::Shut);
                        out = ui.dialog(["Delete “Room”?", "「Room」を削除しますか？"], whole.inset(2.0, 2.0), &[["Delete", "削除する"], ["Keep it", "残す"]], |ui, area| {
                            ui.lines(["Its 4 clips go too. You can undo this.", "クリップ 4 個も消えます。後から取り消せます。"], area, PLAIN, SOFT);
                        });
                    });
                    if let Some(i) = out {
                        (self.asked, self.done) = (false, i == 0);
                    }
                }
                if self.done {
                    ui.small(["Deleted", "削除しました"], Area::of(176.0, 12.0, 140.0, 32.0), Side::Left);
                }
            }
        }
    }
}

#[derive(Clone)]
pub struct Icons {
    pub size: f32,
}
impl Part for Icons {
    fn size(&self) -> (f32, f32) {
        (self.size * 4.0 + 58.0, self.size + 58.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        for (i, sign) in [Sign::Undo, Sign::Copy, Sign::Folder, Sign::Trash].into_iter().enumerate() {
            let one = Area::of(14.0 + (self.size + 10.0) * i as f32, 14.0, self.size, self.size);
            let hand = ui.push_hand(sign.name(), one, sign);
            // 0.5 秒待ってから、意味を吹き出しで出す
            let wait = ui.scope(i, |ui| ui.ease("tip", if hand.over && !hand.held { 1.0 } else { 0.0 }, 0.12));
            if hand.over && wait > 0.9 {
                ui.tip(sign.name(), at(one.mid().x, one.y1 + 8.0));
            }
        }
    }
}

#[derive(Clone)]
pub struct OnOff {
    /// 文字、アイコン、ランプ付き
    pub kind: usize,
    pub on: [bool; 2],
}
impl Part for OnOff {
    fn size(&self) -> (f32, f32) {
        ([204.0, 116.0, 232.0][self.kind], 56.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        let items: [(Word, Sign); 2] = [(["Loop", "ループ"], Sign::Loop), (["Click", "クリック"], Sign::Click)];
        for (i, (name, sign)) in items.into_iter().enumerate() {
            let area = Area::of(14.0, 12.0, ui.area().w() - 28.0, 32.0).column(i, 2, 8.0);
            let on = &mut self.on[i];
            match self.kind {
                0 => {
                    ui.key(name, area, name, on);
                }
                1 => {
                    ui.key(name, area, sign, on);
                }
                _ => {
                    let hand = ui.hand(name, area, Role::Toggle);
                    if hand.tap {
                        *on ^= true;
                        ui.change(name, Value::On(*on));
                    }
                    ui.value(if *on { ["on", "オン"] } else { ["off", "オフ"] });
                    let r = ui.ease(name[0], if *on { 5.0 } else { 0.0 }, 0.03);
                    ui.arc(at(area.x0 + 10.0, area.mid().y), 5.5, 0.0, 1.0, 1.5, INK);
                    ui.dot(at(area.x0 + 10.0, area.mid().y), r, INK);
                    ui.fit(name, area.left(24.0).1, NAME, if *on { INK } else { SOFT }, Side::Left);
                    ui.line(at(area.x0, area.y1 - 1.0), at(area.x1, area.y1 - 1.0), if hand.over { 2.5 } else { THIN }, FAINT);
                    ui.focus_mark(&hand, area.grown(5.0));
                }
            }
        }
    }
}

/// 離すと必ず戻る
#[derive(Clone)]
pub struct Hold {
    pub name: Word,
    pub sign: Sign,
    pub on: bool,
}
impl Part for Hold {
    fn size(&self) -> (f32, f32) {
        (148.0, 50.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        let area = Area::of(12.0, 8.0, ui.area().w() - 24.0, 34.0);
        let hand = ui.hand(self.name, area, Role::Press);
        let on = hand.held && hand.over;
        if on != self.on {
            self.on = on;
            ui.change(self.name, Value::On(on));
        }
        let lit = ui.swing("lit", f32::from(on));
        let (sign, name) = (self.sign, self.name);
        ui.poured(area, lit, INK, |ui, shade| {
            ui.sign(sign, at(area.x0 + 20.0, area.mid().y), 7.0, shade);
            ui.fit(name, area.left(38.0).1, NAME, shade, Side::Left);
        });
        ui.focus_mark(&hand, area.grown(5.0));
    }
}

#[derive(Clone)]
pub struct Switches {
    pub small: bool,
    pub on: [bool; 3],
}
impl Part for Switches {
    fn size(&self) -> (f32, f32) {
        if self.small { (160.0, 80.0) } else { (250.0, 112.0) }
    }
    fn show(&mut self, ui: &mut Ui) {
        const NAMES: [Word; 3] = [["Auto save", "自動保存"], ["Snap", "スナップ"], ["Follow", "追従"]];
        let (high, how) = if self.small { (22.0, UNIT) } else { (32.0, NAME) };
        let area = ui.area();
        for (i, name) in NAMES.into_iter().enumerate() {
            let row = Area::of(14.0, 7.0 + high * i as f32, area.w() - 28.0, high);
            ui.fit(name, row, how, INK, Side::Left);
            ui.switch(name, row.right(26.0).0, &mut self.on[i]);
        }
    }
}

#[derive(Clone)]
pub struct Checks {
    pub on: [bool; 3],
    /// 上に、全部をまとめる印を付ける
    pub tree: bool,
}
impl Part for Checks {
    fn size(&self) -> (f32, f32) {
        (170.0, 126.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        const NAMES: [Word; 3] = [["Kick", "キック"], ["Snare", "スネア"], ["Hats", "ハイハット"]];
        let count = self.on.iter().filter(|on| **on).count();
        let mut all = count == 3;
        let row = |i: usize, x: f32| Area::of(12.0 + x, 7.0 + 28.0 * i as f32, 140.0 - x, 28.0);
        let head: Word = if self.tree { ["Drums", "ドラム"] } else { ["All", "全部"] };
        if ui.check(head, row(0, 0.0).left(24.0).0, &mut all, count > 0 && count < 3) {
            self.on = [all; 3];
        }
        ui.label(head, row(0, 28.0));
        for (i, name) in NAMES.into_iter().enumerate() {
            ui.check(name, row(i + 1, 20.0).left(24.0).0, &mut self.on[i], false);
            ui.label(name, row(i + 1, 48.0));
        }
    }
}

#[derive(Clone)]
pub struct Radio {
    pub tall: bool,
    pub pick: usize,
}
impl Part for Radio {
    fn size(&self) -> (f32, f32) {
        if self.tall { (180.0, 100.0) } else { (420.0, 44.0) }
    }
    fn show(&mut self, ui: &mut Ui) {
        const NAMES: [Word; 3] = [["Before fader", "フェーダーの前"], ["After fader", "フェーダーの後"], ["After pan", "パンの後"]];
        let area = ui.area().inset(12.0, 8.0);
        for (i, name) in NAMES.into_iter().enumerate() {
            let one = if self.tall { area.row(i, 3, 0.0) } else { area.column(i, 3, 4.0) };
            if ui.radio(name, one, self.pick == i) && self.pick != i {
                self.pick = i;
                ui.change(["Send point", "送る位置"], Value::Pick(i));
            }
        }
    }
}

#[derive(Clone)]
pub struct Split {
    pub parts: Vec<Face>,
    pub pick: usize,
}
impl Part for Split {
    fn size(&self) -> (f32, f32) {
        (56.0 * self.parts.len() as f32 + 24.0, 54.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        const PART: Word = ["Part", "区分"];
        let area = ui.area().inset(12.0, 11.0);
        for (i, face) in self.parts.iter().enumerate() {
            let one = area.column(i, self.parts.len(), 2.0);
            let mut on = self.pick == i;
            ui.scope(i, |ui| {
                if ui.key(PART, one, face.clone(), &mut on) {
                    self.pick = i;
                }
            });
        }
    }
}

// ---- 選ぶ物 ----

#[derive(Clone)]
pub struct Drop {
    pub name: Word,
    pub items: Vec<(Option<Sign>, Word)>,
    /// 分類の見出しにする行
    pub heads: Vec<usize>,
    pub pick: usize,
    pub open: bool,
    pub find: String,
}
impl Drop {
    fn new(name: Word, items: Vec<(Option<Sign>, Word)>, pick: usize) -> Self {
        Drop { name, items, heads: vec![], pick, open: false, find: String::new() }
    }
    pub fn words() -> Self {
        Drop::new(["Output", "出力"], vec![(None, ["Main", "メイン"]), (None, ["Drums", "ドラム"]), (None, ["Headphones", "ヘッドホン"]), (None, ["None", "なし"])], 0)
    }
    pub fn icons() -> Self {
        Drop::new(["Track type", "トラックの種類"], [Sign::Audio, Sign::Instrument, Sign::Midi, Sign::Bus, Sign::Folder].map(|sign| (Some(sign), sign.name())).to_vec(), 1)
    }
    pub fn groups() -> Self {
        let names: [Word; 12] = [
            ["Interface", "音声機器"], ["Input 1", "入力 1"], ["Input 2", "入力 2"], ["Input 1 + 2", "入力 1＋2"], ["Input 3", "入力 3"], ["Input 4", "入力 4"], ["Input 3 + 4", "入力 3＋4"],
            ["Tracks", "トラック"], ["Kick", "キック"], ["Bass", "ベース"], ["Voice", "ボーカル"], ["Room", "ルーム"],
        ];
        Drop { heads: vec![0, 7], ..Drop::new(["Input", "入力"], names.map(|name| (None, name)).to_vec(), 3) }
    }
}
impl Part for Drop {
    fn size(&self) -> (f32, f32) {
        (232.0, 60.0 + (self.items.len() as f32 * 26.0).min(230.0) + if self.items.len() > 10 { 46.0 } else { 18.0 })
    }
    fn show(&mut self, ui: &mut Ui) {
        let area = Area::of(14.0, 22.0, ui.area().w() - 28.0, 28.0);
        ui.small(self.name, Area::of(14.0, 6.0, 200.0, 16.0), Side::Left);
        let hand = ui.hand(self.name, area, Role::Drag);
        let (sign, name) = self.items[self.pick];
        ui.value(name);
        let usable: Vec<usize> = (0..self.items.len()).filter(|i| !self.heads.contains(i)).collect();
        let step = hand.nudge.y + hand.nudge.x;
        if step != 0.0 {
            let now = usable.iter().position(|&i| i == self.pick).unwrap_or(0) as f32;
            self.pick = usable[(now + step).clamp(0.0, usable.len() as f32 - 1.0) as usize];
            ui.change(self.name, Value::Pick(self.pick));
        }
        if hand.tap {
            self.open ^= true;
        }
        let text = if let Some(sign) = sign {
            ui.sign(sign, at(area.x0 + 9.0, area.mid().y), 7.0, INK);
            area.left(26.0).1
        } else {
            area
        };
        ui.fit(name, text.right(20.0).1, NAME, INK, Side::Left);
        ui.sign(if self.open { Sign::Up } else { Sign::Down }, at(area.x1 - 8.0, area.mid().y), 4.0, INK);
        ui.line(at(area.x0, area.y1 - 1.5), at(area.x1, area.y1 - 1.5), if self.open { 3.0 } else { 1.0 }, if self.open { INK } else { FAINT });
        ui.focus_mark(&hand, area.grown(5.0));
        if !self.open {
            return;
        }
        let whole = ui.whole();
        ui.above(|ui| {
            // 欄そのものは、もう一度押すと閉じる
            if ui.hand(["Close", "閉じる"], whole, Role::Shut).grab || ui.hit(Key::Escape) {
                self.open = false;
            }
            let list = Area { y0: area.y1 + 4.0, y1: whole.y1 - 6.0, x0: 6.0, x1: whole.x1 - 6.0 };
            ui.sheet(list);
            // 項目が 10 個を超えたら検索欄を出す
            let body = if self.items.len() > 10 {
                let (top, rest) = list.top(32.0);
                ui.search(["Find", "探す"], top.inset(8.0, 3.0), &mut self.find);
                rest
            } else {
                list
            };
            let find = self.find.to_lowercase();
            let lang = ui.lang;
            let shown: Vec<usize> = (0..self.items.len()).filter(|&i| find.is_empty() || (!self.heads.contains(&i) && self.items[i].1.text(lang).to_lowercase().contains(&find))).collect();
            ui.scroll(["Items", "項目"], body.inset(1.0, 3.0), (body.w() - 16.0, 26.0 * shown.len() as f32), |ui| {
                for (n, &i) in shown.iter().enumerate() {
                    let row = Area::of(0.0, 26.0 * n as f32, body.w() - if self.items.len() > 9 { 18.0 } else { 2.0 }, 26.0);
                    let (sign, name) = self.items[i];
                    if self.heads.contains(&i) {
                        ui.fit(name, row.inset(10.0, 0.0), UNIT, SOFT, Side::Left);
                        continue;
                    }
                    let hand = ui.scope(i, |ui| ui.hand(["Item", "項目"], row, Role::Press));
                    ui.value(name);
                    let lit = hand.over || hand.focus;
                    if lit || i == self.pick {
                        ui.block(row, if lit { INK } else { INK.times(0.13) });
                    }
                    let ink = if lit { GROUND } else { INK };
                    let x = if self.heads.is_empty() { 10.0 } else { 22.0 };
                    if let Some(sign) = sign {
                        ui.sign(sign, at(x + 7.0, row.mid().y), 7.0, ink);
                    }
                    ui.fit(name, row.left(x + if sign.is_some() { 24.0 } else { 0.0 }).1, PLAIN, ink, Side::Left);
                    if hand.tap {
                        (self.pick, self.open) = (i, false);
                        ui.change(self.name, Value::Pick(i));
                    }
                }
            });
        });
    }
}

/// 打つたびに候補を絞る
#[derive(Clone)]
pub struct Finder {
    pub kind: usize,
    pub find: String,
    pub picks: Picks,
    pub chosen: Option<usize>,
}
const FOUND: [&[(&str, Word)]; 3] = [
    &[("Compressor", ["Dynamics", "音量"]), ("Comb filter", ["Filter", "フィルター"]), ("Convolution", ["Reverb", "残響"]), ("Chorus", ["Modulation", "揺らぎ"]), ("Delay", ["Delay", "ディレイ"]), ("EQ", ["Filter", "フィルター"]), ("Gate", ["Dynamics", "音量"])],
    &[("Filter cutoff", ["Synth", "シンセ"]), ("Filter resonance", ["Synth", "シンセ"]), ("Feedback", ["Delay", "ディレイ"]), ("Fine tune", ["Synth", "シンセ"]), ("Attack", ["Compressor", "コンプレッサー"]), ("Mix", ["Reverb", "残響"])],
    &[("Main", ["Stereo", "ステレオ"]), ("Drums", ["Bus", "バス"]), ("Voices", ["Bus", "バス"]), ("Headphones", ["Outputs 3 + 4", "出力 3＋4"]), ("Outputs 5 + 6", ["Interface", "音声機器"])],
];
impl Finder {
    pub fn new(kind: usize, find: &str) -> Self {
        Finder { kind, find: find.into(), picks: Picks::one(0), chosen: None }
    }
}
impl Part for Finder {
    fn size(&self) -> (f32, f32) {
        (270.0, 236.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        const NAMES: [Word; 3] = [["Plug-in", "プラグイン"], ["Parameter", "パラメータ"], ["Output", "出力先"]];
        let all = FOUND[self.kind];
        let area = ui.area().inset(12.0, 8.0);
        let (top, body) = area.top(32.0);
        // 前の回に選んだ物は、絞り込みが変わったら先頭へ
        if ui.search(NAMES[self.kind], top.inset(0.0, 2.0), &mut self.find) {
            self.picks = Picks::one(0);
        }
        let find = self.find.to_lowercase();
        let shown: Vec<usize> = (0..all.len()).filter(|&i| all[i].0.to_lowercase().split_whitespace().any(|word| word.starts_with(&find)) || find.is_empty()).collect();
        if shown.is_empty() {
            ui.small(["Nothing found", "見つかりません"], body, Side::Middle);
            return;
        }
        let list = ui.list(["Found", "候補"], body.top(8.0).1.bottom(26.0).1, 26.0, shown.len(), &mut self.picks, |ui, i, row| {
            let (name, group) = all[shown[i]];
            let row = row.inset(10.0, 0.0);
            ui.fit(name, row, PLAIN, INK, Side::Left);
            ui.fit(group, row, UNIT, SOFT, Side::Right);
        });
        if let Some(i) = list.opened {
            self.chosen = shown.get(i).copied();
        }
        if let Some(i) = self.chosen {
            ui.small([format!("Chosen: {}", all[i].0), format!("選んだ物：{}", all[i].0)][ui.lang as usize].as_str(), body.bottom(20.0).0, Side::Left);
        }
    }
}

// ---- 打つ物 ----

#[derive(Clone)]
pub struct Number {
    pub name: Word,
    pub range: Range,
    pub v: f32,
}
impl Part for Number {
    fn size(&self) -> (f32, f32) {
        (180.0, 48.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        let row = ui.area().inset(12.0, 10.0);
        ui.label(self.name, row.left(68.0).0);
        ui.number(self.name, row.left(70.0).1, &self.range, &mut self.v);
    }
}

/// 押し続けると連続で変わる
#[derive(Clone)]
pub struct Steps {
    pub name: Word,
    pub range: Range,
    pub v: f32,
    /// 1 回で動く段の数
    pub jump: f32,
    /// 押し続けている秒数
    pub wait: f32,
}
impl Part for Steps {
    fn size(&self) -> (f32, f32) {
        (220.0, 48.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        let row = ui.area().inset(12.0, 10.0);
        ui.label(self.name, row.left(72.0).0);
        let body = row.left(74.0).1;
        let (less, body) = body.left(26.0);
        let (more, body) = body.right(26.0);
        let mut any = false;
        for (area, sign, by) in [(less, Sign::Less, -1.0), (more, Sign::Add, 1.0)] {
            let hand = ui.push_hand([["Less", "減らす"], ["More", "増やす"]][usize::from(by > 0.0)], area, sign);
            let mut go = hand.grab || (hand.tap && !hand.done);
            if hand.held && hand.over {
                any = true;
                self.wait += ui.dt;
                ui.again();
                // 0.4 秒待ってから、1 秒に 12 回
                if self.wait > 0.4 + 1.0 / 12.0 {
                    self.wait = 0.4;
                    go = true;
                }
            }
            if go {
                self.v = self.range.nudge(self.v, by * self.jump, false);
                ui.change(self.name, Value::Number(f64::from(self.v)));
            }
        }
        if !any {
            self.wait = 0.0;
        }
        ui.number_as(self.name, body.inset(4.0, 0.0), &self.range, &mut self.v, NAME, Side::Middle);
    }
}

#[derive(Clone)]
pub struct Line {
    pub text: String,
}
impl Part for Line {
    fn size(&self) -> (f32, f32) {
        (230.0, 60.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        let area = ui.area().inset(14.0, 6.0);
        ui.small(["Song name", "曲名"], area.top(16.0).0, Side::Left);
        ui.field(["Song name", "曲名"], area.top(18.0).1, &mut self.text, ["Untitled", "無題"]);
    }
}

/// 複数行。Enter で行を足す。上下キーで行を移る
#[derive(Clone)]
pub struct Lines {
    pub text: String,
    /// 打つ場所（文字の数）
    pub at: usize,
}
impl Part for Lines {
    fn size(&self) -> (f32, f32) {
        (250.0, 126.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        const NOTE: Word = ["Notes", "メモ"];
        let area = ui.area().inset(12.0, 10.0);
        let hand = ui.hand(NOTE, area, Role::Field);
        if hand.over {
            ui.cursor = Cursor::Text;
        }
        let inner = area.inset(10.0, 8.0);
        let chars: Vec<char> = self.text.chars().collect();
        self.at = self.at.min(chars.len());
        // 折り返した行ごとの、始まりの文字
        let mut starts = vec![0];
        let mut from = 0;
        for i in 0..=chars.len() {
            if i == chars.len() || chars[i] == '\n' {
                let line: String = chars[from..i].iter().collect();
                let mut n = from;
                for part in wrap(&line, PLAIN, inner.w()).iter().take(200) {
                    if n > from {
                        starts.push(n);
                    }
                    n += part.chars().count();
                    while n < i && chars[n] == ' ' {
                        n += 1;
                    }
                }
                if i < chars.len() {
                    starts.push(i + 1);
                }
                from = i + 1;
            }
        }
        let end_of = |row: usize| starts.get(row + 1).map_or(chars.len(), |next| if chars[next - 1] == '\n' { next - 1 } else { *next });
        let x_of = |row: usize, at: usize| if at <= starts[row] { 0.0 } else { wide(&chars[starts[row]..at].iter().collect::<String>(), PLAIN) };
        let near = |row: usize, x: f32| (starts[row]..=end_of(row)).min_by(|&a, &b| (x_of(row, a) - x).abs().total_cmp(&(x_of(row, b) - x).abs())).unwrap_or(starts[row]);
        let row = starts.iter().rposition(|&start| start <= self.at).unwrap_or(0);
        if hand.grab {
            let row = (((hand.at.y - inner.y0) / 20.0).max(0.0) as usize).min(starts.len() - 1);
            self.at = near(row, hand.at.x - inner.x0);
        }
        if hand.focus && let Some(Event { input, mods }) = ui.event().cloned() {
            let put = |chars: &[char], at: usize, new: &str| chars[..at].iter().copied().chain(new.chars()).chain(chars[at..].iter().copied()).collect::<String>();
            let mut new = None;
            let mut used = true;
            match input {
                Input::Key(Key::Enter) => {
                    new = Some(put(&chars, self.at, "\n"));
                    self.at += 1;
                }
                Input::Key(Key::Char(c)) if !mods.main() => {
                    new = Some(put(&chars, self.at, &c.to_string()));
                    self.at += 1;
                }
                Input::Text(text) => {
                    new = Some(put(&chars, self.at, &text));
                    self.at += text.chars().count();
                }
                Input::Key(Key::Backspace) if self.at > 0 => {
                    self.at -= 1;
                    new = Some(chars.iter().enumerate().filter(|(i, _)| *i != self.at).map(|(_, c)| *c).collect());
                }
                Input::Key(Key::Delete) if self.at < chars.len() => new = Some(chars.iter().enumerate().filter(|(i, _)| *i != self.at).map(|(_, c)| *c).collect()),
                Input::Key(Key::Left) => self.at = self.at.saturating_sub(1),
                Input::Key(Key::Right) => self.at = (self.at + 1).min(chars.len()),
                Input::Key(Key::Home) => self.at = starts[row],
                Input::Key(Key::End) => self.at = end_of(row),
                Input::Key(Key::Up) if row > 0 => self.at = near(row - 1, x_of(row, self.at)),
                Input::Key(Key::Down) if row + 1 < starts.len() => self.at = near(row + 1, x_of(row, self.at)),
                _ => used = false,
            }
            if used {
                ui.take();
            }
            if let Some(new) = new {
                self.text = new;
                ui.change(NOTE, Value::Text(self.text.clone()));
                return; // 行の分け方が変わったので、描き直しの回に任せる
            }
        }
        ui.value(self.text.as_str());
        ui.frame(area, THIN, if hand.focus { INK } else { FAINT });
        let row = starts.iter().rposition(|&start| start <= self.at).unwrap_or(0);
        ui.within(area, |ui| {
            let up = (row as f32 * 20.0 + 20.0 - inner.h()).max(0.0);
            for (i, start) in starts.iter().enumerate() {
                let y = inner.y0 + 20.0 * i as f32 - up;
                ui.text(chars[*start..end_of(i)].iter().collect::<String>(), at(inner.x0, y + 15.0), PLAIN, INK, Side::Left);
                if i == row {
                    let x = inner.x0 + x_of(row, self.at);
                    ui.line(at(x, y + 2.0), at(x, y + 19.0), 1.5, if hand.focus { INK } else { HINT });
                }
            }
        });
    }
}

#[derive(Clone)]
pub struct Rename {
    pub names: [String; 3],
    /// 直している行
    pub going: Option<usize>,
}
impl Part for Rename {
    fn size(&self) -> (f32, f32) {
        (180.0, 96.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        for (i, name) in self.names.iter_mut().enumerate() {
            let row = Area::of(12.0, 6.0 + 28.0 * i as f32, 156.0, 28.0);
            ui.scope(i, |ui| {
                if self.going == Some(i) {
                    ui.field(["Track name", "トラック名"], row, name, ["Name", "名前"]);
                    let id = ui.id("Track name");
                    if !ui.is_typing(id) {
                        self.going = None;
                    }
                } else {
                    let hand = ui.hand(["Track", "トラック"], row, Role::Press);
                    ui.value(name.as_str());
                    if hand.over || hand.focus {
                        ui.block(row, INK.times(0.06));
                    }
                    ui.label(name.as_str(), row.inset(4.0, 0.0));
                    // 2 回押しか Enter で始まる
                    if hand.twice || (hand.tap && !hand.done) {
                        self.going = Some(i);
                        ui.type_into("Track name", name);
                    }
                }
            });
        }
    }
}

#[derive(Clone)]
pub struct Search {
    pub text: String,
    /// 種類の絞り込み
    pub on: [bool; 3],
    pub past: Vec<String>,
    pub picks: Picks,
    /// 上下キーで選んでいる候補
    pub hint: Option<usize>,
}
const SOUNDS: [(&str, usize); 11] = [("Bass deep", 0), ("Bass sub", 0), ("Kick deep", 1), ("Kick tight", 1), ("Snare crisp", 1), ("Snare loose", 1), ("Pad warm", 2), ("Pad cold", 2), ("Keys warm", 2), ("Bass loop", 2), ("Snap dry", 1)];
impl Search {
    pub fn new(text: &str, on: [bool; 3]) -> Self {
        Search { text: text.into(), on, past: vec!["warm pad".into(), "kick".into()], picks: Picks::default(), hint: None }
    }
    /// 欄が空なら履歴、打ちかけなら続きの候補
    fn hints(&self) -> Vec<String> {
        if self.text.is_empty() {
            return self.past.clone();
        }
        let half = self.text.to_lowercase();
        let mut hints: Vec<String> = SOUNDS.iter().flat_map(|one| one.0.split(' ')).filter(|word| word.to_lowercase().starts_with(&half) && word.to_lowercase() != half).map(Into::into).collect();
        hints.sort();
        hints.dedup();
        hints
    }
    /// AND・OR・NOT を読む。語だけを並べたら AND
    pub fn fits(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        self.text.split(" OR ").any(|part| {
            let mut not = false;
            part.split_whitespace().filter(|word| *word != "AND").all(|word| {
                if word == "NOT" {
                    not = true;
                    return true;
                }
                name.contains(&word.to_lowercase()) != std::mem::take(&mut not)
            })
        })
    }
}
impl Part for Search {
    fn size(&self) -> (f32, f32) {
        (290.0, 218.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        const FIND: Word = ["Search", "検索"];
        const GROUPS: [Word; 3] = [["Bass", "ベース"], ["Drums", "ドラム"], ["Keys", "鍵盤"]];
        let area = ui.area().inset(12.0, 8.0);
        let (top, rest) = area.top(30.0);
        let id = ui.id("Search");
        // 候補が出ている間、上下キーは候補を選び、Enter で決める
        if ui.is_typing(id) {
            let count = self.hints().len();
            for (key, by) in [(Key::Down, 1), (Key::Up, count.max(1) - 1)] {
                if count > 0 && ui.hit(key) {
                    self.hint = Some(self.hint.map_or(if by == 1 { 0 } else { count - 1 }, |i| (i + by) % count));
                }
            }
            if let Some(i) = self.hint.filter(|_| ui.hit(Key::Enter)) {
                self.text = self.hints()[i.min(count - 1)].clone();
                self.hint = None;
                ui.type_into("Search", &self.text);
                ui.change(FIND, Value::Text(self.text.clone()));
            }
        } else {
            self.hint = None;
        }
        if ui.search(FIND, top, &mut self.text) {
            self.hint = None;
        }
        if ui.combo('f') {
            ui.focus_on(id);
            ui.type_into("Search", &self.text);
        }
        let typing = ui.is_typing(id);
        let (chips, body) = rest.top(38.0);
        for (i, name) in GROUPS.into_iter().enumerate() {
            ui.key(name, chips.inset(0.0, 6.0).left(192.0).0.column(i, 3, 6.0), name, &mut self.on[i]);
        }
        let any = self.on.contains(&true) || !self.text.is_empty();
        if any && ui.push(["Clear all", "すべて解除"], chips.inset(0.0, 6.0).right(66.0).0, ["Clear", "解除"]) {
            (self.on, self.text) = ([false; 3], String::new());
        }
        let shown: Vec<&str> = SOUNDS.iter().filter(|(name, group)| self.fits(name) && (!self.on.contains(&true) || self.on[*group])).map(|one| one.0).collect();
        if shown.is_empty() {
            ui.small(["Nothing found", "見つかりません"], body, Side::Middle);
        } else {
            ui.list(["Results", "結果"], body, 24.0, shown.len(), &mut self.picks, |ui, i, row| ui.fit(shown[i], row.inset(10.0, 0.0), PLAIN, INK, Side::Left));
        }
        // 打っている間は、履歴か候補を下に出す
        let hints = if typing { self.hints() } else { vec![] };
        if !hints.is_empty() {
            let old = self.text.is_empty();
            ui.above(|ui| {
                let list = Area { y0: top.y1 + 2.0, y1: top.y1 + 8.0 + 26.0 * hints.len() as f32, ..top };
                ui.sheet(list);
                for (i, hint) in hints.iter().enumerate() {
                    let row = Area::of(list.x0 + 1.0, list.y0 + 3.0 + 26.0 * i as f32, list.w() - 2.0, 26.0);
                    let hand = ui.scope(i, |ui| ui.hand(["Suggestion", "候補"], row, Role::Row));
                    ui.value(hint.as_str());
                    if hand.over || self.hint == Some(i) {
                        ui.block(row, INK.times(0.13));
                    }
                    ui.sign(if old { Sign::Undo } else { Sign::Search }, at(row.x0 + 14.0, row.mid().y), 5.0, SOFT);
                    ui.fit(hint.as_str(), row.left(30.0).1, PLAIN, INK, Side::Left);
                    if hand.tap {
                        self.text = hint.clone();
                        ui.change(FIND, Value::Text(self.text.clone()));
                    }
                }
            });
        }
    }
}

#[derive(Clone)]
pub struct Tags {
    pub names: Vec<String>,
    pub on: Vec<usize>,
    /// 選んだ物の一部だけに付いている
    pub some: Vec<usize>,
    pub tree: bool,
    pub new: String,
}
impl Tags {
    pub fn new(on: &[usize]) -> Self {
        Tags { names: ["Warm", "Dark", "Loop", "Deep bass", "Dry", "Wide"].map(String::from).to_vec(), on: on.to_vec(), some: vec![], tree: false, new: String::new() }
    }
}
impl Part for Tags {
    fn size(&self) -> (f32, f32) {
        (270.0, if self.tree { 178.0 } else { 146.0 })
    }
    fn show(&mut self, ui: &mut Ui) {
        const TAG: Word = ["Tag", "タグ"];
        let area = ui.area().inset(12.0, 10.0);
        let (mut x, mut y) = (area.x0, area.y0);
        for i in 0..self.names.len() {
            // 親子は、親を見出しにして子を下げる
            if self.tree && i % 3 == 0 {
                if i > 0 {
                    y += 34.0;
                }
                let head: Word = [["Tone", "音色"], ["Use", "使い道"]][i / 3 % 2];
                ui.small(head, Area::of(area.x0, y, 120.0, 20.0), Side::Left);
                (x, y) = (area.x0 + 14.0, y + 22.0);
            }
            let long = wide(&self.names[i], UNIT) + 34.0;
            if x + long > area.x1 {
                (x, y) = (area.x0, y + 32.0);
            }
            let one = Area::of(x, y, long, 26.0);
            x += long + 6.0;
            let name = self.names[i].clone();
            let some = self.some.contains(&i);
            let on = self.on.contains(&i);
            ui.scope(i, |ui| {
                let hand = ui.hand(TAG, one, Role::Toggle);
                ui.value(name.as_str());
                if hand.tap {
                    self.some.retain(|one| *one != i);
                    if on { self.on.retain(|one| *one != i) } else { self.on.push(i) }
                    ui.change(TAG, Value::On(!on));
                }
                let lit = ui.swing("lit", if on { 1.0 } else if some { 0.14 } else { 0.0 });
                ui.poured(one, lit, INK, |ui, shade| {
                    ui.sign(if on { Sign::Close } else if some { Sign::Less } else { Sign::Add }, at(one.x0 + 13.0, one.mid().y - 1.0), 4.0, shade);
                    ui.fit(name.as_str(), Area { x0: one.x0 + 24.0, y1: one.y1 - 2.0, ..one }, UNIT, shade, Side::Left);
                });
                ui.focus_mark(&hand, one.grown(4.0));
            });
        }
        let foot = area.bottom(28.0).0;
        ui.field(["New tag", "新しいタグ"], foot.right(66.0).1, &mut self.new, ["New tag", "新しいタグ"]);
        ui.off(self.new.trim().is_empty(), |ui| {
            if ui.push(["Add tag", "タグを追加"], foot.right(56.0).0, ["Add", "追加"]) {
                self.names.push(std::mem::take(&mut self.new));
                self.on.push(self.names.len() - 1);
            }
        });
    }
}

/// VOLUND の決まりでは色を墨と朱だけにするので、色相の代わりに、濃さと模様の組で 16 通りを見分ける。
/// 色を使うと決めたら、`paint` だけを差し替える
#[derive(Clone)]
pub struct Shades {
    pub pick: usize,
    /// 16 通り、自由、組、グラデーション、順に塗る
    pub mode: usize,
    pub own: f32,
    /// 塗り終えたトラック
    pub done: Vec<usize>,
}
/// トラックの印 1 つ。4 段の濃さ × 4 つの模様
pub fn paint(ui: &mut Ui, area: Area, i: usize) {
    let shade = INK.times([1.0, 0.72, 0.46, 0.26][i % 4]);
    match i / 4 {
        0 => ui.block(area, shade),
        1 => {
            let n = (area.w() / 6.0).max(1.0) as usize;
            (0..n).for_each(|k| ui.block(Area::of(area.x0 + 6.0 * k as f32, area.y0, 3.0, area.h()), shade));
        }
        2 => {
            let n = (area.h() / 6.0).max(1.0) as usize;
            (0..n).for_each(|k| ui.block(Area::of(area.x0, area.y0 + 6.0 * k as f32, area.w(), 3.0), shade));
        }
        _ => {
            ui.frame(area, 2.0, shade);
            ui.block(area.center(area.w() * 0.4, area.h() * 0.4), shade);
        }
    }
}
impl Part for Shades {
    fn size(&self) -> (f32, f32) {
        (272.0, if self.mode == 0 { 152.0 } else { 206.0 })
    }
    fn show(&mut self, ui: &mut Ui) {
        const SHADE: Word = ["Shade", "色"];
        let area = ui.area().inset(14.0, 12.0);
        let grid = Area::of(area.x0, area.y0, 244.0, 128.0);
        for i in 0..16 {
            let one = grid.row(i / 8, 4, 6.0).column(i % 8, 8, 6.0);
            let hand = ui.scope(i, |ui| ui.hand(SHADE, one, Role::Press));
            paint(ui, one.inset(3.0, 3.0), i);
            if hand.over || hand.focus {
                ui.frame(one, 1.0, SOFT);
            }
            if self.pick == i {
                ui.frame(one, 2.0, INK);
            }
            if hand.tap {
                self.pick = i;
                ui.scope(i, |ui| ui.change(SHADE, Value::Pick(i)));
                if self.mode == 4 && self.done.len() < 6 {
                    let next = (0..6).find(|t| !self.done.contains(t)).unwrap_or(0);
                    self.done.push(next);
                }
            }
        }
        let foot = Area { y0: area.y0 + 74.0, ..area };
        let (row, rest) = foot.top(28.0);
        match self.mode {
            0 => {
                ui.push(["Clear shade", "色を外す"], row.left(110.0).0, ["None", "なし"]);
                if ui.push(["More", "ほかの色"], row.left(118.0).1.left(118.0).0, ["More…", "ほかの色…"]) {
                    self.mode = 1;
                }
            }
            1 => {
                ui.label(["Any density", "自由な濃さ"], row);
                if ui.slide(["Own shade", "自由な濃さ"], rest.top(28.0).0.right(60.0).1, &value::PERCENT, &mut self.own) {
                    self.pick = 16;
                }
                ui.block(rest.top(28.0).0.right(44.0).0.inset(0.0, 3.0), INK.times(self.own.max(0.05)));
                ui.text(value::PERCENT.text(self.own), at(area.x0, area.y1 - 10.0), UNIT, SOFT, Side::Left);
            }
            2 => {
                ui.label(["Sets", "組"], row);
                for (n, set) in [[0, 1, 2, 3], [4, 5, 6, 7], [0, 4, 8, 12]].into_iter().enumerate() {
                    let one = rest.top(54.0).0.column(n, 3, 10.0);
                    let hand = ui.scope(n + 20, |ui| ui.hand(["Set", "組"], one, Role::Press));
                    for (k, i) in set.into_iter().enumerate() {
                        paint(ui, one.top(30.0).0.inset(4.0, 4.0).column(k, 4, 2.0), i);
                    }
                    if hand.tap {
                        self.pick = set[0];
                    }
                    let picked = set[0] == self.pick || (n == 0 && self.pick == 2);
                    ui.line(at(one.x0, one.y0 + 36.0), at(one.x1, one.y0 + 36.0), if picked { 4.0 } else { 1.2 }, if picked { INK } else { FAINT });
                }
            }
            3 => {
                ui.label(["From dark to light", "濃い方から薄い方へ"], row);
                let bar = rest.top(26.0).0;
                (0..24).for_each(|i| ui.block(bar.column(i, 24, 1.0), INK.times(1.0 - i as f32 / 23.0 * (1.0 - self.own * 0.5))));
                ui.slide(["Light end", "薄い方の濃さ"], rest.top(34.0).1.top(24.0).0, &value::PERCENT, &mut self.own);
            }
            _ => {
                ui.label(["Tap shades to paint tracks in turn", "押すたびに、次のトラックを塗る"], row);
                for t in 0..6 {
                    let one = rest.top(44.0).0.column(t, 6, 6.0);
                    let at_ = self.done.iter().position(|d| *d == t);
                    ui.text((t + 1).to_string(), at(one.mid().x, one.y0 + 14.0), UNIT, if at_.is_some() { INK } else { SOFT }, Side::Middle);
                    match at_ {
                        Some(n) => paint(ui, one.bottom(20.0).0, (self.pick + n) % 16),
                        None => ui.frame(one.bottom(20.0).0, THIN, FAINT),
                    }
                }
            }
        }
    }
}

/// まとめて動かす。それぞれの値は細い線に残し、まとめた値を太い線で見せる
#[derive(Clone)]
pub struct Many {
    pub v: Vec<f32>,
    /// 相対、絶対、平均、幅
    pub how: usize,
}
impl Part for Many {
    fn size(&self) -> (f32, f32) {
        (300.0, 168.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        const ALL_: Word = ["All volumes", "まとめた音量"];
        let area = ui.area().inset(14.0, 10.0);
        ui.choice(["How", "方法"], area.top(30.0).0, &[["Relative", "相対"], ["Same", "絶対"], ["Average", "平均"], ["Spread", "幅"]], &mut self.how);
        let body = Area { y0: area.y0 + 44.0, ..area };
        let range = value::LEVEL;
        let mean = self.v.iter().sum::<f32>() / self.v.len() as f32;
        let line = body.row(0, 1, 0.0).left(180.0).0;
        let hand = ui.hand(ALL_, line, Role::Dial);
        let by = if hand.held || hand.focus || hand.over { (hand.by.x - hand.by.y) / 6.0 * if hand.mods.shift { 0.125 } else { 1.0 } + hand.nudge.x - hand.nudge.y + hand.turn.x - hand.turn.y } else { 0.0 };
        if by != 0.0 {
            for v in &mut self.v {
                *v = range.clamp(match self.how {
                    0 | 2 => *v + by,
                    1 => mean + by,
                    _ => mean + (*v - mean) * (1.0 + by * 0.05).max(0.0),
                });
            }
            ui.change(ALL_, Value::Number(f64::from(self.v.iter().sum::<f32>() / self.v.len() as f32)));
        }
        let x = |v: f32| line.x0 + 6.0 + (line.w() - 12.0) * range.place(v);
        for (i, v) in self.v.iter().enumerate() {
            let y = line.y0 + 8.0 + 18.0 * i as f32;
            let to = ui.scope(i, |ui| ui.ease("v", x(*v), 0.03));
            ui.line(at(line.x0 + 6.0, y), at(line.x1 - 6.0, y), THIN, HINT);
            ui.line(at(line.x0 + 6.0, y), at(to, y), 3.0, SOFT);
        }
        let mean = self.v.iter().sum::<f32>() / self.v.len() as f32;
        let (low, high) = self.v.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        let y = line.y1 - 14.0;
        ui.line(at(line.x0 + 6.0, y), at(line.x1 - 6.0, y), THIN, FAINT);
        match self.how {
            // 幅は、端から端までを太く
            3 => ui.line(at(x(low), y), at(x(high) + 1.0, y), 6.5, INK),
            2 => ui.line(at(x(mean) - 5.0, y), at(x(mean) + 5.0, y), 14.0, INK),
            _ => ui.line(at(line.x0 + 6.0, y), at(x(mean), y), 6.5, INK),
        }
        let side = body.left(190.0).1;
        let mixed = high - low > 0.05;
        // 値が混ざっているときは、代わりに「複数」
        if mixed && self.how < 2 {
            ui.fit(["Mixed", "複数"], side.top(30.0).0, TITLE, INK, Side::Right);
        } else {
            ui.fit(range.text(if self.how == 3 { high - low } else { mean }), side.top(30.0).0, TITLE, INK, Side::Right);
        }
        ui.small([format!("{} tracks", self.v.len()), format!("{} トラック", self.v.len())][ui.lang as usize].as_str(), Area { y0: side.y0 + 30.0, y1: side.y0 + 50.0, ..side }, Side::Right);
        ui.focus_mark(&hand, line);
    }
}

#[derive(Clone)]
pub struct Scale {
    pub kind: usize,
    pub at: f32,
}
impl Part for Scale {
    fn size(&self) -> (f32, f32) {
        (320.0, 66.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        const PLACE: Word = ["Place", "位置"];
        let area = ui.area().inset(24.0, 0.0);
        let hand = ui.hand(PLACE, Area { y0: 4.0, y1: 34.0, ..area }, Role::Dial);
        let range = [value::LEVEL, value::HERTZ, Range::log(0.001, 1.0, 0.1, Show::Time), value::PERCENT, Range::steps(36.0, 84.0, 60.0, 1.0, Show::Note)][self.kind];
        let mut v = range.at(self.at);
        if ui.move_value(PLACE, &hand, &range, &mut v, at(1.0, 0.0), area.w()) {
            self.at = range.place(v);
        }
        let marks: Vec<f32> = match self.kind {
            0 => vec![-48.0, -24.0, -12.0, -6.0, 0.0, 6.0, 12.0],
            1 => vec![20.0, 100.0, 1000.0, 10_000.0],
            2 => vec![0.001, 0.01, 0.1, 1.0],
            3 => vec![0.0, 0.25, 0.5, 0.75, 1.0],
            _ => vec![36.0, 48.0, 60.0, 72.0, 84.0],
        };
        // 数を書かない細かい目盛り
        let fine: Vec<f32> = match self.kind {
            0 => (-60..12).step_by(3).map(|v| v as f32).collect(),
            1 => [10.0, 100.0, 1000.0, 10_000.0].iter().flat_map(|ten| (2..10).map(move |n| ten * n as f32)).filter(|v| (20.0..=20_000.0).contains(v)).collect(),
            2 => [0.001, 0.01, 0.1].iter().flat_map(|ten| (2..10).map(move |n| ten * n as f32)).collect(),
            3 => (0..20).map(|i| i as f32 * 0.05).collect(),
            _ => (36..84).map(|i| i as f32).collect(),
        };
        let y = 20.0;
        ui.line(at(area.x0, y), at(area.x1, y), THIN, FAINT);
        for v in fine {
            let x = area.x0 + area.w() * range.place(v);
            ui.line(at(x, y), at(x, y + 5.0), 1.0, HINT);
        }
        for v in marks {
            let x = area.x0 + area.w() * range.place(v);
            ui.line(at(x, y), at(x, y + 9.0), 1.2, FAINT);
            let text = match self.kind {
                0 => range.parts(v).0.replace(".0", ""),
                4 => range.parts(v).0,
                _ => range.text(v).replace(".00 kHz", "k").replace("10.0 kHz", "10k").replace("20.0 Hz", "20 Hz"),
            };
            ui.text(text, at(x, y + 23.0), MARKS, SOFT, Side::Middle);
        }
        let x = area.x0 + area.w() * self.at;
        ui.line(at(x, y - 12.0), at(x, y + 2.0), 4.0, INK);
        ui.text(range.text(range.at(self.at)), at(area.x1 + 14.0, 61.0), UNIT, INK, Side::Right);
        ui.focus_mark(&hand, Area { x0: area.x0 - 12.0, y0: 4.0, y1: 34.0, ..area });
    }
}

// ---- 表 ----

fn rows() -> Table {
    Table::new(
        &[Col::new(["Name", "名前"], 110.0), Col::new(["Type", "種類"], 80.0), Col::number(["Clips", "クリップ"], 66.0), Col::number(["Level", "音量"], 70.0), Col::new(["On", "使う"], 44.0)],
        [
            ["Kick", "Audio", "12", "−3.2 dB"], ["Snare", "Audio", "8", "−5.0 dB"], ["Hats", "Audio", "8", "−11.4 dB"], ["Bass", "Instrument", "6", "−4.1 dB"], ["Keys", "Instrument", "4", "−7.8 dB"], ["Voice", "Audio", "9", "−2.3 dB"],
        ]
        .map(|row| [Cell::from(row[0]), row[1].into(), row[2].into(), row[3].into(), (row[0] != "Hats").into()]),
    )
}
#[derive(Clone)]
pub struct Rows {
    pub table: Table,
    /// 出す列を選ぶメニューの場所
    pub menu: Option<Point>,
    pub search: bool,
}
impl Part for Rows {
    fn size(&self) -> (f32, f32) {
        (420.0, if self.search { 226.0 } else { 194.0 })
    }
    fn least(&self) -> (f32, f32) {
        (340.0, 150.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        let mut area = ui.area().inset(4.0, 4.0);
        if self.search {
            let (top, rest) = area.top(32.0);
            ui.search(["Filter", "絞り込み"], top.inset(6.0, 2.0), &mut self.table.find);
            area = rest;
        }
        // 見出しの右クリックで、出す列を選ぶ
        let head = ui.hand(["Columns", "列"], area.top(26.0).0.right(22.0).0, Role::Press);
        ui.sign(Sign::More, at(area.x1 - 12.0, area.y0 + 13.0), 5.0, if head.over || head.focus { INK } else { SOFT });
        if head.tap {
            self.menu = Some(at(area.x1, area.y0 + 26.0));
        }
        ui.table(["Tracks", "トラック"], Area { x1: area.x1 - 8.0, ..area }, &mut self.table);
        if let Some(from) = self.menu {
            let items: Vec<MenuItem> = self.table.cols.iter().enumerate().map(|(i, col)| { let item = MenuItem::new(col.name).on(col.shown); if i == 0 { item.off() } else { item } }).collect();
            match ui.menu(from, &items) {
                Some(Some(i)) => {
                    self.table.cols[i].shown ^= true;
                    ui.change(["Columns", "列"], Value::Pick(i));
                }
                Some(None) => self.menu = None,
                None => {}
            }
        }
    }
}

#[derive(Clone)]
pub struct Digits {
    /// 小節と拍、時刻、コマ
    pub kind: usize,
    pub v: [i64; 4],
}
impl Digits {
    /// 桁ごとの数と、間の印
    fn plan(&self) -> ([i64; 4], [i64; 4], &'static str, usize) {
        match self.kind {
            0 => ([999, 4, 4, 0], [1, 1, 1, 0], ".", 3),
            1 => ([24, 60, 60, 1000], [0; 4], ":", 4),
            _ => ([24, 60, 60, 30], [0; 4], ":", 4),
        }
    }
    fn text(&self) -> String {
        let (_, _, gap, n) = self.plan();
        (0..n).map(|i| match (self.kind, i) {
            (0, _) => self.v[i].to_string(),
            (1, 3) => format!("{:03}", self.v[i]),
            _ => format!("{:02}", self.v[i]),
        }).collect::<Vec<_>>().join(gap)
    }
    /// 打った文字を読む。足りない桁は右端からでなく、左から埋める
    fn read(&mut self, text: &str) -> bool {
        let (most, least, _, n) = self.plan();
        let parts: Option<Vec<i64>> = text.split(['.', ':', ' ']).filter(|part| !part.is_empty()).map(|part| part.parse().ok()).collect();
        let Some(parts) = parts.filter(|parts| !parts.is_empty() && parts.len() <= n) else { return false };
        for i in 0..n {
            self.v[i] = parts.get(i).copied().unwrap_or(least[i]).clamp(least[i], most[i] - 1 + least[i]);
        }
        true
    }
}
impl Part for Digits {
    fn size(&self) -> (f32, f32) {
        ([170.0, 246.0, 226.0][self.kind], 82.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        const DIGIT: Word = ["Digit", "桁"];
        let how = Type { size: 30.0, ..VALUE };
        let (most, least, gap, n) = self.plan();
        let mut x = 16.0;
        for i in 0..n {
            let text = match (self.kind, i) {
                (0, _) => self.v[i].to_string(),
                (1, 3) => format!("{:03}", self.v[i]),
                _ => format!("{:02}", self.v[i]),
            };
            let long = wide(&"0".repeat(text.len()), how);
            let area = Area::of(x, 6.0, long, 38.0);
            let hand = ui.scope(i, |ui| ui.hand(DIGIT, area, Role::Dial));
            ui.value(text.as_str());
            let pull = ui.scope(i, |ui| {
                let sum = if hand.grab { 0.0 } else { ui.note("pull") } - hand.by.y / 8.0;
                ui.set_note("pull", sum - sum.trunc());
                sum.trunc()
            });
            let by = (pull - hand.nudge.y + hand.nudge.x - hand.turn.y) as i64;
            if by != 0 {
                // 上の桁へ繰り上がる
                let mut carry = by;
                for k in (0..=i).rev() {
                    let sum = self.v[k] - least[k] + carry;
                    self.v[k] = sum.rem_euclid(most[k]) + least[k];
                    carry = sum.div_euclid(most[k]);
                }
                if carry < 0 {
                    self.v[..n].copy_from_slice(&least[..n]);
                }
                let text = self.text();
                ui.scope(i, |ui| ui.change(DIGIT, Value::Text(text)));
            }
            if hand.focus && ui.combo('c') {
                ui.board = Some(Load::new("text", self.text(), 0));
            }
            ui.text(text, at(x, 36.0), how, INK, Side::Left);
            if hand.over || hand.held || hand.focus {
                ui.line(at(x, 43.0), at(x + long, 43.0), if hand.held { 4.0 } else { 2.0 }, INK);
            }
            x += long + 2.0;
            if i + 1 < n {
                ui.text(gap, at(x, 36.0), how, SOFT, Side::Left);
                x += wide(gap, how) + 4.0;
            }
        }
        // 直接入力
        let mut text = self.text();
        if ui.field(["Type a place", "位置を打つ"], Area::of(16.0, 50.0, ui.area().w() - 32.0, 24.0), &mut text, ["Place", "位置"]) {
            self.read(&text);
        }
    }
}

#[derive(Clone)]
pub struct Cross {
    pub kind: usize,
    pub on: Vec<bool>,
}
type Axis = (&'static [Word], &'static [Word]);
const AXES: [Axis; 4] = [
    (&[["Kick", "キック"], ["Bass", "ベース"], ["Keys", "鍵盤"], ["Voice", "ボーカル"]], &[["Main", "メイン"], ["Drums", "ドラム"], ["Phones", "ヘッドホン"]]),
    (&[["Group 1", "組 1"], ["Group 2", "組 2"]], &[["Level", "音量"], ["Pan", "パン"], ["Mute", "ミュート"], ["Solo", "ソロ"], ["Edit", "編集"]]),
    (&[["Kick", "キック"], ["Bass", "ベース"], ["Voice", "ボーカル"]], &[["Intro", "前奏"], ["Verse", "歌"], ["Chorus", "サビ"], ["End", "終わり"]]),
    (&[["In 1 + 2", "入力 1＋2"], ["In 3 + 4", "入力 3＋4"], ["In 5", "入力 5"], ["In 6", "入力 6"]], &[["Synth", "シンセ"], ["Mic A", "マイク A"], ["Mic B", "マイク B"]]),
];
impl Cross {
    pub fn new(kind: usize) -> Self {
        let (rows, cols) = AXES[kind];
        Cross { kind, on: (0..rows.len() * cols.len()).map(|i| i % cols.len() == (i / cols.len()) % cols.len() || (kind != 3 && i % 5 == 0)).collect() }
    }
}
impl Part for Cross {
    fn size(&self) -> (f32, f32) {
        let (rows, cols) = AXES[self.kind];
        (104.0 + 66.0 * cols.len() as f32, 44.0 + 32.0 * rows.len() as f32)
    }
    fn show(&mut self, ui: &mut Ui) {
        const CELL: Word = ["Crossing", "交点"];
        let (rows, cols) = AXES[self.kind];
        let spot = |r: usize, c: usize| at(94.0 + 66.0 * c as f32 + 33.0, 36.0 + 32.0 * r as f32 + 16.0);
        let mut lit = (usize::MAX, usize::MAX);
        let mut hands = Vec::new();
        for r in 0..rows.len() {
            for c in 0..cols.len() {
                let p = spot(r, c);
                let i = r * cols.len() + c;
                let hand = ui.scope(i, |ui| ui.hand(CELL, Area::of(p.x - 33.0, p.y - 16.0, 66.0, 32.0), Role::Toggle));
                ui.value(format!("{} – {} {}", rows[r].text(ui.lang), cols[c].text(ui.lang), if self.on[i] { "●" } else { "○" }.replace('●', "on").replace('○', "off")));
                if hand.tap {
                    self.on[i] ^= true;
                    // 端子は、1 つの入力に 1 つだけつなぐ
                    if self.kind == 3 && self.on[i] {
                        (0..rows.len()).filter(|k| *k != r).for_each(|k| self.on[k * cols.len() + c] = false);
                    }
                    let on = self.on[i];
                    ui.scope(i, |ui| ui.change(CELL, Value::On(on)));
                }
                if hand.over || (hand.focus && lit.0 == usize::MAX) {
                    lit = (r, c);
                }
                hands.push(hand);
            }
        }
        for (r, name) in rows.iter().enumerate() {
            let y = spot(r, 0).y;
            ui.fit(*name, Area::of(12.0, y - 10.0, 78.0, 20.0), UNIT, if r == lit.0 { INK } else { SOFT }, Side::Left);
            ui.line(at(94.0, y), at(ui.area().x1 - 10.0, y), if r == lit.0 { 2.0 } else { 1.0 }, HINT);
        }
        for (c, name) in cols.iter().enumerate() {
            let x = spot(0, c).x;
            ui.fit(*name, Area::of(x - 32.0, 10.0, 64.0, 20.0), UNIT, if c == lit.1 { INK } else { SOFT }, Side::Middle);
            ui.line(at(x, 34.0), at(x, spot(rows.len() - 1, 0).y + 12.0), if c == lit.1 { 2.0 } else { 1.0 }, HINT);
        }
        for (i, hand) in hands.iter().enumerate() {
            let p = spot(i / cols.len(), i % cols.len());
            let r = ui.scope(i, |ui| ui.ease("r", if self.on[i] { 7.0 } else { 2.0 }, 0.03));
            ui.dot(p, r, if self.on[i] { INK } else { SOFT });
            if hand.over || hand.focus {
                ui.arc(p, 11.0, 0.0, 1.0, 1.5, INK);
            }
        }
    }
}

/// 押したまま隣へ動かすと、最初に押した物と同じ状態にそろう
#[derive(Clone)]
pub struct Swipe {
    pub name: Word,
    pub face: Face,
    pub on: [bool; 8],
    /// なぞっている間に塗る状態
    pub to: Option<bool>,
}
impl Swipe {
    pub fn new(name: Word, face: Face, on: u8) -> Self {
        Swipe { name, face, on: std::array::from_fn(|i| on >> i & 1 == 1), to: None }
    }
}
impl Part for Swipe {
    fn size(&self) -> (f32, f32) {
        (316.0, 74.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        let area = Area::of(12.0, 26.0, ui.area().w() - 24.0, 36.0);
        let mut heads = Vec::new();
        let place = |i: usize| area.column(i, 8, 5.0);
        let mut at_x = None;
        for i in 0..8 {
            let hand = ui.scope(i, |ui| ui.hand(self.name, place(i), Role::Drag));
            ui.value(if self.on[i] { ["on", "オン"] } else { ["off", "オフ"] });
            if hand.grab || (hand.tap && !hand.done) {
                self.to = Some(!self.on[i]);
                at_x = Some((i, i));
            } else if hand.moved {
                // 速く動かしても飛ばさないように、通った所を全部
                let spot = |x: f32| (((x - area.x0) / area.w() * 8.0).clamp(0.0, 7.0)) as usize;
                let (a, b) = (spot(hand.at.x - hand.by.x), spot(hand.at.x));
                at_x = Some((a.min(b), a.max(b)));
            }
            heads.push(hand);
        }
        if let (Some((a, b)), Some(to)) = (at_x, self.to) {
            for i in a..=b {
                if self.on[i] != to {
                    self.on[i] = to;
                    ui.scope(i, |ui| ui.change(self.name, Value::On(to)));
                }
            }
        }
        let alarm = matches!(&self.face, Face::Text(text, _) if text == "R");
        for i in 0..8 {
            let one = place(i);
            ui.text((i + 1).to_string(), at(one.mid().x, 20.0), MARKS, SOFT, Side::Middle);
            let lit = ui.scope(i, |ui| ui.swing("lit", f32::from(self.on[i])));
            let face = self.face.clone();
            ui.poured(one, lit, if alarm { ALARM } else { INK }, |ui, shade| match &face {
                Face::Sign(sign) => ui.sign(*sign, one.mid(), 8.0, shade),
                Face::Text(text, _) => ui.fit(text.as_str(), one, Type { size: 15.0, weight: 580.0, gap: 0.0 }, shade, Side::Middle),
            });
            ui.focus_mark(&heads[i], one.grown(3.0));
        }
    }
}

/// 1 行が 1 つの条件（項目、比べ方、つなぎ方、値）
#[derive(Clone)]
pub struct Rules {
    pub rows: Vec<(usize, usize, usize, String)>,
    pub saved: String,
}
impl Rules {
    pub fn new(rows: &[(usize, usize, usize, &str)]) -> Self {
        Rules { rows: rows.iter().map(|row| (row.0, row.1, row.2, row.3.to_string())).collect(), saved: String::new() }
    }
}
impl Part for Rules {
    fn size(&self) -> (f32, f32) {
        (452.0, 196.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        const ITEMS: &[Word] = &[["Name", "名前"], ["Tempo", "テンポ"], ["Key", "キー"], ["Kind", "種類"]];
        const HOW: &[Word] = &[["has", "含む"], ["is", "同じ"], ["over", "より大"], ["under", "より小"]];
        const JOIN: &[Word] = &[["AND", "AND"], ["OR", "OR"], ["NOT", "NOT"]];
        let area = ui.area().inset(12.0, 10.0);
        let mut gone = None;
        let many = self.rows.len();
        for (i, (item, how, join, text)) in self.rows.iter_mut().enumerate() {
            let row = Area::of(area.x0, area.y0 + 36.0 * i as f32, area.w(), 30.0);
            ui.scope(i, |ui| {
                let (first, rest) = row.left(66.0);
                if i == 0 {
                    ui.small(["Find", "探す物"], first, Side::Left);
                } else {
                    ui.pick(["Join", "つなぎ方"], first.right(8.0).1, JOIN, join);
                }
                let (one, rest) = rest.left(100.0);
                ui.pick(["Item", "項目"], one.right(12.0).1, ITEMS, item);
                let (two, rest) = rest.left(96.0);
                ui.pick(["Compare", "比較"], two.right(12.0).1, HOW, how);
                let (close, body) = rest.right(28.0);
                ui.field(["Value", "値"], body.right(6.0).1, text, ["Value", "値"]);
                if many > 1 && ui.mini(["Remove rule", "条件を外す"], close, Sign::Close) {
                    gone = Some(i);
                }
            });
        }
        if let Some(i) = gone {
            self.rows.remove(i);
        }
        let foot = area.bottom(30.0).0;
        ui.off(self.rows.len() >= 4, |ui| {
            if ui.push(["Add rule", "条件を足す"], foot.left(104.0).0, ["Add rule", "条件を足す"]) {
                self.rows.push((0, 0, 0, String::new()));
            }
        });
        ui.field(["Search name", "検索の名前"], foot.left(116.0).1.right(92.0).1, &mut self.saved, ["Name to save as", "保存する名前"]);
        ui.off(self.saved.is_empty(), |ui| {
            ui.push(["Save", "保存"], foot.right(80.0).0, ["Save", "保存"]);
        });
    }
}

#[derive(Clone)]
pub struct Names {
    /// 並べた部品の番号
    pub parts: Vec<usize>,
}
impl Names {
    const PARTS: [Word; 5] = [["Song", "曲名"], ["Track", "トラック名"], ["Section", "区間"], ["Number", "番号"], ["Date", "日付"]];
    const SAMPLE: [&str; 5] = ["Blue hour", "Voice", "Chorus", "01", "2030-01-15"];
    pub fn name(&self) -> String {
        if self.parts.is_empty() {
            return "Untitled".into();
        }
        self.parts.iter().map(|&i| Self::SAMPLE[i]).collect::<Vec<_>>().join(" - ")
    }
}
impl Part for Names {
    fn size(&self) -> (f32, f32) {
        (470.0, 152.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        const PART: Word = ["Name part", "名前の部品"];
        let area = ui.area().inset(14.0, 10.0);
        let mut x = area.x0;
        let mut gone = None;
        let mut swap = None;
        for (n, &i) in self.parts.iter().enumerate() {
            let word = Self::PARTS[i].text(ui.lang);
            let long = wide(&word, NAME) + 26.0;
            let one = Area::of(x, area.y0, long, 30.0);
            let hand = ui.scope(n, |ui| ui.hand(PART, one, Role::Drag));
            ui.value(word.as_str());
            if hand.over {
                ui.cursor = if hand.held { Cursor::Closed } else { Cursor::Open };
            }
            // 引くか、左右のキーで並べ替える。押すか、Delete で外す
            if (hand.moved && hand.at.x > one.x1 + 8.0) || hand.nudge.x > 0.0 {
                swap = Some((n, n + 1));
            } else if (hand.moved && hand.at.x < one.x0 - 8.0) || hand.nudge.x < 0.0 {
                swap = Some((n, n.wrapping_sub(1)));
            }
            if hand.delete || hand.tap {
                gone = Some(n);
            }
            ui.block(one, INK.times(if hand.held { 0.3 } else { 0.13 }));
            ui.fit(word.as_str(), one, NAME, INK, Side::Middle);
            ui.focus_mark(&hand, one);
            x += long + 6.0;
            if n + 1 < self.parts.len() {
                ui.text("-", at(x + 1.0, area.y0 + 20.0), NAME, SOFT, Side::Left);
                x += 12.0;
            }
        }
        if let Some((a, b)) = swap.filter(|two| two.1 < self.parts.len()) {
            self.parts.swap(a, b);
            ui.change(PART, Value::Text(self.name()));
        }
        if let Some(n) = gone {
            self.parts.remove(n);
            ui.change(PART, Value::Text(self.name()));
        }
        let rest = area.top(44.0).1;
        ui.line(at(area.x0, rest.y0 - 5.0), at(area.x1, rest.y0 - 5.0), THIN, FAINT);
        for (i, name) in Self::PARTS.into_iter().enumerate() {
            let one = rest.top(28.0).0.column(i, 5, 6.0);
            ui.off(self.parts.contains(&i), |ui| {
                if ui.push(name, one, name) {
                    self.parts.push(i);
                }
            });
        }
        let foot = area.bottom(46.0).0;
        ui.small(["The name will be", "できあがる名前"], foot.top(18.0).0, Side::Left);
        ui.fit(format!("{}.wav", self.name()), foot.top(18.0).1, NAME, INK, Side::Left);
    }
}

#[derive(Clone)]
pub struct Pictures {
    pub group: usize,
    pub find: String,
    pub pick: usize,
    pub own: bool,
}
const PICTURES: [&[Sign]; 3] = [
    &[Sign::Audio, Sign::Instrument, Sign::Midi, Sign::Bus, Sign::Folder, Sign::Vca, Sign::Master, Sign::Video, Sign::Mic, Sign::Spatial],
    &[Sign::Drums, Sign::Bass, Sign::Guitar, Sign::Keys, Sign::Strings, Sign::Brass, Sign::Voice, Sign::Percussion, Sign::Synth, Sign::Effects],
    &[],
];
impl Part for Pictures {
    fn size(&self) -> (f32, f32) {
        (276.0, 216.0)
    }
    fn show(&mut self, ui: &mut Ui) {
        const PICTURE: Word = ["Icon", "アイコン"];
        let area = ui.area().inset(12.0, 8.0);
        ui.search(["Search icons", "アイコンを探す"], area.top(30.0).0, &mut self.find);
        ui.choice(["Group", "分類"], Area::of(area.x0, area.y0 + 36.0, area.w(), 30.0), &[["Tracks", "トラック"], ["Instruments", "楽器"], ["Own", "自作"]], &mut self.group);
        let body = area.top(78.0).1;
        let find = self.find.to_lowercase();
        if self.group == 2 && find.is_empty() {
            let (over, load) = ui.drop(["Own picture", "自作の画像"], body.top(80.0).0, &["file"]);
            if load.is_some() {
                self.own = true;
            }
            ui.frame(body.top(80.0).0, if over { 3.0 } else { THIN }, if over { INK } else { FAINT });
            if self.own {
                ui.sign(Sign::Star, at(body.x0 + 40.0, body.y0 + 40.0), 16.0, INK);
                ui.fit(["my-icon.png", "my-icon.png"], Area::of(body.x0 + 74.0, body.y0 + 26.0, 160.0, 28.0), NAME, INK, Side::Left);
            } else {
                ui.small(["Drop a picture here", "ここへ画像を落とす"], body.top(80.0).0, Side::Middle);
            }
            if ui.push(["Choose file", "ファイルを選ぶ"], body.bottom(28.0).0.left(130.0).0, ["Choose…", "選ぶ…"]) {
                self.own = true;
            }
            return;
        }
        let all: Vec<Sign> = if find.is_empty() { PICTURES[self.group].to_vec() } else { PICTURES.iter().flat_map(|group| group.iter()).copied().filter(|sign| { let name = sign.name(); name[0].to_lowercase().contains(&find) || name[1].contains(&find) }).collect() };
        for (i, sign) in all.iter().enumerate() {
            let one = body.top(110.0).0.row(i / 5, 2, 6.0).column(i % 5, 5, 6.0);
            let hand = ui.scope(*sign as usize, |ui| ui.hand(PICTURE, one, Role::Press));
            ui.value(sign.name());
            let on = i == self.pick;
            if on {
                ui.block(one, INK);
            }
            ui.sign(*sign, one.mid(), 11.0, if on { GROUND } else { INK });
            if hand.over || hand.focus {
                ui.frame(one, 1.5, INK);
            }
            if hand.tap {
                self.pick = i;
                ui.change(PICTURE, Value::Pick(i));
            }
        }
        if all.is_empty() {
            ui.small(["Nothing found", "見つかりません"], body, Side::Middle);
        }
    }
}
