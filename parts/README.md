# smidja-parts

SMIDJA の画面部品です。[docs/parts.md](../docs/parts.md) の番号と種類が、そのまま `src/genre/` の部品になります。VOLUND のシートに、コードだけで描きます。画像ファイルは使いません。

```sh
./gate.sh             # 全部の部品の検査
./gate.sh mx mt       # ジャンルを選んで検査
cargo run --release --example sheet -- out MX MT-03   # 絵にして確かめる（JA=1 日本語、LIGHT=1 白い地、LEAST=1 最小の大きさ）
```

## しくみ

部品は、状態を持つ構造体と、`show` 1 つです。`show` は、操作が来たときと絵が動くときに毎回呼ばれ、値を動かすことと描くことを同じ所でします。

```rust
#[derive(Clone)]
pub struct Send { pub level: f32, pub on: bool }
impl Part for Send {
    fn size(&self) -> (f32, f32) { (180.0, 40.0) }   // 標準の大きさ
    fn show(&mut self, ui: &mut Ui) {
        let (key, line) = ui.area().inset(8.0, 6.0).left(28.0);          // 切り取った所, 残り
        ui.key(["Send on", "センドを使う"], key, Sign::Power, &mut self.on);
        ui.slide(["Send level", "センドの量"], line, &value::LEVEL, &mut self.level);
    }
}
```

- `src/base/ui.rs`：描く（`line` `ring` `fill` `text` `fit` …）、操作を受ける（`hand`）、入れ子（`scope` `put` `above` …）、動き（`ease` `swing`）
- `src/base/ctrl/`：つまみ・ボタン・一覧・表・メニュー・フォーム・時間の目盛りなど、共通の操作部品
- `src/base/ink.rs` の `Place`：場所の切り分け。`src/base/value.rs`：範囲と単位。`src/base/signs.rs`：アイコン。`src/base/song.rs`：見本の曲
- `src/genre/ct.rs`：書き方の見本

載せる側は `Rig` に操作を送り、`heard()` で通知（`Say`）を受け取ります。通知は `Grab` で始まり `Done` か `Cancel` で終わるので、その間を取り消し 1 回分にできます。引いている途中の Esc は、部品を丸ごと複製しておいて、つかむ前に戻します。**値は必ず構造体に置きます**（`note` に置くと戻りません）。

## 部品を書く決まり

1. カタログの 1 行が `catalog!` の 1 項目。「種類」の「・」で区切った名前を、全部、同じ日本語名で並べる。種類ごとに、違いが絵で分かるようにする
2. 「動きと条件」の列に書いてある事を、全部、実際に動くようにする。描いただけで反応しない物、押しても値も絵も変わらない物は作らない。本物の音や機器が要る所は、構造体に置いた見本の値で動かす
3. 見た目は VOLUND の決まりだけ。地と墨の濃さ（`INK` `SOFT` `FAINT` `HINT`）で描く。細い線（`THIN`）が動ける範囲、太い線（`BOLD`）が今の値。オンは下の線が面に育つ（`key`）。影、グラデーション、角丸、色の追加はしない
4. 朱（`ALARM`）は、録音・音の割れ・エラーだけ
5. ひと目で何か分かるよう、見慣れた記号（▶ ■ ● M S など）と配置を使う。文字は 11 以上。`MARKS` より小さくしない
6. 画面の文字は `Word`（`["English", "日本語"]`）で両方書く。決まった製品用語はその表記に合わせる
7. 操作は、マウスとキーの両方でできるようにする。`base` の操作部品はどれも対応済み。`hand` で自分で書くなら `nudge`（矢印）、`end`（Home・End）、`delete`、`tap`（押す・Enter）も見る
8. 同じ名前の物を並べるときは `ui.scope(i, …)` で分ける
9. 見本の名前は架空の物だけ。実在の人・会社・製品・曲・場所を書かない
10. ひとりでに動く物（再生位置、メーター）だけ `live` を true にする。種類の見本は、できるだけ止まった状態にする
