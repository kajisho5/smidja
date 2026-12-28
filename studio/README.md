# SMIDJA　Linux用オフラインCLI

各トラックに1インサート。VOLUNDのPlain GainまたはFirst BladeをSMIDJAが直接開く。通常のレンダーではvolundコマンド、FFmpeg、音声機器、画面は不要。CLAPはこのプロセスで実行する。自分で確認した信頼できるローカルのプラグインとプロジェクトだけを使う。

## 1　ビルドとテスト

Linux、Rust 1.91以上、sccacheを用意し、SMIDJAのルートで実行する。Cargoが初回に依存を取得する。VOLUND_ROOTにはVOLUNDのソースディレクトリの絶対パスを指定する。試験版は 0fbe3efb92c7a12e9cb70c29b13c823f3c2309a0。UI側の固定版はそのまま。

```sh
export RUSTC_WRAPPER=sccache
(cd "$VOLUND_ROOT" && cargo build --release --locked)
v="$VOLUND_ROOT/target/release/volund"
for product in plain-gain first-blade; do
  (cd "$VOLUND_ROOT/examples/$product" && "$v" check && "$v" forge) || exit 1
done
(cd studio/fixtures/late && "$v" check && "$v" forge) || exit 1
(cd studio/fixtures/duck && "$v" check && "$v" forge) || exit 1
export VOLUND_ROOT
(cd core && cargo test --locked)
cd studio
cargo build --locked --release
cargo test --locked --release -- --include-ignored
```

VOLUNDがない環境でもstudioで通常のcargo testを実行できる。その場合は実機材を使う8試験を除外する。全件試験では外部のvolund listenを独立した比較対象として使う。

## 2　保存、変更、再読込

以下はstudioディレクトリで実行する。INPUTを手元の48 kHz WAVのパスにする。ZIP版では次のように同梱の試験音を使える。

```sh
INPUT=../spec/sound/source/pulse.wav
app=target/release/smidja
gain="$VOLUND_ROOT/examples/plain-gain/build/Plain Gain.clap"
blade="$VOLUND_ROOT/examples/first-blade/build/First Blade.clap"
work=$(mktemp -d)
"$app" new "$work/song" "$gain" "$INPUT"
"$app" render "$work/song" "$gain" "$work/original.wav"
"$app" gain "$work/song" 0 "$gain" -6
"$app" render "$work/song" "$gain" "$work/minus6.wav"
"$app" restore "$work/song" 1 0
"$app" render "$work/song" "$gain" "$work/back.wav"
"$app" compare "$work/original.wav" "$work/back.wav"
"$app" info "$work/song"
```

0、1は変更元の版。実際の最新版と違えば拒否する。restoreは指定した版の内容を新しい版として保存する。ここで再び版1を使いたいときは `restore "$work/song" 2 1`。infoは検証用の全JSONを表示する。

## 3　First Bladeで処理し、区間を書き出す

```sh
"$app" new "$work/fx" "$blade" "$INPUT"
"$app" param "$work/fx" 0 "$blade" drive 22
"$app" param "$work/fx" 1 "$blade" tone 5600
"$app" param "$work/fx" 2 "$blade" output -15
"$app" param "$work/fx" 3 "$blade" shape Hard
"$app" render "$work/fx" "$blade" "$work/hard.wav"
"$app" render "$work/fx" "$blade" "$work/middle.wav" 4 127 67200 134400
```

最終行では版4を127フレームずつ処理し、67,200以上134,400未満の音声フレームを保存する。冒頭から再計算してフィルターの余韻を保持する。処理単位は1〜512、既定は512。ほかの操作は `smidja --help` で確認できる。

## 4　2滴目だけを交換する

ZIPのspec/studio-demo内には試聴用に音量調整した編集前の3区間と交換用の1区間がある。ファイルはそれぞれ1.4秒。

```sh
d=../spec/studio-demo
"$app" new "$work/drops" "$gain" "$d/in0.wav" "$d/in1.wav" "$d/in2.wav"
"$app" render "$work/drops" "$gain" "$work/a.wav"
"$app" replace "$work/drops" 0 "$gain" 2 "$d/hit.wav"
"$app" render "$work/drops" "$gain" "$work/b.wav"
"$app" compare "$work/a.wav" "$work/b.wav" 67200 134400
```

replaceは対象クリップと同じ長さだけを受け付ける。編集前後を別インスタンスで全体処理して許可範囲外の差を調べる。範囲外に差があれば変更を保存しない。必要な場合だけ最後の引数で末尾の許可フレーム数を追加する。次のクリップに重なる場合もその分が変更可能になる。設定変更時の自動検査は未実装。

## 5　現時点の制約

- 入力は48 kHzのモノまたはステレオ、16/24 bit整数か32 bit float。モノは左右に複製。出力はステレオ32 bit floatでVOLUNDの申告に合わせて余韻を残す。最後の無音部分もフィルターを通す。compareは同じ形式と長さを要求し、PCMのビットを比較する。
- 最大5分、128クリップを隙間なく配置、512回の編集まで。全体をメモリ上で処理する。実時間の再生や録音、動作中のコールバックや再起動要求、任意のCLAP製品には未対応。
- song.jsonには素材の検査値、プラグインの製品IDとバイナリの検査値、操作列、各版のCLAP状態を保存。素材は同じフォルダに複製。プラグインは含めない。OS・ビルドが違うバイナリに自動移行しない。検査値は破損や取り違えを検出するためのもので、出所の保証ではない。
- 状態は処理開始前の設定。動作中のメモリや演奏位置を保存する仕組みは未実装。出力WAVは新しいパスにのみ書く。作成や変更の失敗時にはエラー終了する。

## 6　機材の遅延と余韻

ホストは有効化後にCLAPのlatencyとtailを読む。VOLUNDのtailは遅延を含むため、入力の末尾に両者の大きい方の長さだけ無音を付け、処理後に先頭の遅延だけを除く。切り出しと範囲の保護は補正後の時刻で行う。固定条件で遅延は10秒まで、遅延を除く余韻は20秒まで。無限や上限を超える申告はエラー。演奏中の遅延変化は未対応。

試験専用の `fixtures/late` は137フレームの処理遅延と、250 ms後に1/4の振幅で返る反響を持つ。48 kHz時に入力の最後のフレームが1,024なら、補正後の直接音は1,024、反響は13,024。127フレーム処理、63フレーム処理での末尾抽出、公式CLIとのPCM一致を試験する。

## 7　複数トラックと配線

```sh
s=./target/release/smidja
gain="$VOLUND_ROOT/examples/plain-gain/build/Plain Gain.clap"
late="fixtures/late/build/SMIDJA Late.clap"
"$s" new Dry "$gain" a.wav
"$s" new Echo "$late" b.wav
"$s" mix-new mix.json Dry Echo
"$s" mix mix.json master.wav "$gain" "$late"
```

mix.jsonと同じ階層にある曲フォルダをトラックとして使う。名前は英数字・日本語の文字・ハイフン・下線の組み合わせで80文字まで。masterは予約名。生成したJSONのコピーを編集して別配線を試せる。実行ファイルは毎回指定し、保存したSHA-256で照合する。素材や設定の更新を反映するときは対象の `source.track.revision` を明示的に変える。`start` は48 kHzでの開始フレーム。

次のオブジェクトを `nodes` 配列に追加し、Echoの `output` を `"Return"`、Dryの `sends` を `[{"to":"Return","level":0.5}]` に変更すると、Dryの直接音に、半分のEchoと1/4のDryを加算する。

```json
{"id":"Return","source":"bus","level":0.5,"output":"master","sends":[],"sidechain":null}
```

- levelは振幅倍率0〜4。センドと検出信号はフェーダー後。リミッターはなく、1を超えた振幅も浮動小数点のまま保存する。
- 試験用Duckのsidechainに送信元の名前を設定できる。送信元のoutputをnullにしてsendsを空にすると検出のみに使える。未接続の検出入力は無音。
- 曲とバスの総数は64まで。ミックスの上限は5分20秒。開始前の無音も含む各出力バッファーの合計は21分20秒まで。循環、重複、存在しない配線先、異なる曲IDは拒否する。バスは加算とゲインのみ。トラック単体のreplace時にはミックス全体への波及を検査しない。変更前後のマスターはcompareで照合する。
