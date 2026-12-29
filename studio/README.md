# SMIDJA　LinuxオーディオDAWとCLI

desktop構成では、外部プラグインを用意せずに録音、音声の配置、ミックス、WAV書き出しができる。既存のVOLUNDプロジェクトは指定版を読み、トラックやバスに最大8段の機材を置ける。CLAPは同一プロセスで動くので、信頼できるローカルの機材だけを明示的に渡す。

15分を超えるWAVや分割録音は起動画面にドロップするとディスクプレイヤーで開く。操作は27・28節を参照。MusicXMLやMXLの譜面はそのままドロップすると、Pianoで音符を編集できる（31節）。

0.30.0のインストールと更新、不具合報告は63節、署名の検証は64節を参照。展開版では `./ShareWeb 曲.json 作品.zip` で試聴ページを書き出せる（62節）。固定レーンは `./LanesDemo` で開き、Oで切り替える（57〜61節）。複数素材の編集は `./ItemsDemo` で試せる。操作一覧はTracks画面で `/` を押す。MIDIと機材の例は展開したフォルダーで `./DiskFXDemo` を起動する。Spaceで試聴、Pで音符、F4で機材、Tでトラック、Sで別名保存、EでWAV出力。長尺の録音とループは37節、画面録画は38節、AIと音の照合は39節を参照。

## まず1曲を編集する

LinuxでRust 1.91以上、sccache、SDL2開発パッケージを用意し、書き込み可能な場所で実行する。初回ビルドにはネット接続が必要。

```sh
cd studio
RUSTC_WRAPPER=sccache cargo build --locked --release --features desktop
./target/release/smidja studio
```

1. 起動画面に音声またはMIDIファイルをドロップする。Nで打ち込みを始めるか、Rで録音から始めてもよい。もう一度Rを押すと録音を終える。作業ディレクトリの `Session-001/mix.json` などに新しい曲ができる。保存済みのJSONも起動画面にドロップできる。
2. Timelineに追加したい音声を1本ずつドロップする。新トラックの先頭に配置される。Spaceで再生・一時停止、Homeで先頭へ。波形をクリックして再生位置を指定する。名前をクリックするとその経路だけが聴こえる。もう一度クリックするとマスターに戻る。
3. クリップの中央をドラッグして移動、両端を内側にドラッグしてトリム。選んだ行の再生位置でXを押すと分割する。Dで直後に複製して後続を送る。Deleteでクリップを消して空きを残す。同じ行で重ねるにはJでクロスフェードを指定する。
4. Mでミュート、左右の角括弧キーでステレオバランスを10%ずつ変える。Consoleで音量、FXで機材を調整する。ZとYは各画面の操作の取消・やり直し。Timelineではクリップ、ミュート、パンが対象。追加したトラックは残る。
5. Rで現在位置から既存の音を聴きながら録音する。入力は既定のモノラル。マイクの音は直接スピーカーに返さない。停止はR、Space、Stop。録音が終わるとテイクを新しいトラックに追加し、開始位置に戻る。往復遅延の測定と補正は29節を参照。重ね録りにはヘッドホンを推奨。
6. Sで同じフォルダに `mix-001.json` などを別名保存。Eで現在のマスター全体を `mix-001.wav` などに書き出す。試聴中のソロは反映しない。どちらも空き番号を使う。再編集や移動の際はJSONと同じフォルダの `asset-*.wav` 一式を保管する。従来の曲は参照先プロジェクトと対応する機材も必要。

48 kHzのモノラル／ステレオWAV（16、24ビット整数または32ビット浮動小数点）は直接読める。ほかのサンプルレートのWAVやFLAC、MP3、OggはFFmpeg導入時に変換する。読み込み上限は通常モードで1ファイル384 MiB、配置は15分以内、最大256経路。各経路の末尾までの合計は余韻込みで3,680秒以内。全体をメモリに置くため、長い曲や多数の処理では編集の反映に時間がかかる。録音中は停止操作だけを受け付ける。読み込んだ素材や録音は保存を取り消しても自動削除しない。

## 音符を置いて曲を作る

起動画面で **N** を押すと、外部音源なしで4小節のMIDIトラックを開ける。既存の曲では **P** でPianoに移り、Nで新しいトラックを追加する。左のトラック名で編集対象を選ぶ。薄い長方形はほかのトラックの音符で、編集対象にはならない。

| 操作 | 動作 |
|---|---|
| B、または左下のMIDI REC | 選択中のMIDIトラックに外部鍵盤を重ね録り、もう一度押して確定。接続方法は26節 |
| 鍵盤をクリック | 現在の音色で試聴 |
| 空白をクリック、または右にドラッグ | 音符を置いて長さを指定 |
| 音符の中央、右端をドラッグ | それぞれ移動、長さの調整 |
| 音符を選んで下のVELを上下にドラッグ | ベロシティを1〜127で調整。角括弧キーでも変更可能 |
| ホイール、＋と－、コンマとピリオド | 音域の上下、時間軸の拡大縮小、左右移動 |
| D、右クリック、ZとY | 直後に複製、削除、取消とやり直し |
| V、左側の「+ 1 bar」 | Keys、Bass、Padの切替と、トラックを1小節延長する操作 |
| G、L | 拍へのスナップ切替、Pianoでは全曲ループ試聴 |
| Q | 選んだトラックの全音符の開始を最寄りのグリッドへそろえる。長さと強さは保持。先にGでスナップを有効にする |
| Shift＋↑、Shift＋↓ | 選んだトラック全体を半音ずつ上げる、下げる |
| S、I、E | 曲を別名保存、全MIDIトラックを.midへ書き出し、マスターをWAVへ書き出し |

テンポを変えるとMIDIの音符は拍に合わせて移動する。録音済みの音声と機材のオートメーションは元のフレーム位置を保つ。MIDIトラックにもConsoleの音量調整やFXの機材を使える。ヘッドレス操作は24節を参照。

## 自動保存と復旧

編集内容を約2秒ごとに確認し、変更があれば曲の隣に `SMIDJA-Recovery-….json` を書く。異常終了後に同じ元ファイルを開くと、条件が一致する復旧用データを読み込む。「Recovered」と表示されたら音を確認し、Sで別名保存する。自動保存は直近2世代を保持し、別名保存または破棄の確定で両方の復旧ファイルを取り除く。起動画面のF2でも選べる（65節）。開き直す前に元ファイルの名前や内容を変更した場合は、残った復旧用JSONを直接開ける。参照先の素材や機材も必要。

同じファイルを別のウィンドウで開いてロックを取得できない場合などは「Autosave unavailable」と表示する。直近の変更や、画面で録音中の未確定テイクは復旧できない場合がある。長時間の収録には25節の分割保存が使える。

## 拍に合わせて作る

Timelineの下端にある操作欄をクリックするか、次のキーを使う。BPMは四分音符基準。旧セッションは120 BPM、4/4、スナップなしで開く。テンポ、拍子とスナップを変更したらSで保存する。録音済みの音声は同じ位置と速さで鳴る。MIDIは変更後のテンポで鳴る。

| 操作 | Timelineのキー | 動作 |
|---|---|---|
| BPM | ↑ ↓、Page Up / Down | 1ずつ、または10ずつ変更。20〜400 |
| 拍子 | T | 4/4、3/4、6/8、5/4、7/8、2/4、12/8の順に切替 |
| スナップ | G | 自由、1拍、半拍、1/4拍。クリック、分割、移動とトリムに適用。7/8なら1拍は八分音符 |
| メトロノーム | K | 小節の頭を強く鳴らす。マスターの書き出しには入らない |
| カウントイン | C、次にR | 開いている曲で重ね録り前に1小節を数える。カウント中にRで取消 |
| ループ試聴 | L | クリップと同じ時間範囲のミックスを反復。単独試聴中はその経路。Masterの波形をクリックしてからLで全曲 |
| 拡大・縮小 | ＋ / － | 再生位置を中心に最大32倍。再生中に表示端を越えると追従 |
| 横移動 | コンマ / ピリオド | 拡大した表示を半画面ずつ移動 |
| フェード | F | 選択クリップの両端を各5 msでフェード。短いクリップでは長さの半分が上限。もう一度押すと解除 |
| クロスフェード | J | 接する2個の左側を選び、10 ms重ねてつなぐ。後続も10 ms前に移る。もう一度押すと元の位置に戻る |

ループは現在の設定で一度計算してから繰り返し再生する。Spaceで一時停止・再開、Lで終了。クリップの変更や別画面への移動でも試聴を終了する。クリック、カウントイン、ループと拡大率は試聴時の設定で、曲のファイルには保存しない。カウントインは入力の先頭から1小節分のサンプルを除く。スピーカーからマイクへの回り込みを避けるため、録音時はヘッドホンを使う。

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
for model in compressor eq; do
  (cd "studio/plugins/$model" && "$v" check && "$v" forge) || exit 1
done
export VOLUND_ROOT
(cd core && cargo test --locked)
cd studio
cargo build --locked --release
cargo test --locked --release -- --include-ignored
```

外部機材の全件試験にはVOLUNDのPlain Gain.vst3も使用する。LV2のeg-amp.lv2も確認する場合は、実行前に `export SMIDJA_TEST_LV2=/usr/lib/lv2/eg-amp.lv2` のようにインストール先を指定する。

VOLUNDがない環境でもstudioで通常のcargo testを実行できる。その場合は外部機材などが必要な試験を除外する。全件試験ではFFmpegも用意する。外部のvolund listenを独立した比較対象として使う。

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
- 最大15分、128クリップを隙間なく配置、512回の編集まで。全体をメモリ上で処理する。再生と同時の録音、CLAPからの動的なコールバックや再起動要求、任意のCLAP製品には未対応。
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
- 曲とバスの総数は64まで。ミックスの上限は15分20秒。開始前の無音も含む各出力バッファーの合計は61分20秒まで。循環、重複、存在しない配線先、異なる曲IDは拒否する。バスは加算とゲインのみ。トラック単体のreplace時にはミックス全体への波及を検査しない。変更前後のマスターはcompareで照合する。

## 8　Linuxの試聴画面

SDL2の開発ファイル（Debianではlibsdl2-dev）を用意する。描画は既存モックと同じVOLUNDのafdc4caに固定。上記のmix.jsonを用意し、studioディレクトリで実行する。

```sh
cargo build --locked --release --features desktop
"$s" studio mix.json "$gain" "$late"
"$s" snapshot mix.json Timeline timeline.png "$gain" "$late"
SDL_AUDIODRIVER=dummy SDL_VIDEODRIVER=dummy cargo test --locked --release --features desktop -- --include-ignored
```

- Spaceで再生・一時停止、Homeで先頭に停止。左右キーで1秒移動。目盛りまたはTimelineの波形をクリックして移動。Escで終了。
- 行の名前をクリックして単独試聴。もう一度押すかMasterを押すと戻る。表示は6行ずつでホイールで移動。再生範囲はマスターの長さに固定。
- Tabまたは上のタブでTimeline、Console、Wire、FXを切り替える。Consoleでトラックとバスの音量を変更できる。Wireは経路の概要を表示。snapshotは最初の6行のPNGを生成する。長い名前や配線は省略される。
- 起動時に波形表示用に一度レンダーし、再生時は48 kHzステレオで最大512フレームずつ機材と配線を処理する。試聴時だけ±1を超える値をクリップする。シークは必要な履歴を再計算する（17節）。長い曲では待ち時間がある。単独試聴の切替時にクリック音が出る場合がある。ヘッド位置に実機出力の遅れは含めない。

## 9　処理エンジンを交換して編集する

```sh
s=./target/release/smidja
"$s" media-engines
"$s" media-gain ffmpeg input.wav first 67200 134400 0.5
"$s" media-replay native input.wav first checked
"$s" compare first/take.wav checked/take.wav
```

上の例には2.8秒以上の48 kHz WAVを使う。開始を含み終了を含まない区間の振幅を0.5倍にする。倍率は0〜4。単位は素材先頭からのフレーム。出力は元と同じ長さのステレオ32 bit float WAV。モノは左右に複製する。FFmpegがない場合は最初からnativeで処理できる。ffmpegは信頼したPATHの実行ファイルを使用する。

- 出力は新しいフォルダのtake.wavとreceipt.json。編集の指示と実行したエンジンを分けて保存する。範囲外のデータは処理エンジンに渡さない。
- media-replayは明示したエンジンで再計算する。入力、前回のテイク、再計算した全フレームの一致を確認する。差があれば出力を確定しない。前回の実行エンジンは不要。
- 採用する場合は入力と同じ長さのクリップを選び、4節のreplaceにchecked/take.wavを渡す。復元にはrestoreで交換前の版を指定する。配線とmix.jsonの指定版は自動更新しない。
- 実装を追加するときはsrc/mediaでEngineを実装し、ENGINESに登録する。現在の共通操作はゲインのみ。新規操作の追加時は対応可否・時間単位・出力条件・差分試験を定義する。動画・字幕・非可逆形式の移行は設計段階。

## 10　PipeWireで録音する

Linux版のpw-record（試験版はPipeWire 1.4.2）をPATHに用意する。ヘッドレスビルドで動く。pw-cli ls Node等で目的の入力を確認し、node.nameまたはobject.serialを指定する。次の例は選んだ入力から10秒録音する。入力モニターは行わない。

```sh
s=./target/release/smidja
"$s" record "$INPUT_NODE" vocal-01 480000
"$s" new Voice "$gain" vocal-01/take.wav
```

- 48 kHzステレオ、32 bit float、最長15分。全体をメモリで受け、録音の終了時に新しいフォルダへ書く。既存の録音は上書きしない。0を指定すると自動接続をせず、明示的にリンクされるまで待つ。
- 初回5秒、途中2秒で入力待ちを打ち切る。受信できた完全なフレームだけをtake.wavへ保存し、途中終了は失敗として返す。1フレームもない場合は出力しない。再接続後は新しい保存先を指定して再実行する。
- receipt.jsonのinput_stallsは100 ms以上の受信停止と直前までに受け取ったフレーム数。無音の検出やデバイスのxrun数ではない。短い中断の後は受け取った順で詰めて保存する。中断中の時間を保つ補間、録音位置の自動補正、プロセス強制終了時の復旧は未実装。

## 11　再生中にCLAPを処理する

desktop機能付きでビルドする。liveは1曲フォルダの1トラックを先頭から再生する。初期版を使う場合の例を示す。

```sh
s=./target/release/smidja
"$s" live Voice "$gain" 0 heard.wav
"$s" render Voice "$gain" bounced.wav 0
"$s" compare heard.wav bounced.wav
```

liveは指定版の素材と設定を再生前に読み込み、SDL2が音を要求するたびに最大512フレームずつCLAPを実行する。製品が対応していればRealtimeモードを指定する。比較用WAVは任意で、モニター向け振幅制限の手前の出力から申告遅延を除いて再生終了後に書く。実際にスピーカーから出た音やデバイスのレイテンシーは含まない。

複数トラックは12節のlive-mixまたは8節のstudioを使う。liveでの演奏中のパラメーター変更、シーク、外部サイドチェイン、動的な遅延の再設定は未対応。ハードウェアを使わずに比較するにはliveの実行時にSDL_AUDIODRIVER=dummyを指定する。

## 12　配線を含むリアルタイム再生

desktop機能付きで、7節の曲を使う例。比較用WAVが不要なときは出力先に `-` を指定する。

```sh
"$s" live-mix mix.json realtime.wav "$gain" "$late"
"$s" compare master.wav realtime.wav
```

live-mixは素材を先にメモリへ読み、配線を処理順に並べてから再生する。固定遅延分だけ機材に先読みさせ、各ブロックでトラックごとの開始位置、バス、センド、検出入力を反映する。対応する検出入力は遅延ゼロのDuck。検出信号を送る側には遅延のある機材も使える。判定不能な構成は拒否する。比較用WAVにはモニターの振幅制限をかけない。

## 13　基準パルスで録音位置を補正する

```sh
"$s" calibration-pulse pulse.wav
"$s" calibrate pulse.wav loopback-take profile.json
"$s" align-recording vocal-01 profile.json vocal-01-aligned
```

1. pulse.wavは1秒で、フレーム12,000に振幅0.125の短いパルスが1回ある。小音量で、出力を入力へ戻せるループバック環境を使う。音の再生や配線変更は自動実行しない。
2. loopback-takeには基準と同じ時間原点で開始した戻り音の録音フォルダを指定する。単独の再生と録音を手で別々に開始すると操作時間も含まれる。共通クロックでの自動同時開始は未対応。
3. calibrateはピークの位置差、入力名、レート、基準音と戻り音の検査値を保存する。無音、強い別ピーク、左右の位置違い、クリップ、負の差、1秒を超える差を拒否する。
4. 同じ入出力経路、同じバッファー設定のテイクにのみ適用する。照合する入力名が0の場合は実際の手動接続先を区別できない。装置・接続・バッファー変更時は再測定する。
5. align-recordingは計測分を先頭から取り除いた新しいテイクを作る。末尾の無音追加は行わない。必要な長さに補正分を加えて録音する。中断・受信停止のある録音、別入力、補正済みテイクへの二重適用は拒否する。元の録音は残る。

## 14　Consoleで音量を調整する

- トラックまたはバスの横フェーダーをドラッグする。左端でミュート、ダブルクリックで0 dB、右端は振幅4倍。Masterはメーターのみ。表示順と配線順は独立している。
- 再生中は128フレーム（48 kHzで約2.67 ms）かけて値を移す。調整後の信号はセンドと検出入力にも届く。単独試聴はモニターにだけ反映される。
- Zで取り消し、Yでやり直し。ドラッグ1回で履歴1件。SまたはSave copyで元のJSONと同じ場所にmix-001.jsonなどの別名で保存。音量、機材、レーンと元の配線・指定版を保存する。フェーダーの動きは自動化データとして記録しない。保存前に元のJSONの内容が変わった場合は保存を拒否する。未保存で閉じると再生が一時停止し、Sで保存または再度Escで破棄できる。
- Timelineの波形は開いた時点、Consoleのメーターは再生中のピークを表示する。1を超える振幅は赤で示す。snapshotのメーターは曲全体のピーク。

同じ保存処理をCLIから呼ぶ場合は次のように入力する。倍率は線形で指定する。元のファイルと同じフォルダに新規保存する。

```sh
"$s" mix-level mix.json quieter.json Echo 0.5
"$s" studio quieter.json "$gain" "$late"
```

## 15　VOLUNDのインサート交換

1節で作った信頼済みのCLAPを明示する。7節のDryを例に、次の操作でトラックの機材を交換できる。

```sh
comp="plugins/compressor/build/SMIDJA Compressor.clap"
eq="plugins/eq/build/SMIDJA EQ.clap"
"$s" mix-insert mix.json comp.json Dry "$comp" threshold -24 ratio 4 attack 8
"$s" mix-insert comp.json eq.json Dry "$eq" mid 3 frequency 1500 q 1.2
"$s" mix eq.json equalized.wav "$eq" "$late"
"$s" mix-insert eq.json restored.json Dry original
"$s" mix restored.json restored.wav "$gain" "$late"
```

先頭の1枠を交換する（複数段の操作は18節）。元のsong.jsonと指定版を保持し、別名保存したミックスに交換先の製品ID、バイナリのSHA-256、単位付き定義に対応する設定値を保存する。読込時に同じバイナリを指定する。同じ機材への変更では指定しない値を保持する。別の製品は既定値から始める。originalで元の版のCLAP状態を再使用する。検出入力の配線がある場合、対応しない交換先を拒否する。

- Compressorは左右連動。threshold、ratio、knee、attack、release、makeupを調整できる。SMIDJAは検出入力の配線がない場合に主信号を検出側にも渡す。時間単位はms、音量はdB。
- EQは120 Hzローシェルフ、可変ベル、8 kHzハイシェルフ。low、mid、highはdB、frequencyはHz、qはベルのQ。余韻は0.5秒確保する。
- CLIの交換先は上記2つ、Plain Gain、First Blade、Late、Duckに限定する。First Bladeの交換先はSoft固定でmix、output、drive、toneを調整できる。旧形式のミックスも読み込める。インサート指定のあるミックスは対応版で開く。

## 16　FX画面で聴きながら調整する

```sh
"$s" studio mix.json "$gain" "$late" "$comp" "$eq"
"$s" snapshot comp.json FX:Dry comp.png "$comp" "$late"
```

起動時に現在の機材と交換候補のCLAPを渡す。Originalで曲の保存状態に戻すときにも元のCLAPが要る。FXタブの左でトラック、上で機材を選ぶ。検出入力が必要な配線でEQを選ぶと拒否する。機材の読み込みと履歴の準備中は現在の音を流し続ける。再生位置に追いついたブロック境界で切り替え、128フレーム（約2.67 ms）で旧音から新音へ移行する。追いつけないときや交換後の末尾が再生位置を過ぎているときは交換を拒否する。停止中は新しい末尾に収める。波形は開いた時点の参考表示。

右のスライダーはドラッグ、ダブルクリックで初期値、上下キーで選択、左右キーで微調整。グラフはコンプの定常入出力またはEQの周波数応答を示す。再生中は次の処理ブロックに向けて値を渡し、同じパラメーターの連続操作は最後の値にまとめる。FXのZとYで機材と値の変更を戻す・やり直す。Consoleの音量履歴とは独立。Sで現在の音量と機材設定をまとめて連番の別ファイルに保存する。フェーダーやつまみの動きの自動記録は未対応。時間変化は21節のレーンで指定する。

## 17　シークを検査する

```sh
"$s" seek-check mix.json 48001 "$gain" "$late"
```

desktop構成のCLIで実行する。音声デバイス不要。第2引数は0起点のフレーム番号で、末尾より前を選ぶ。2組の処理系を準備し、先頭からの再生と高速シークについて、処理履歴を作る時間をマイクロ秒で表示する。読み込みと比較は計測外。指定位置から末尾までマスターと全トラック、バスの左右サンプルをビット単位で比較し、差があれば失敗する。長いミックスでは通常再生よりメモリを多く使う。

既知のPlain GainとDuckは固定設定で過去の入力を必要としない。試験用Lateは直前12,137フレームを使う。コンプ、EQ、First Bladeでは必要なトラックの開始位置まで遡る。準備側に移動先より前の利用可能な状態が残っていれば、その状態を引き継ぐ。機材の余韻の長さから必要な履歴を推定しない。

## 18　トラックの直列チェーン

```sh
"$s" mix-chain mix.json a.json Dry add "$eq" low -3 mid 4
"$s" mix-chain a.json b.json Dry add "$comp" threshold -30 ratio 5
"$s" mix-chain b.json c.json Dry move 3 2
"$s" mix-chain c.json d.json Dry set 2 "$comp" attack 8
"$s" mix-chain d.json e.json Dry remove 3
"$s" mix-chain e.json f.json Dry clear
"$s" snapshot b.json FX:Dry:3 three.png "$gain" "$late" "$eq" "$comp"
```

1から8段。先頭は元の曲の保存状態（Original）または交換した機材。mix-insertとOriginalボタンは先頭だけを変更する。addは末尾に追加、moveは移動後の段番号を指定、removeは指定段を削除する。最後の1段を削除するかclearを使うと元の曲の状態に戻る。先頭のOriginal自体は移動できない。各段の値と同一製品の複数挿入を独立して保存する。

FX画面の + Comp、+ EQ で追加し、番号を選択して調整する。CompressorとEQは選択中の段を交換、左右の山括弧で移動、Removeで削除。ZとYはチェーン全体の変更にも対応する。表示と処理の順序は左から右、5段目は次の行。外部検出信号は先頭だけで使う。後段のコンプはその段への入力を検出する。外部検出付きで固定遅延のあるチェーンは未対応のため拒否する。各段の遅延を補正し、余韻は順に後段へ送る。バスの操作は20節を参照。

## 19　再生中の交換と非同期シーク

studioでタイムラインをクリックするか、左右キーで1秒移動する。FX画面では左右キーを調整に使う。移動要求はすぐに表示し、Seeking... と表示中は現在の音が続く。準備が済んだら指定位置から出力する。待ち時間に再指定した位置、再生・停止状態、音量と機材の値も反映する。シーク中に機材を交換した場合は新しい構成で準備し直す。

再生用と移動先の準備用に同じ構成を2組開き、読み取り専用のPCMを共有する。編集時にはさらに新しい構成を準備するため、メモリ使用量と一時的な処理負荷は上がる。機材の読込・初期化と交換時の追いつき処理は画面側で行う。音声デバイスを止めずに交換するが、重い機材では画面の応答に時間がかかることがある。実機の処理落ちや遅延は未測定。

## 20　バスの機材・バイパス・ドラッグ

FX画面の左列でトラックまたはバスを選ぶ。バスは入力を足し合わせた後、最大8段の機材に順に通してから音量とセンドを適用する。初期状態はEmpty。Clear bus FXで全段を取り外す。バスから他のバスへ送る場合と、処理済みバスを別のトラックの検出信号に使う場合にも対応する。バス自身が外部検出入力を受ける機能は未対応。

番号付きの段をドラッグして別の段で離すと、その位置に移動する。2行目への移動も可能。枠外、Esc、フォーカス喪失で中止する。Originalは先頭に固定し、外部検出入力を失う移動は拒否する。ZとYは1回のドロップ単位で作用する。

選択中の段のBypassを押すとONでその段を通さず、OFFで復帰する。元の機材も対象。バイパス中の段は読込・遅延・余韻の計算から外す。設定とオートメーションは保持する。復帰には起動時に対応するCLAPを指定しておく。切り替えは機材交換と同じ128フレームのクロスフェードを使う。

```sh
"$s" mix-chain mix.json bus.json Space add "$eq" mid 8 frequency 1240
"$s" mix-chain bus.json chain.json Space add "$comp" threshold -25
"$s" mix-chain chain.json dry.json Space bypass 2 on
"$s" mix-chain dry.json restored.json Space bypass 2 off
"$s" mix-chain restored.json moved.json Space move 2 1
```

バス経路の固定遅延の合計は最大1秒。遅延を伴うバスでは必要に応じて先頭から履歴を再計算する。シーク時の応答と再生開始時の負荷は経路に依存する。

## 21　音量とパラメーターのオートメーション

FXでGain laneを押して音量の倍率を編集する。FX laneでは選択段のパラメーターを上下キーで選ぶ。Controlsで操作画面へ戻る。クリックで点を追加、ドラッグで移動、右クリックで削除する。ドラッグ中は仮表示し、離すと反映する。Escで操作を取り消す。Zで元に戻し、Yでやり直し、Sで別名保存する。

- trimはフェーダーに掛ける0〜4の倍率。1が等倍。点の間はフレームごとに直線補間し、最初の点より前と最後の点より後は端の値を保つ。点がなければ等倍。
- SLOT.controlは段番号とパラメーター名。明示的に挿した機材が対象。最初の点までは設定値、点の位置で新しい値をCLAPへ渡す。変化を滑らかにする処理は製品に従う。Controlsには基準値とAUTOマークを表示する。元の曲から読むOriginalを直接書き換える機能はない。
- 時刻は曲の先頭から数えた0起点の48 kHz音声フレーム。1秒は48000。各レーン最大2048点。同時刻の点は置換。トラック開始前の指定は開始時に最後の値を使う。点を追加しても曲は延長されない。ミックスJSON全体の上限は4 MiB。
- バイパスや並べ替えでも機材ごとのレーンを保持する。別製品に置き換えると新しい段の初期値に戻る。機材設定を保つにはバイパスを使う。

```sh
"$s" mix-auto chain.json p1.json Space trim set 0 1
"$s" mix-auto p1.json p2.json Space trim set 48000 0.1
"$s" mix-auto p2.json p3.json Space trim set 96000 1
"$s" mix-auto p3.json p4.json Space 1.mid set 33041 -14
"$s" mix-auto p4.json p5.json Space 2.threshold set 99811 -38
"$s" snapshot p5.json FX:Space:1:mid lane.png "$eq" "$comp" "$late"
"$s" mix-auto p5.json p6.json Space 1.mid remove 33041
"$s" mix-auto p6.json p7.json Space trim clear
```

例のSpaceは試聴用のミックスに含まれるバス名。CLIの描画や再生には、使用中の全製品と一致する信頼済みCLAPを渡す。

## 22　音声だけで作るセッションとクリップ操作

```sh
s=./target/release/smidja
"$s" session mix.json voice.wav guitar.wav
"$s" mix-edit mix.json cut.json voice split 1 48000
"$s" mix-edit cut.json placed.json voice move 2 72000
"$s" mix-edit placed.json stage.json guitar pan -0.2
"$s" studio stage.json
"$s" mix stage.json master.wav
```

この例ではvoice.wavが1秒より長いものとする。トラック名はJSONのidで確認する。クリップ番号は現在の時刻順で1から開始し、位置は曲の先頭から数えた48 kHzのフレーム。trimは開始と終了を指定し、終了フレームを含めない。duplicate、deleteは番号だけを指定。resetはクリップ配置だけを元に戻す。muteはonまたはoff、panは−1から1。旧形式のトラックにも使用可能。

起動画面から機材を使う場合は `smidja studio --new "SMIDJA Compressor.clap" "SMIDJA EQ.clap"` のように2つのファイルを明示する。これらは自動検索しない。WAVやJSONを直接開く場合は --new の位置にそのファイルを渡す。

## 23　拍子とフェードをフレーム単位で設定する

```sh
s=./target/release/smidja
"$s" mix-grid mix.json grid.json 150 7/8 1
"$s" mix-edit grid.json cuts.json voice split 1 67200
"$s" mix-edit cuts.json joined.json voice crossfade 1 2400
"$s" mix-edit joined.json final.json guitar fade 1 9600 19200
"$s" mix final.json final.wav
```

22節の素材でvoiceが2秒以上、guitarが1秒以上ある例。mix-gridの最後は0で自由、1・2・4で1拍を分ける数。拍子は分子1〜32、分母2・4・8・16。CLIのmix-editは指定されたフレームをそのまま使う。上の例では最初の小節境界で分割し、後ろのクリップを50 ms手前に移して音をつなぐ。guitarには200 msのフェードインと400 msのフェードアウトを加える。

各フェード長は0で解除、有効な長さは2フレーム以上。クロスフェードは隣のクリップと接している側に適用する。接合面に既存のフェードがある場合は先に解除する。元に戻すには同じ左クリップのcrossfadeを0にする。指定が競合するフェードやクリップ長を超える重なりは保存できない。

## 24　MIDIトラックの操作と互換範囲

```sh
s=./target/release/smidja
"$s" midi-new blank.json Keys
"$s" midi-edit blank.json first.json Keys add 0 960 69 96
"$s" midi-edit first.json revised.json Keys set 1 480 1440 69 80
"$s" midi-add revised.json pair.json Low
"$s" midi-edit pair.json bass.json Low voice bass
"$s" midi-export bass.json notes.mid
"$s" session reopened.json notes.mid
"$s" mix reopened.json audition.wav
```

開始時刻と長さは四分音符あたり960ティック。音高はMIDIノート番号0〜127、ベロシティは1〜127。setとdeleteの番号は開始順で1から。同じ開始位置では音高、チャンネルの順。lengthではトラックの長さをティックで指定できる。音符を消しても長さは残る。同一トラック、同一チャンネルの同じ高さで重なる音符は拒否する。

`midi-edit 曲.json 別名.json Keys quantize` で開始位置をそろえる。曲に保存したスナップ間隔を使う。`midi-edit 曲.json 別名.json Keys transpose -2` で2半音下げる。音符が重なる場合やMIDIの音域を外れる場合は操作全体を取り消す。

`session` の最初のファイルが.midまたは.midiならそのテンポと拍子を採用する。既存の曲へは `midi-import song.json copy.json notes.mid` またはドロップで追加する。元の曲のテンポで鳴る。SMF形式0と1の音符、長さ、チャンネルと強さを読み、整数BPMと960 PPQに丸める。冒頭のプログラムを参考に内蔵音色を選ぶ。書き出しは形式1。MIDIチャンネルは素材の番号を保つため、外部音源では同じチャンネルの音色指定が競合する場合がある。

拍子が途中で変わる曲、SMPTE時間、形式2には未対応。CC64とピッチベンドは26節の範囲で扱う。ほかのCC、歌詞、外部音源の音色は再現しない。ミックスや機材設定を含めて再現するには曲のJSONと依存素材を保管する。MIDIの読込上限は4 MiB、1ファイル16,384音、コントローラー32,768件。保存する曲のJSONは4 MiB以内。

## 25　PipeWireで長時間録音し、一部を編集する

```sh
s=./target/release/smidja
"$s" record-long "$PIPEWIRE_TARGET" concert 1800
"$s" long-check concert
"$s" long-extract concert excerpt.wav 14352000 14448000
"$s" studio excerpt.wav
```

pw-recordを用意し、入力名またはシリアル番号をPIPEWIRE_TARGETに指定する。record-longの最後の値は秒単位で1〜86,400を指定可能。上の例では30分を収録し、4分59秒から5分1秒までの2秒間を切り出す。long-extractの開始は0起点、終了は含めない。1回に最大15分間を切り出せる。通常モードでの録音、編集時間の上限は15分間。

1つの入力接続を維持し、48 kHz、ステレオ、32ビット浮動小数点WAVを10秒ずつ `part-000001/take.wav` などに保存する。必要な空き容量は1時間あたり約1.38 GB。各区間には開始位置、PCMのハッシュと受信の記録が付く。入力切断や書き込みの遅れによる中断は失敗として報告し、確定できた区間を残す。強制終了時は処理中の区間や待ち行列が失われうる。確定済みの区間は最後のrecording.jsonがなくても切り出せる。長時間の1本のWAVの編集や録音中のモニターは未対応。

長時間録音ではpw-recordに4,096フレームのレイテンシを要求する。実際の値はPipeWireの設定にも依存する。`long-check concert` は録音の終了記録と各区間の連続性、フレーム数、PCMのハッシュを検査する。未完了の場合は失敗を返す。受信の停滞回数が0でも、入力側で音が欠落している可能性はある。

機器を検査するときは、1秒ごとに短いパルスを送るなど、間隔が既知の試験信号を録音する。`long-check test-take 48000 0.05` では左右いずれかの振幅の絶対値が0.05以上になる立ち上がりを数える。2回未満の場合や間隔が1か所でも48,000フレームから外れる場合に失敗する。最初のパルスより前、最後のパルスより後の欠落は判定できない。通常の音楽録音では追加の引数を省く。

結果の `channels` は左右別の件数と最初・最後の位置、間隔、片側だけで立ち上がったフレーム数 `unmatched_rises` を示す。左右同時に試験信号を入れる場合は `long-check test-take 48000 0.05 stereo` で、片側だけにパルスが入った場合もエラーにできる。左右を別々に接続する場合は両方の接続を終えてから試験信号を流す。

## 26　外部MIDIキーボードで録音する

LinuxのRawMIDI入力を使う。接続した鍵盤が1台なら自動選択する。複数ある場合は、次の例のデバイス名を一覧に現れたものに置き換える。

```sh
s=./target/release/smidja
"$s" midi-inputs
SMIDJA_MIDI_IN=/dev/snd/midiC2D0 "$s" studio
```

1. 起動画面でN。既存の曲ではPでPianoを開き、Nで空のMIDIトラックを追加する。Vで音色を選ぶ。ループはオフにする。
2. 必要ならKでクリック、Cで1小節のカウントを有効にする。Bまたは左下のMIDI RECを押すと、現在位置から伴奏とともに録音が始まる。カウント中の入力は除く。Rはマイク録音用。
3. 鍵盤を弾き、ペダルやベンドホイールを操作する。BまたはSpaceで停止。ZとYでテイク全体を取り消し・やり直しできる。同じトラックに重ね録りするときは30節を参照。
4. Sで曲を別名保存、IでMIDI出力、EでWAV出力。音符の長さは離鍵まで。下部の赤い線がペダル保持、白い線がベンド。音符の移動やクオンタイズでコントローラーの位置は変わらない。

録音中は内蔵音源を直接モニターする。32音まで同時に鳴らせる。モニターにはトラックの機材やフェーダーは通らない。確定後は通常のミックスを通る。入力時刻は出力の処理位置から960 PPQへ丸める。512フレーム単位の出力時計と画面更新による誤差がある。機器のタイムスタンプや自動遅延補正は未対応。

鍵盤を抜いた場合は取得済みの音符を確定し、途中終了を表示する。録音終了時には押したままの鍵を閉じ、残ったペダルとホイールを解除する。入力が一覧にない場合は /dev/snd のRawMIDIデバイスと読み取り権限を確認する。使用中の場合はほかのアプリの接続を解除する。ALSA Sequencerのポート番号やMIDI 2.0のUMPは直接指定できない。

### ペダルとベンドの編集

同じトラックの同じチャンネルに適用する。CC64は0〜127の値を保存し、64以上の間は離鍵しても音を保持する。同じ高さの再打鍵、ペダル解除、トラック末尾のうち最初の位置で保持を終了する。ベンドの範囲は固定で±2半音。値は−8192〜8191、中央は0。ハーフペダルやRPNでの幅変更には未対応。SMFの別トラックに置かれた制御イベントは音符のトラックに合流しない。

次は24節のfirst.jsonを使い、離鍵後に音を上げ、元の高さに戻してからペダルを離す操作。引数は時刻（ティック）、チャンネル（0〜15）、値。remove-controlの番号は全種類を合わせて時刻順に1から数える。

```sh
"$s" midi-edit first.json down.json Keys pedal 240 0 127
"$s" midi-edit down.json up.json Keys bend 1200 0 4096
"$s" midi-edit up.json center.json Keys bend 1440 0 0
"$s" midi-edit center.json played.json Keys pedal 1920 0 0
"$s" midi-edit played.json revised-control.json Keys remove-control 2
```

## 27　長尺素材をディスクから再生する

起動画面へ15分を超える48 kHzのWAV、または25節で収録したフォルダーかrecording.jsonをドロップする。短いWAVもdiskコマンドで開ける。WAVはRIFF形式のモノラル／ステレオ、16・24ビット整数または32ビット浮動小数点に対応する。分割録音では終了記録が必要。中断して終了記録がない場合はlong-extractを使う。

| 操作 | 動作 |
|---|---|
| Space | 再生・一時停止。末尾では先頭から再開 |
| 目盛りをクリック、Home、End | 指定位置、先頭、末尾へ移動 |
| ←、→ | 5秒ずつ移動。Shift併用で0.1秒ずつ |
| I、O | 白線で示す編集範囲の始点と終点を指定。15分を超える場合は反対側のマーカーも移動 |
| Enter | 選択範囲を新規セッションへコピーして編集。元の素材は保持 |
| Esc | プレイヤーを閉じる |

プレイヤーは素材の全長を試聴する。白線は編集用の範囲で再生を制限しない。Refillsは再生中にキューが空になって再充填した回数。0以外なら出力が途切れた可能性がある。通常のマルチトラック編集と録音の上限は15分。MIDIとFXを含む長尺編集は28節を参照。

```sh
s=./target/release/smidja
"$s" disk concert
"$s" disk-play concert 14352000 14448000
"$s" disk-play long.wav 14400000
"$s" disk-extract long.wav cut.wav 14352000 14448000
```

disk-playはウィンドウを開かずに既定の音声出力で再生する。開始と終了の単位は0起点のフレームで、終了位置は含めない。省略時は先頭と末尾。diskとdisk-playにはdesktop構成が必要。disk-extractは音声デバイスなしで最大15分のWAVを保存する。

## 28　長い録音を複数並べて編集する

ディスクプレイヤーでMを押すと、素材全体を新しいDisk Editorに取り込む。別の48 kHz WAVまたは分割録音フォルダーをドロップすると先頭から並ぶ。バスを含む256経路で最長3時間。MIDI・MusicXML・FXも同じ曲に追加できる。操作は32節を参照。Disk EditorでRを押すとマイク録音を開始する。

- クリップをドラッグして移動、端をドラッグしてトリム。Xで分割、Dで複製、Deleteで削除、Fでフェード、Jでクロスフェード。Mでミュート、[ と ] でパン、上下でゲイン調整。
- Spaceで再生・一時停止、左右で1秒移動。ホイールでトラック移動、＋と−でズーム、コンマとピリオドで横移動、Gでスナップを切り替える。
- ZとYで取り消し・やり直し、Sで別名保存、Eで全体をWAVに書き出す。素材を含めて渡すにはJSONと同じ場所の asset-*.wav もまとめる。

```sh
s=./target/release/smidja
"$s" session-disk show.json mic.wav room.wav
"$s" studio show.json
"$s" mix-edit show.json cut.json mic split 1 20160000
"$s" mix cut.json show.wav
```

sessionも15分を超えるWAVや録音フォルダーが入力にあればディスク形式を選ぶ。取り込み時に48 kHz、ステレオ、32ビット浮動小数点のWAVを作り、開くときと書き出し時に内容を検証する。1時間あたり約1.38 GBの空き容量が素材ごとに必要。最終WAV用にも同じ時間分を確保する。

## 29　オーディオの重ね録り位置を補正する

1. スピーカーと入力モニターを切り、出力音量を絞る。オーディオインターフェイスのライン出力をライン入力に接続する。
2. desktop構成で `./target/release/smidja latency-auto` を実行。短い信号を3回送り、戻るまでの時間の中央値を保存する。無音、クリップ、強い反射、8フレームを超える測定のばらつきはエラー。失敗時は前の設定を保持する。
3. 測定用のケーブルを外し、楽器などを接続する。開いた曲でRを押すと、カウントと測定分を除いて収録し、停止時に遅れた末尾を取り込む。起動画面の新規録音、MIDI、PipeWireのCLI録音には適用しない。

既定の保存先は `$XDG_CONFIG_HOME/smidja/sdl-latency.json`（未指定なら ~/.config 以下）。SMIDJA_LATENCY_PROFILEで別のファイルを選べる。未測定の場合の補正は0。SDLドライバー、列挙された先頭の入出力名、周波数、ブロック長を照合する。OS内部の経路切替は検知できないことがあるため、接続先やバッファーを変更したら再測定する。

## 30　重ねた演奏と途中のテンポを編集する

Pianoで既存のMIDIトラックを選んでB。停止後にHomeで先頭へ戻り、もう一度Bで次の演奏を重ねる。新たな演奏には空いたチャンネルを使い、以前の同じ音高の音符、ペダル、ベンドを保つ。1トラック16チャンネルまで。空きが足りない場合はNで次のトラックを作る。CLIのmidi-overdubは入力MIDIの各パートを曲頭から指定トラックに追加し、追加先のテンポと音色を使う。

TimelineまたはPianoの変更したい位置でAlt＋↑／↓を押す。スナップに従い、そこから先のテンポを1 BPMずつ変える。変更点は赤い数字で表示。Alt＋Deleteでその位置の変更を削除する。左下のBPMは曲頭の値。四分音符は960ティック、20〜400の整数BPM、変更は曲頭に加えて24か所まで。MusicXMLと標準MIDIからは小節境界での拍子変更を24か所まで読める。クリックとMIDIは変更に追従し、音声とオートメーションはフレーム位置を保つ。

```sh
s=./target/release/smidja
"$s" midi-overdub first.json layer.json Keys take.mid
"$s" mix-tempo layer.json slower.json 3840 80
"$s" mix-tempo slower.json restored.json 3840 remove
```

## 31　MusicXMLから打ち込む

起動画面へ .musicxml、.xml、.mxl をドロップし、Pで音符を確認する。新規の曲は譜面のテンポと拍子を使う。開いている通常の曲への追加は曲側の設定に従う。付属の例は2小節目から120 BPMが80 BPMに変わる。

```sh
s=./target/release/smidja
"$s" musicxml-import examples/tempo.musicxml score.json
"$s" studio score.json
"$s" midi-export score.json score.mid
"$s" mix score.json score.wav
```

UTF-8のscore-partwiseを読み込む。ファイルとMXL内の楽譜はそれぞれ最大8 MiB。複数パート、和音、休符、声部、タイ、移調、テンポ指定、一部の強弱とペダルを扱う。反復記号はあらかじめ展開する。小節境界での拍子変更に対応。微分音と小節の途中での拍子変更は未対応。装飾用のgrace音符は省略する。PNGとPDFは42節の確認画面を使う。五線譜の編集表示とMusicXMLへの再出力は未対応。元の譜面も保管しておく。

## 32　長尺のMIDI、録音、機材と配線

Disk EditorでTはトラック一覧、Pはピアノロール、F4は機材。上のタブからも移動できる。曲の素材をすべてメモリへ展開せず、再生と書き出しに同じ信号処理を使う。最大時間は音声とMIDIで共通の3時間、追加の余韻は最大20秒。256経路の上限は同時動作の保証値ではない。

1. 15分を超える48 kHz WAVか分割録音フォルダーを起動画面にドロップしてM。短いファイルでも下のsession-diskを使える。通常形式からの移行はto-diskで同じ場所に別名保存する。外部のプロジェクトを参照するトラックはWAVにしてから取り込む。
2. .mid、.midi、.xml、.musicxml、.mxlをドロップするか、Nで新規MIDIトラックを追加する。先に音声を取り込むと曲のテンポに従う。譜面のテンポを採用する場合は譜面を最初の入力にする。
3. Pで鍵盤や音符をクリックして停止中に試聴。ドラッグで作成、移動、長さ変更。Vで音色、Qでクオンタイズ、Shift＋上下で移調。Gでスナップ、Alt＋上下とAlt＋Deleteでテンポ変更と解除。＋と−で最大2,048倍まで拡大縮小できる。
4. MIDI入力を26節の手順で選び、Pの画面でB。再生が始まってから演奏し、BかSpaceで終了する。録音中は内蔵音源を直接モニターし、確定した演奏に機材をかける。前のテイクを残して重ね録りできる。Lを有効にすると周ごとに録音する。クリックとカウントインは40節を参照。入力時刻の精度は機器、SDLの待ち行列と画面更新に依存する。
5. F4で対象行を選択し、EQやコンプを追加。各段のバイパス、入れ替え、パラメーター、Gain lane、FX laneを操作できる。既存のバス、センド、対応するサイドチェインも処理する。配線の新規作成はJSONで指定。再生中は以前の設定を鳴らしたまま新しい処理を準備する。過去の音に依存する機材では設定反映までの時間が延びる。
6. ZとYで取り消しとやり直し、Sで別名保存、IでMIDI、EでWAV出力。別名保存したJSONは同じ場所の素材と一緒に保管する。配布版のStartは同梱する2種類の機材を渡す。CLIでFXを使う場合も信頼するファイルだけを明示する。

次は配布版フォルダー内で実行する例。入力は同梱の機材付きの曲。フレームの指定は0起点で末尾を含まない。

```sh
./smidja to-disk Example/tempo-fx.json Example/edit.json
./Start Example/edit.json
./smidja disk-play Example/edit.json 96000 192000 FX/*.clap
./smidja disk-extract Example/edit.json slice.wav 96000 192000 FX/*.clap
./smidja mix Example/edit.json final.wav FX/*.clap
./smidja session-disk score.json Example/tempo.musicxml Example/asset-f694*.wav
```

## 33　小節を指定して練習する

```sh
./smidja practice Example/tempo.json Keys 2 2 Lesson "2小節目の和音を同時に弾き始める"
./Start Lesson/practice.json
```

最初と最後の小節番号は1起点で両端を含む。1回に1〜16小節、原速で60秒以内。選んだパートだけを70%、85%、100%の順で3回並べる。整数BPMに丸め、下限は20 BPM。練習メモと各段の時刻はlesson.json、編集用の曲はpractice.json。MIDIとWAVも作る。拍子と内蔵音色を引き継ぎ、原曲の素材や配線を変更しない。境界をまたぐ音符と直前からのペダル状態は持ち込まない。変更点の合計が24か所を超える場合は選択を短くする。

## 34　譜面の一部をAIに渡して提案を比較する

ローカルの標準入出力方式のMCPクライアントから、smidjaの実行ファイルと次の引数を指定する。ファイルと出力先には絶対パスを使い、出力先はまだ存在しないディレクトリとする。HTTPサーバーや外部のAI接続は自動で起動しない。

```sh
./smidja score-mcp Example/tempo.json Keys 1 1 Proposals
```

- score_readは指定パートの指定範囲に収まる音符、範囲内のペダル・ベンド、テンポと拍子などを返す。小節の指定上限は33節と同じ。読み出す音符の開始位置は選択先頭からのティック。AIサービスに送る内容と作品の権利を確認してから接続する。
- score_previewは1操作ごとにローカルのproposal-01などへ2つの試聴WAV、levels.json、patch.jsonを作る。1接続16回まで。operationにadd、set、delete、quantize、transposeのいずれか、argsに24節の操作引数を文字列の配列で渡す。ノート番号は1起点。MCP側からファイル、範囲、採用先、プラグインを選ぶ機能はない。
- 例の1小節目の最初の音を弱くする要求は `{"operation":"set","args":["1","0","1920","60","60"]}`。同じ処理を下のCLIからも使える。
- 元の曲を開いてpatch.jsonまたは名前が.patch.jsonで終わる提案をドロップ。Spaceでミックスを確認し、Zで取り消し、Yでやり直し、残すならSで別名保存する。提案は事前に内容を確認する。曲が変わっていれば拒否する。試聴WAVは選択部分の内蔵音源だけを使うので、余韻や他パートへの影響は曲全体で確認する。

```sh
./smidja score-preview Example/tempo.json Keys 1 1 Suggestion set 1 0 1920 60 60
./smidja score-apply Example/tempo.json Suggestion/patch.json Example/changed.json
./smidja score-revert Example/changed.json Suggestion/patch.json Example/restored.json
./smidja mix Example/tempo.json before.wav
./smidja mix Example/changed.json after.wav
./smidja review before.wav after.wav 0 96000 Review
./smidja decide Review accept "変更を1小節目だけに限定できた"
```

reviewは同じ形式・長さのWAV全体をフレームごとに照合する。指定区間は最大60秒。両方に音があれば試聴時だけRMSをそろえる。知覚上の等ラウドネスは保証しない。範囲外で差を検出しても比較結果を残し、acceptは拒否する。rejectで理由を残せる。決定の記録は1回限りで、素材も曲も変更しない。

## 35　オフラインで聴ける形にして渡す

```sh
./smidja share-plan Example/tempo.json rights.json
# rights.json を編集して、作品名、クレジット、利用条件、許諾範囲を確認する
./smidja share Example/tempo.json rights.json Preview
```

最初のコマンドが作るファイルでは許諾をすべてfalseにしている。title、credit、termsを記入し、完成音声を配布できる場合にだけmix_distributionをtrueにする。編集用の曲を渡すにはproject_distributionとcomplete_wav_filesの各素材の許諾もtrueにする。未使用部分、ミュートした音声も含む素材全体が入る。作者による申告と対象の一致を検査する。法的な許諾を自動判定する機能はない。

Preview/index.htmlをブラウザーで開き、受け手が聴ける内容を確認する。出力先には完成WAVと内容一覧を含み、編集用を許可したときはsession.jsonと参照WAVを加える。必要な機材はmanifest.jsonに記録する。機材本体と権限ファイルは同梱しない。標準機材を使う場合はshareの最後にFX/*.clapを指定する。送信やWeb公開は実行しない。

## 36　動画とREAPERへの受け渡し

```sh
./smidja video Example/disk-fx.json wide.mkv landscape Example/tempo.srt FX/*.clap
./smidja video Example/disk-fx.json tall.mkv portrait Example/tempo.srt FX/*.clap
./smidja rpp-export Example/disk.json Example/test.rpp
./smidja rpp-import Example/test.rpp Example/return.json
```

動画にはFFmpegのlibx264とshowwavesが必要。48 kHzのステレオ音声を1,600フレーム単位で左右の波形にして、毎秒30コマで1280×720または720×1280に出力する。音声は32ビット浮動小数点PCM。字幕はUTF-8のSRTを独立したトラックに入れ、不要なときはファイル名を - にする。MKVでPCM再生に対応するプレイヤーを使う。画面録画と映像の配置は38節を参照。

RPPはこの版が書き出す小さな構成を対象とする。48 kHz、固定テンポと拍子、各トラックで同じフォルダーのWAVを1種類使用、位置・長さ・素材オフセット・ゲイン・ミュートを扱う。RPPとWAVを一緒に渡す。パン、フェード、機材、MIDI、複雑な配線は書き出し前に音声化する。未知のフィールドを読み飛ばさず、読み込みで停止した行を表示する。REAPER 7.86での再保存と3曲の書き出しを検証した。対応範囲は46節を参照。

## 37　Disk Editorでの録音、ループと機材の交換

1. 配布フォルダーで ./DiskFXDemo を開く。初期のループ範囲は曲全体。Spaceで試聴し、必要なら停止して目盛りをクリックする。F5で始点、F6で終点を設定する。最短10ミリ秒、終点は範囲に含めない。Gでスナップを切り替える。
2. Lでループを有効にしてSpaceで再生する。先頭から繰り返し、もう一度Lで解除。範囲はその画面でだけ使う。曲の素材や書き出し範囲を変更しない。ループ境界には自動フェードを入れない。
3. マイクを接続し、ヘッドホンで伴奏を確認してR。既定の48 kHzモノ入力を左右同じ値で記録する。L有効時は始点、通常の録音はカーソル位置から始まる。準備が終わりRECの時計が進んでから演奏する。マイクの生音はスピーカーへ返さない。29節の補正値を利用できるが、機器のクロック差は自動補正しない。
4. RまたはSpaceで確定。Tの一覧にMic、Mic-2などが追加される。最後まで録れた最新の周が鳴る。ほかの周や最後の断片も同じ素材を参照する別トラックとして残る。通しで1周に満たなければその断片を鳴らす。Mで選択行のミュートを切り替えて聴き比べる。Zで録音全体を取り消し、Yでやり直し、Sで別名保存。録音素材のWAVは履歴のため残る。
5. 再生中にF4を押し、対象段を選んでCompressorまたはEQを押す。新しい音が同じ位置に追いついたら最長10ミリ秒で切り替える。Live changeは切替回数、Refillsは再生キューの再充填回数。最後までキューに入った音には次の再生から反映する。長い余韻が短くなっても設定したループ範囲は保つ。

録音中は他の編集をロックする。1回の録音は最大3時間、通常の録音は曲頭から3時間まで、ループ録音は残りのトラック数まで。全体で256経路。48 kHzステレオの32ビット浮動小数点WAVは1時間約1.38 GB。処理が追いつかない場合や機器の受信が止まった場合は、連続して取得できた部分で確定する。録音後は長さに応じて素材の照合と波形の準備に時間がかかる。書き込みエラー時は同じフォルダーのMic-partial-で始まるWAVを確認する。デバイス内部の欠落や無音は検出できない場合がある。

## 38　再生を録画して映像を配置する

Disk EditorのF9で録画を開始してからSpaceで再生。もう一度F9で終了。曲と同じ場所にScreen-001などのフォルダーを作る。録音と併用する場合はF9、R、R、F9の順。録画にはクリックとカウントを除いた伴奏が入り、録音中のマイク入力は別のテイクに残る。マイクを含めて録画したい場合は録音を確定して再生する。停止時間は含めない。

録画対象はエディター内の画面と再生ヘッド。デスクトップ全体や通知は映らない。トラック名や通知欄の表示は入るので共有前に確認する。映像の書き込みが遅れると直前の画面を保持する。音声用キューが満杯になったら部分録画で終了する。音声はplayback.wav、画面は連番PNGとscreen.jsonl。録画時にはFFmpegは不要。動画化にFFmpegとlibx264を使う。

```sh
./smidja screen-video Example/Screen-001 capture.mkv
./smidja video-track Example/disk-fx.json cut.mkv capture.mkv Example/cuts.json FX/*.clap
```

映像の配置はCLIで指定。cuts.jsonの例は30 fps換算で3コマ目から24コマを6コマ目に置き、先頭から34コマを83コマ目に置く。すべて0起点。2つ目の例を使うには少なくとも34コマの録画が必要。

```json
{"layout":"landscape","clips":[{"at":6,"offset":3,"frames":24},{"at":83,"offset":0,"frames":34}]}
```

layoutはlandscapeかportrait。明示した1本のMKVまたはMP4から重ならない最大32区間を時刻順に配置する。隙間は黒、映像素材の音声は使わず、曲全体のPCMを収録する。配置が曲を超えると拒否する。素材の長さが不足するとその部分は黒くなる。字幕付き波形の出力は36節の別コマンド。

## 39　複数の譜面編集を試す、別の環境で照合する

```sh
./smidja score-recipe Example/notes.json Keys 2 2 Preview Example/recipe.json
./smidja score-apply Example/notes.json Preview/patch.json Example/edited.json
./smidja score-revert Example/edited.json Preview/patch.json Example/reverted.json
./smidja mix-proof Example/disk-fx.json check.json Example/proof.json FX/*.clap
./smidja rpp-print Example/disk-fx.json Print FX/*.clap
```

recipe.jsonは最大16行の文字列配列。例は2小節目の最初の2音の強さを順に変える。使える操作は34節と同じ。MCPのscore_recipeではstepsに同じ配列を渡す。音符の番号は直前の操作を適用した後の順。すべてが選択範囲に収まる場合にだけ試聴を作る。Preview/index.htmlで前後を聴き、元の曲へpatch.jsonをドロップして採用する。Zで1つの操作として戻せる。任意のコードや外部の機材を読み込む拡張機能は実行しない。

mix-proofの第3引数を - にすると基準を作る。比較時は新しいファイル名と基準ファイル名を指定する。曲の設定と音声を別々に照合し、どちらかが異なれば新しい記録を残して失敗を返す。first_different_secondは曲頭から数えた最初の不一致区間。照合中は書き出し先にマスターWAVの一時領域が必要。

rpp-printはMIDI、FX、配線を通ったマスターをステレオ1本にまとめる。Printのprint.rppとasset-で始まるWAVを一緒に渡す。元のテンポ表はprint-receipt.jsonに残す。個別トラックや機材は元の曲で編集する。標準MIDIとMusicXMLでは曲中の拍子変更を小節境界に限り24回まで扱う。拍子の変わる譜面を基準にしたい場合は最初に読み込む。

## 40　長尺編集で拍を聴きながら、鍵盤を何度も録る

1. ./DiskFXDemo を起動し、26節の手順でRawMIDI入力を確認する。F5とF6で始点と終点を設定し、Lでループを有効にする。
2. Kで再生中のクリック、Cで録音前の1小節を個別に切り替える。カウントは録音開始点の拍子とテンポで最初の1回だけ鳴る。カウント中は位置が進まず、その間の入力はテイクに入らない。Rのマイク録音でも使える。マイクへの回り込みを防ぐにはヘッドホンを使う。
3. MIDIトラックを選び、Pでピアノロールを開いてBで開始。ループをまたいで押したままの鍵は、次の周の先頭で鳴らし直す。サステインとピッチベンドの状態も引き継ぐ。BまたはSpaceで確定する。
4. Tで一覧に戻る。音符のある周ごとにLoop、Loop-2などが増える。元の演奏は残り、音色、機材、送り先を引き継ぐ。最後に弾き切った周が鳴り、ほかの周と末尾の断片はミュートされる。完全な周がなければ断片が鳴る。Mで聴き比べ、ZとYで録音全体を取り消し・やり直し、Sで別名保存する。

ループ録音には空きトラックが必要。上限は37節と同じ。Lを解除してBを押すと選択トラックに重ね録りする。

## 41　MCPクライアントで変更前後の音を受け取る

34節の起動引数の最後に、音声を接続先へ渡してよい場合だけ `--audio` を足す。以下はKeysの2小節目だけを対象にする例。実際のクライアントには絶対パスと新しい出力先を指定する。

```sh
./smidja score-mcp Example/notes.json Keys 2 2 Suggestions --audio
```

score_previewまたはscore_recipeの成功後、返されたfolderを使ってscore_listenを呼ぶ。

```json
{"folder":"proposal-01","side":"before","start_frame":0}
```

sideはbeforeかafter。音量を比較用に調整した内蔵音源の試聴を、1回につき最長2秒のステレオWAV（48 kHz、16 bit）で返す。応答のテキストにあるnext_frameを次のstart_frameに指定し、nullで終了する。聴けるのは同じ接続で最後に作成に成功した案だけ。クライアント側の音声対応や外部への送信設定も確認する。採用は引き続き画面またはCLIで行う。

## 42　PNG・PDFの譜面を小節ごとに修正して取り込む

```sh
./smidja score-scan Example/scan.png 1 Review
./smidja score-scan Example/scan.pdf 1 Page
```

入力は最大32 MiB。PNGは1ページ、PDFは指定した1ページをPopplerのpdftocairoで画像化する。PDFには信頼できるファイルを使う。ページは1から数える。次の手順ではReviewを使う。

1. Review/index.htmlを開く。文字が大きいスマホでも操作できる。ページ内に原譜が入るので、他の人に渡す際はその権利も確認する。
2. セレクトボックスで音符を選び、＋と−で音高、開始、長さ、強さ、テンポを変更する。1拍は960ティック。音が足りなければ追加、不要なら削除。元に戻すボタンで直近の修正を取り消す。
3. 原譜と見比べて「この小節を確認」を押し、次の小節へ進む。全小節を確認し、「曲を保存」で直接開くか（48節）、「確認結果を保存」で次の手順に進む。ダウンロードしたapproved.jsonをReviewフォルダーに移す。
4. 次のコマンドで確認済みの譜面を取り込み、Pでピアノロールを開く。

```sh
./smidja score-import Review/draft.json Review/approved.json Example/checked.json
./Start Example/checked.json
```

TabとEnter、またはF8で巡回しF9で決定。音符選択欄のF9は次の音符へ進む。これらは確認画面だけの割り当て。Englishで英語に切り替える。ブラウザーで変更できるのは候補データで、曲ファイルはRust側で再検査して作る。

水平なト音記号の五線、4/4拍子、塗りつぶした符頭を想定する。1ページ最大64小節、各小節64音。小節線と符頭を検出し、横位置で拍を推定、長さは四分音符で仮置きする。臨時記号、タイ、音価、声部を認識せず、すべての小節を要確認にする。五線や小節線そのものを取りこぼしたら対象を切り抜いて再試行する。複数パートや拍子変更のある曲には31節のMusicXMLを推奨する。

## 43　ミックスの提案を聴き、採用して戻す

```sh
./smidja mix-preview Example/disk-fx.json Keys 0 96000 TestMix Example/mix-steps.json FX/*.clap
./smidja mix-apply Example/disk-fx.json TestMix/mix.patch.json Example/new.json
./smidja mix-revert Example/new.json TestMix/mix.patch.json Example/back.json
```

TestMixのbefore.wavとafter.wavを聴く。比較時のピーク補正は両方に同じ倍率を掛ける。例はEQのhighを−6 dB、2段目をバイパス、パンを左へ0.5動かす。Disk EditorのTracksで元の曲にmix.patch.jsonをドロップしても反映できる。Zで取消、Yで再適用、Sで別名保存。提案後に曲を編集していると適用を拒否する。

対象はディスクモードの1経路。開始以上、終了未満、48 kHzで最大60秒。これは**試聴する長さ**で、設定の変更はトラック全体に効く。操作はJSON配列で1〜16件。各要素はopとvalueを持つ。levelとsendは振幅0〜4、panは−1〜1、muteとbypassはtrueかfalse。sendとbypassには1から始まるslot、controlにはslotとkeyが必要。既存センドの量だけを調整し、送信先や機材の追加は行わない。

MCPでは同じ範囲を指定し、次のコマンドを標準入出力で起動する。信頼するCLAPは利用者が起動時に列挙する。mix_readで設定を読み、mix_previewのstepsで提案を作る。1接続16回まで。音声は手元の出力先に保存し、クライアントには提案の識別子とファイル名を返す。MCPからは採用も取消もできない。

```sh
./smidja mix-mcp Example/disk-fx.json Keys 0 96000 MixIdeas FX/*.clap
```

## 44　強弱を変える拡張案を試す

```sh
./smidja score-extension Example/notes.json Keys 2 2 Trial Example/accent.json
```

Trial/index.htmlで試聴し、extension.jsonで対象、recipe.jsonで個別の編集を確認する。例では四分拍の先頭にあるキー番号62以下の音だけを75%の強さにする。手動の変更だけ欲しければpatch.jsonを採用できる。繰り返し使う場合は、表示されたsha256の値を次のIDに指定する。

```sh
ID=ここに表示された64文字
./smidja extension-enable Trial MyRules "$ID" selection.velocity
./smidja score-extension Example/notes.json Keys 2 2 AnotherTrial MyRules "$ID"
./smidja extension-remove MyRules "$ID"
```

MCPの起動時に `--drafts` を追加するとscore_draftで試せる。音声も許可する場合は `--audio --drafts` の順。選択内の音符だけを別プロセスに渡し、キーの範囲と開始ティックの周期・余りに合う音の強さにpercentとaddを順に適用する。権限はselection.velocityだけで、ルールも展開後の操作も各16件まで。ネイティブコードは扱わない。MCPの返答には通常のset操作も含む。拡張を外しても過去に保存した試聴と採用済みの編集は残る。

## 45　PipeWireの切断時に録り直す

```sh
./smidja record-retry 入力ノード名 Takes 1440000 3
```

この例は30秒分を最大3回試す。1回の長さは最長15分、最大5回。タイムアウトまたは切断時に同じ入力を開き直し、毎回先頭から録る。take-01などの部分テイクはそのまま残し、後のテイクとは連結しない。安定したノード名を推奨する。機器が戻る前に試行回数を使い切ることがある。

attempt-01.jsonなどのcompleteは要求フレームの受信完了を表す。録音中にpw-topとstdbufが使える場合、録音ノードのERR欄を定期的に読み、最大値をpeak_pipewire_errorsに残す。観測なしはnull。ERRは機器単体の音飛び回数や欠落フレーム数を表さない。receipt.jsonのinput_stallsと一緒に確認する。位置補正は29節を参照。

## 46　REAPERとの受け渡しと別CPUでの比較

REAPER 7.86 Linux版で再保存すると追加される表示情報、既定のマスター、空のテンポ・再生速度エンベロープなどを読み分ける。テンポ点、マスターゲイン変更、アイテムのミュート、非等速再生、反転、未知のFXは取り込まない。対応外の構成はステレオにまとめたWAVで渡す。詳しい試験は研究ノート6節を参照。

```sh
./smidja session-disk Example/reference.json Example/tempo.musicxml
./smidja mix-proof Example/reference.json Measured.json Example/tempo.proof.json
```

基準は外部機材を使わない5秒の曲。same_projectとsame_audioを別々に見る。別のCPUでの比較に持ち出せるのは素材と設定で、ネイティブのCLAPは対象CPU用のものが必要になる。

## 47　録音中のレベルを確認し、中断した音声を救出する

Disk EditorでRを押すと、上部に録音中のテイク番号とマイク入力のピークを表示する。メーターは約100 msごとに更新し、縦線は−6 dBFS。カウント中の音は集計に含めない。終了後はSで曲を別名保存する。

| 表示 | 意味 | 確認すること |
|---|---|---|
| Quiet | −80 dBFSを下回る状態が1秒以上続いた | 休符でなければマイクのミュートと入力先を確認 |
| CLIP | サンプルの絶対値が一度でも1以上になった | 入力ゲインを下げて聴き直す。アナログ段の歪みの有無は別途確認 |
| No input | 約300 ms以上、録音フレームが増えていない | 接続、録音許可、音声デバイスを確認。2秒を超えると中断扱い |

録音中に異常終了すると、曲と同じ場所にMic-partial-で始まるWAVが残ることがある。録音を停止した状態で実際のファイル名を一つ指定し、新しい名前に救出する。

```sh
./smidja recover-mic Mic-partial-ABC123.wav Rescued.wav
./smidja take-check Rescued.wav
```

復旧対象はDisk Editorの48 kHz、左右同一の32 bit浮動小数点WAV。ヘッダーの長さを超えて書き込まれた完全なフレームも読み、末尾に余ったバイト数をdiscarded_tail_bytesで返す。録音中のロック、形式違い、左右の不一致、非有限値、出力先の重複があれば処理を中止する。元ファイルは変更しない。メモリにしかなかった音、録音位置やループの区切りは戻らない。

take-checkは48 kHzのモノラルまたはステレオWAV（整数16・24 bit、浮動小数点32 bit）を順に調べる。ピークはpeak_dbfs、全てゼロならnull。full_scale_framesは絶対値1以上のフレーム数、first_full_scaleは最初の位置（先頭が0）、longest_below_minus80_framesは−80 dBFS未満が続いた最長のフレーム数。秒数に直すには48,000で割る。45節のrecord-retryでも、各attemptのlevelsに同じ統計、input_stallsに入力待ちを記録する。

## 48　譜面を試聴して、その場で曲を保存する

42節で生成したページを開き、「読み取り時」で最初の推定、「編集中」で現在の小節を聴く。再度押すと停止する。再生は端末内で行い、譜面や音を送信しない。内蔵Keysの音で、読み取り時のテンポは120 BPM。音声が利用できない場合も修正と保存は可能。

全小節を確認して「曲を保存」を押すと、Score.jsonが手に入る。Linux版の起動画面にドロップするか、配布フォルダーに移して `./Start Score.json` で開く。確認した元画像と突き合わせる場合は「確認結果を保存」でapproved.jsonを取得し、42節のscore-importを使う。

「自動移動を開始」で1.5秒ごとにフォーカスが進む。スペースまたはF9で選択し、音符の選択欄では次の音符に進む。Escで停止。手動で進むときはF8を使う。別タブに移ると試聴と自動移動が止まる。

開発者向け。通常のビルドは同梱のplayer.wasmを使う。Rust音源を変更したらstudioで以下を実行する。ブラウザ比較試験にはPythonのPlaywright、ChromiumとFFmpegが必要。

```sh
rustup target add wasm32-unknown-unknown
sh src/study/build-player.sh
cargo build --release --locked --features desktop
python3 tests/review.py
```

## 49　再生位置の目印と、書き出す範囲を記録する

配布版は `./RegionDemo`、ソースからは `./smidja studio 曲.json` でディスクセッションを開く。次のキーはDisk Editor用。通常セッションは `to-disk` で別名に変換できる。

| キー | 動作 |
|---|---|
| F7 | 現在位置にマーカーを追加 |
| F5、F6、F8 | 開始、終了を指定してリージョンを追加 |
| PageUp、PageDown | 直前・直後の開始位置へ循環移動。リージョンなら範囲も呼び出す |
| L | 呼び出した範囲のループを切り替える |
| Shift＋F7、Shift＋F8 | 現在位置のマーカー、または現在の範囲と一致するリージョンを削除 |
| Z、Y、S | 取消、やり直し、別名保存 |
| F10、F12 | 全リージョンのマスター、または全長のマスターと全ステムを別フォルダーに書き出す |

開始は0からの48 kHzフレーム番号、終了位置のサンプルは含めない。目印は曲のテンポを変更しても絶対時間を保つ。マーカーとリージョンで番号は独立。合計4,096件まで。同じ開始位置では最初のリージョンを優先し、重なって表示できない名前は省略する。短く編集して曲の外に残った範囲は移動または削除する。

```sh
./smidja mix-cue Example/disk.json Example/a.json marker 24000 "入口"
./smidja mix-cue Example/a.json Example/b.json region 48000 96000 "A"
./smidja mix-cue Example/b.json Example/c.json rename region 1 "Verse 1"
./smidja mix-cue Example/c.json Example/d.json move region 1 48000 112000
./smidja mix-cue Example/d.json Example/e.json delete marker 1
./smidja cues Example/e.json
./smidja rpp-export Example/e.json Example/with-region.rpp
```

46節の互換範囲に通常のマーカーとリージョンを追加した。ダブルクォートを含む名前の書き出し、動作命令を示す先頭の感嘆符、色や特殊設定を含む指定などは受け付けない。RPPへ渡せない曲はrpp-printでマスターにまとめると、絶対位置の目印も引き継げる。

## 50　クリップを詰める、空白を入れる、中身をずらす

音声クリップを選択してShift＋Deleteで削除すると、同じトラックの後続を削除した長さだけ前に詰める。通常のDeleteでは空白を残す。Shift＋[ または Shift＋] で読み出し位置を10 msずつ前後へずらす。スリップ編集は読み込んだ音声に限る。素材の外には動かせない。いずれも他の行、曲の目印、絶対位置のオートメーションは動かさない。

```sh
./smidja mix-edit Example/disk.json Example/cut.json Part-A split 1 48000
./smidja mix-edit Example/cut.json Example/gap.json Part-A insert-gap 2 12000
./smidja mix-edit Example/gap.json Example/slip.json Part-A slip 2 -2400
./smidja mix-edit Example/slip.json Example/short.json Part-A ripple-delete 1
```

番号は1から。空白は指定クリップの直前に入る。クロスフェードの途中で切り離す操作は先に結合を解除する。

## 51　バスとセンドの配線

Disk EditorのTracks画面でトラックを選びF11を押すと、既存の送り先との間に新しいバスを挿入する。F4で機材を追加できる。Zで取り消す。複数行とセンドには次のコマンドを使う。

```sh
./smidja mix-route Example/disk.json Example/group.json bus Band Part-A Part-B
./smidja mix-route Example/group.json Example/fx.json aux Return Part-A 0.25
./smidja mix-route Example/fx.json Example/send.json send Part-B Return 0.15
./smidja mix-route Example/send.json Example/less.json send Part-A Return remove
./smidja mix-route Example/less.json Example/dry.json remove-aux Return
./smidja mix-route Example/dry.json Example/back.json dissolve Band
```

busは元の主出力が同じ行をまとめる。auxは主出力を残してポストフェーダーの並列経路を作る。リターンの送り先は元の主出力。機材を挿すまで原音も加算されるため、音量に注意。sendで量を指定し直せる。outputで既存の主出力を変更できる。remove-auxは専用リターンとそこへ送るセンドを削除する。dissolveは機材や音量変更、センドなどがない中立なバスを解体して元の送り先につなぐ。曲は必ず別名に保存する。

## 52　トラック、バス、リージョンを一括で書き出す

```sh
./smidja render-stems Example/sections.json Stems FX/*.clap
./smidja render-regions Example/sections.json Regions FX/*.clap
./smidja render-matrix Example/sections.json Chosen Example/jobs.json FX/*.clap
```

最後のコマンドは、次のようなJSON配列で出力を選ぶ。nodeには曲のトラック名、バス名またはmasterを指定する。regionを省略すると全長。各フォルダーにファイル名と範囲の対応表を保存する。

```json
[{"node":"master"},{"node":"Band","region":1},{"node":"Keys","region":2}]
```

ステムは各行の機材、音量、パン、ミュートを適用した後、送り先の処理より前のステレオ信号。同じ信号が個別トラックとバスの両方に含まれるので、再合成時は必要な経路だけを選ぶ。短いトラックの後ろには無音を補う。1回257ファイル、各3時間、総計48時間まで。48 kHz、32 bit浮動小数点WAV。新規フォルダーを指定し、空き容量を確認する。画面での書き出しは再生を止め、完了まで画面操作を待つ。

## 53　複数のWAVを同じ行に置く

配布版を展開して `./ItemsDemo` を起動する。上の行に別のWAVを挿入し、後ろの断片をミュートした例。下の線は音量トリム。再生はSpace、操作一覧は `/`、取消はZ、やり直しはY、別名保存はS。ここからの画面操作はDisk EditorのTracks画面を使う。CLI例は展開直後の配布フォルダーで上から順に実行する。

| 操作 | 結果 |
|---|---|
| 音声行を選んでA、WAVをドロップ | カーソル位置で分割し、挿入分だけ同じ行の後続を送る。もう一度Aで解除 |
| クリップをクリックしてQ | 選択に追加、もう一度で除外。上端の線で確認。Shift＋Qで全解除 |
| Ctrl＋A、Ctrl＋Q | 全行、または今の行の編集可能な音声を選択。Shift併用でF5〜F6と重なるものに限定 |
| Alt＋Q | 同じ素材を使うクリップをまとめて選択 |
| Shift＋左右、Shift＋D、Delete | 10 ms移動、選択全体の幅だけ後ろへ複製、選択を削除 |
| U、V | 個別ミュート、逆再生を切替。行全体のミュートはM |
| 停止中にShift＋J | 同じ行で連続してQ選択した音声を、空白・フェード込みで新しい1素材に結合。行のFXは編集可能なまま残る |

一括編集では選択を確定するとマークを解除する。無効な重なりや負の位置になる候補は採用しない。クロスフェードの両側は一緒に選ぶ。CLIのクリップ番号は各行の時刻順で1から。位置は48 kHzのフレーム。placeは空きに置き、insertは後続を送り、replaceは重なった部分を差し替える。

```sh
./smidja mix-items Example/disk.json Example/added.json insert Part-A Example/asset-16e*.wav 48013
./smidja mix-items Example/added.json Example/gain.json gain Part-A:2 0.375
./smidja mix-items Example/gain.json Example/quiet.json mute Part-A:3 on
./smidja mix-items Example/quiet.json Example/rev.json reverse Part-A:2,Part-B:1
./smidja mix-items Example/rev.json Example/glued.json glue Part-A 1 3
./smidja mix-items Example/glued.json Example/shifted.json move Part-A:1,Part-B:1 480
./smidja mix-relink Example/shifted.json
```

mix-relinkは参照WAVの不足と破損を確認する。不足時は末尾にバックアップフォルダーを指定すると、直下の通常のWAVでSHA-256が一致するものをコピーする。一部しか見つからなければ復元済みのファイルを残し、残りを報告して失敗終了する。既存ファイルの内容が違うときは上書きしない。対象はプロジェクト用に取り込んだ後のWAV。元録音の形式が違う場合は一致しない。プロジェクト共有にはミュート部分や使わなかった範囲を含む参照素材全体の許諾が必要。

## 54　パンチ録音とテイクからの区間採用

1. ループを切り、F5とF6で録音区間を指定する。最短10 ms。Shift＋Rで最大1秒前から再生し、区間だけを新しい行に録音する。末尾で自動停止する。元の行は残る。
2. ループを使い通常録音した場合は、採用したい周の行でShift＋Tを押す。同じ録音で作られた別の周だけをミュートする。グループ情報のある音声・MIDIに対応する。
3. 区間合成では、採用先の音声行でF2を押す。F5とF6で範囲を決め、コピー元の音声行でF3を押す。**二重再生を防ぐにはコピー元の行をMでミュートしておく。** 行のミュートや機材はコピーされない。素材とクリップ固有の音量・ミュート・逆再生は引き継ぐ。
4. 元の1クリップに収まる区間を選ぶ。クロスフェードやフェードの途中など、残す音を変えてしまう切り方は拒否する。境界の自動フェードは未実装。取消はZ。

```sh
./smidja mix-edit Example/disk.json Example/takes.json Part-B mute on
./smidja mix-items Example/takes.json Example/comp.json comp Part-A Part-B 48000 96000
./smidja mix Example/comp.json comp.wav
```

## 55　センド、音量書き込み、フリーズ

- Shift＋F11で選択行から新規バスへ0.25倍で送る。Hで選んだ既存バスにも、送信側の行でWを押すとセンドを作れる。Wでプリ／ポストを切り替え、Shift＋上下で送信量を変える。Shift＋Wで削除。バスの入力がなくなる操作や循環は拒否する。
- プリは行の機材の後、音量トリム・フェーダー・パンの前。ミュートは両方に効く。古い曲と新しいセンドの初期値はポスト。
- Ctrl＋上下で、再生中でも現在位置にトリムを0.05刻みで書き込む。手前に最大10 msの移行区間を設ける。線と点が現れ、次の既存点まで直線補間、次の点がなければその値を保持する。1レーン2,048点まで。連続したTouchやLatchは未対応。
- 停止中にF1で音声またはMIDIの機材までをステレオWAVに固定する。FRZの行で再度F1を押すと解除する。元のクリップと機材を戻し、固定後に調整した音量・トリム・パン・経路は残す。MIDIは解除時点のテンポに従う。外部キー入力、バス、リンクした曲の凍結は未対応。

```sh
./smidja mix-route Example/disk.json Example/parallel.json aux Monitor Part-A 0.25
./smidja mix-route Example/parallel.json Example/pre.json tap Part-A Monitor pre
./smidja mix-route Example/pre.json Example/post.json tap Part-A Monitor post
./smidja mix-freeze Example/disk-fx.json Example/frozen.json Keys FX/*.clap
./smidja mix Example/frozen.json frozen.wav
./smidja mix-thaw Example/frozen.json Example/thawed.json Keys
./smidja mix Example/thawed.json restored.wav FX/*.clap
./smidja compare frozen.wav restored.wav
```

解除には同じ場所のfreeze-*.jsonと元の素材、解除後の再生には元の機材が必要。ローカルでバックアップするときはフォルダー全体を保存する。共有用に書き出すと、凍結行は通常のWAV行になる。復元用データは共有しない。別の行が参照する素材は共有対象に残る。

## 56　音程と長さを別々に変える、出力を測る

停止中に音声クリップを選び、英語配列のセミコロンと引用符のキーで半音下げる・上げる。Shift併用で長さを90%・110%にする。CLIでは変換後のフレーム数と半音数を指定する。長さは0.5〜2倍、変換前後とも0.1秒以上、移調は±12半音。後続を動かさずに重なる場合は拒否する。

```sh
./smidja mix-items Example/disk.json Example/stretch.json stretch Part-A 1 240000 2
./smidja mix Example/stretch.json stretch.wav
./smidja loudness stretch.wav
```

変換にはrubberbandフィルター付きFFmpegを使う。指定長に合わせて末尾を切るか無音を補う。変換中は処理完了を待つ。変換結果は独立したWAVとして保存し、再生時のFFmpegは不要。繰り返し変換すると音質が変わるので、別の設定は取消後に試す。

測定はFFmpegのebur128で48 kHzのモノラル・ステレオWAVに対して行う。統合ラウドネスはLUFS、レンジはLU、真ピークはdBTP。無音や測定時間が足りない項目はnull。0.4秒未満は統合値、3秒未満はレンジを出さない。書き出した音量は変更しない。

## 57　VST3とLV2で音声を加工して凍結する

Linux x86-64で、信頼できる機材のフォルダーを自分で指定する。検査だけでもネイティブコードが実行される。別プロセスでの実行にはタイムアウトがあるが、OSの権限は本人と同じ。プロジェクトを開くだけでこれらの機材をロードすることはない。

手元の機材のパスに書き換えて使う。例はLV2のeg-amp。LV2にはliblilv-0.so.0が必要。

```sh
plugin=/usr/lib/lv2/eg-amp.lv2
./smidja fx-probe "$plugin"
./smidja fx-print Example/disk.json Example/printed.json Part-A "$plugin" gain=-6
./smidja fx-replay Example/printed.json Example/repeated.json Part-A "$plugin"
./smidja mix-thaw Example/printed.json Example/editable.json Part-A
```

- fx-probeでパラメーターを調べる。LV2は単一プラグインのモノ入出力（左右に各1台）かステレオ入出力で、記号と実単位を使う。イベント端子や可変遅延には非対応。
- VST3はステレオ1組、単一音声クラス、一体型と分離型のコントローラーに対応。数値IDと0〜1の正規化値を使う。例としてVOLUNDのPlain Gain.vst3なら `2=0.75`。申告遅延を補正し、有限の余韻を出力する。
- fx-printはトラックの既存FXの後、フェーダーの前でオフライン処理する。既存CLAPのファイルは設定の後に `--` を置いて列挙する。fx-replayは機材のパスの後に既存CLAPを並べる。凍結時の記録から同じ機材と設定で処理し、出力の一致を検査する。機材独自の内部状態全体は保存しない。
- 凍結行はその機材のない端末でもWAVで鳴る。解除には同じフォルダーの復元用JSONと元の素材が必要。解除後は今回の外部処理が外れる。VST3・LV2の常時挿入、専用GUI、楽器入力は今後の対象。

## 58　固定レーンでテイクを組み合わせる

`./LanesDemo` のFrontを選んでO。Roomの波形を左右にドラッグすると離した範囲だけをFrontに採用する。↑↓で選びEnterで全体、Shift＋EnterでF5〜F6の範囲を採用。Zで取消、Yでやり直し、Sで保存、Oで戻る。

自分の録音では、Tracksで採用先をF2で指定し、別の音声行を選んでShift＋F3。ループ録音のグループはShift＋Oで集める。最初のレーンに元の編集を残し、素材と編集内容を最大64レーンまで保持する。追加元の行は二重再生を防ぐためミュートする。元の機材や配線は採用先にコピーしない。

```sh
./smidja mix-lanes Example/disk.json Example/lanes.json Part-A add Part-B
./smidja mix-lanes Example/lanes.json Example/assembled.json Part-A comp 2 48000 96000
./smidja mix-lanes Example/assembled.json Example/restored.json Part-A use 1
./smidja mix-lanes Example/restored.json Example/one.json Part-A remove 2
```

番号は1始まり。compは開始を含み終了を含まない、1個または隙間も重なりもない連続クリップの区間を指定する。採用行と素材・再生位置・向きが一致する箇所を波形下の白線で示す。removeは保管したレーンを外す。採用済みの音と録音ファイルは残る。共有時には不採用の録音やテンポ追従の原音も素材に含まれ得るため、公開範囲と権利を確認する。

## 59　録音用ヘッドホンに独立して返す

初期状態は無効。PipeWireのpw-playを用意し、ヘッドホンを接続した専用出力のnode.nameまたはシリアルを指定する。スピーカーへの回り込みを避け、低い音量から試す。例の出力名は自分の環境に合わせる。

```sh
wpctl status -n
SMIDJA_CUE_TARGET=studio_headphones SMIDJA_CUE_MIC=0.2 SMIDJA_CUE_MIX=0.5 ./LanesDemo
```

長尺画面のマイク録音中だけ、マイクと伴奏（クリックを含む）を別々の倍率でステレオ出力する。倍率は0〜1。録音する声と本線の出力にはこの倍率をかけない。別系統の音が詰まる場合は録音を優先する。遅延はデバイスとバッファーに依存する。各楽器の返しを個別に調整する機能は未対応。

## 60　再生しながら連続して音量を書く

Tracksで行を選択し、ループを切ってSpaceで再生。Ctrl＋T（Touch）またはCtrl＋L（Latch）を押し、マウスを左右に動かす。波形部分の左端が0倍、中央が等倍、右端が2倍。Touchは左ボタンを離すと元の曲線へ戻る。Latchは離した値を保ち、再び押すと調整を再開できる。Spaceで終了、Escで今回の書込を中止。Zで一連の書込をまとめて取り消す。

対象は音量トリム。前後に最大10ミリ秒の接続区間を設ける。密な点は間引く。既存点を含む上限は2,048点。保存とWAV出力には同じ曲線を使う。

## 61　音程を保ったままテンポに合わせる

Tracksの停止中に対象の音声行でCtrl＋F。Alt＋↑↓でテンポ点を編集、Alt＋Deleteで削除する。追従を有効にしたときの素材とテンポ表を保存し、変更のたびにそこから作り直す。再度Ctrl＋Fでその時点の音を確定し、追従を解除する。原音に戻したい場合は解除の前にテンポ表を元に戻す。

```sh
./smidja mix-follow Example/disk.json Example/follow.json Part-A on
./smidja mix-tempo Example/follow.json Example/slower.json 1920 80
./smidja mix-tempo Example/slower.json Example/back.json 1920 remove
./smidja mix-follow Example/back.json Example/final.json Part-A off
```

mix-gridでの基本テンポ変更にも対応する。長さを変更する区間にはFFmpegのrubberbandが必要。0.5〜2倍、最短0.1秒。長い素材では再計算に時間がかかる。逆再生、フェード、重なりは先に結合し、固定レーンと凍結は解除してから使う。追従中は元のクリップを直接編集できない。他の行やフレーム時刻で書いたオートメーションは移動しない。

## 62　作品をWebで聴けるようにする

Linux配布版を展開した場所で実行する。配布版の例を自分の曲のパスに置き換えて使う。コマンドはネットに送信せず、新しいZIPを作る。自分でWeb配布を許可できる素材・作品だけを使う。

```sh
./ShareWeb Example/disk-fx.json song.zip
```

作品名、作者、利用条件を順番に入力する。機材設定を見せる場合だけ `y` を選ぶ。完成WAVのダウンロードを含む掲載内容を確認し、配布できる場合は `WEB` と入力する。空のまま確定すると中止。元の録音・編集用データはこの手順では入らない。最後に出るSHA-256をZIPとは別に保管する。既存ZIPには上書きしない。

1. `./smidja share-check song.zip 保存したSHA256` で内容を検査する。検査で保証するのは保存時との一致。入力した権利や配信先の認証までは扱わない。
2. 空のフォルダーにZIPを展開し、そこだけをローカルの静的サーバーで開く。例は `python3 -m http.server 8000 --bind 127.0.0.1 --directory 展開先`。ブラウザーで http://127.0.0.1:8000/ を開き、音、表記、設定、配布ファイルを確認する。機材を使った加工後の音に非公開の会話などが混ざっていないことも確認する。
3. 公開時は新しい配信先に展開した中身だけを配置する。ZIPを直接受け付ける静的ホストならそのZIPを使う。ルートにindex.htmlが来るようにし、制作フォルダーや許諾ファイルは置かない。対象者を制限する場合はホスト側で認証を設定する。
4. HTTPSで公開先を開いて再生と途中移動を試し、「リンクをコピー」でページのURLを取得する。コピー時にクエリとフラグメントは外す。リンクを渡してもアクセス権は付与されない。許諾を狭めて再配布する場合は旧ファイルやCDNキャッシュの残存に注意する。

### 公開範囲を細かく決める

35節の `share-plan` で許諾ファイルを作る。作品名等を記入し、許可する範囲を明示する。古い許諾ファイルにない新項目はfalseとして扱う。

| 設定 | 配布内容 |
|---|---|
| mix_distribution と web_distribution | 両方trueのときだけWeb用ZIPを作る。16ビット試聴音声、32ビット浮動小数点の完成WAV、表記と内容一覧が入る |
| recipe_distribution | ミュート行とバイパス段を除いた対応機材の種類と設定値を画面とrecipe.jsonに掲載。自動化は対象パラメーター名だけ。機材の動的な状態や凍結前の機材は復元しない |
| project_distribution と complete_wav_files の全項目 | session.zipを追加。トラック名、機材設定、編集内容、隠したテイク、追従元、未使用部分を含む全参照WAVが対象。レシピ表示がオフでも編集用データから設定が読める。権利を個別に確認する |

```sh
./smidja share-plan Example/disk-fx.json review.json
# review.jsonの対象・許諾を確認し、必要な項目だけ手元で変更する
./smidja share Example/disk-fx.json review.json Preview FX/*.clap
./smidja share-web Example/disk-fx.json review.json Release.zip FX/*.clap
```

shareは手元の確認用。Web用の最終確認はshare-webのZIPで行う。編集用を渡すときはsession.zipを展開してsession.jsonを開く。使用機材のバイナリや凍結解除用の履歴は同梱しない。リンクされた別プロジェクトは先にWAV化する。機材のない環境では試聴音声または完成WAVを聴ける。

### 再生環境と制限

外部フォントやCDN、ログイン、アクセス解析は不要。日本語・英語の切替は操作表示のみ。波形で移動、Spaceで再生・停止、リピート、消音に対応。小画面では端末の音量を使う。作品情報から利用条件と配布物を確認できる。JavaScriptを無効にした場合はブラウザー標準の再生操作と直接リンクを使う。

48 kHzステレオで完成WAVと試聴用を合わせて毎分約35 MB。16ビット変換時には範囲外をクリップする。全長とホストのファイル上限、ZIP64対応、展開時の空き容量に注意。音声にはaudio/wavとHTTP Rangeに対応する配信先を推奨する。部分取得のできないホストでは96 MiBまでの音声を初回シーク時に読み直す。長尺の途中移動には部分配信が必要。波形は完成音から作り、ジャケットと機材アイコンは図案。周波数応答の測定図ではない。

## 63　Linux版を導入し、最初の曲を再生する

対象はLinux x86-64、glibc 2.39以上、SDL2です。Ubuntu 24.04などを想定しています。OS本体や他のアプリは更新しませんが、パッケージ管理で必要な依存ライブラリの追加を求められる場合があります。まだ開発版なので、制作中の曲は複製して使ってください。

### インストール

署名付きの場合は先に64節の手順で確認する。未署名の開発用ファイルは配布元を別に確認できる場合に限り、.debとSHA256SUMSを取得する。同じフォルダーで次を実行し、対象の.debがOKと出たことを確認してから導入する。展開版だけを取得した場合は、そのファイルがOKであればよい。

```sh
sha256sum --check --ignore-missing SHA256SUMS
sudo apt install ./smidja_0.30.0_amd64.deb
```

アプリ一覧でSMIDJAを選択する。デスクトップ用ランチャーは同梱EQとコンプレッサーを使えるようにする。端末からは次の指定で同じ環境になる。

```sh
smidja start "/usr/lib/smidja/FX/SMIDJA Compressor.clap" "/usr/lib/smidja/FX/SMIDJA EQ.clap"
```

管理者権限を使わずに試す場合は、チェック済みのtar.gzを新しいフォルダーに展開し、展開先で `./Start` を実行する。展開版には `Example/` とデモ用スクリプトがある。0.30.0では同梱の練習譜からデモを再作成しているため、過去のガイドに登場する一部の音声素材や曲名は異なる。インストール版には新規起動用の譜面デモ、機材2種、CLI、`/usr/lib/smidja/ShareWeb`、同じ場所のManual.mdとライセンスを収録している。

### 起動画面

| 操作 | 動作 |
|---|---|
| D | 同梱の譜面を新しいセッションにコピーして開く。Spaceで再生、Pで音符、Tでトラック、Sで別名保存、EでWAV出力 |
| N | 新しいMIDIトラックを作成 |
| R | マイク録音を開始。もう一度Rで終了 |
| F1 | 操作ガイドを表示 |
| F8 | 報告用の下書きを端末上に保存。送信しない |

アプリ一覧、引数なしの `./Start`、`smidja start` は `~/Music/SMIDJA/Session-001/` から空いている番号を使う。既存曲を開いた場合は元のセッションの隣に別名保存する。従来の `smidja studio` と `./smidja` は作業ディレクトリを基準にする。画面下側に新規作成先が表示される。英語UIのため、日本語のパスを画面で正しく表示できない場合がある。

### 更新と取り消し

```sh
smidja --version
smidja update-check release.json
smidja update-check release.json smidja_0.30.0_amd64.deb
```

配布ページからrelease.jsonと該当するパッケージを取得する。上記は今回のファイル名の例。次版ではその版の名前を指定する。比較結果はupdate_available（新版）、same_version（同版）、older_version（旧版）のいずれか。release.jsonだけならpackage_verifiedはfalse。パッケージ指定時は配布名とSHA-256も確認する。照合は配布元の署名確認を代替しない。

新版かつpackage_verifiedがtrueの場合、制作データをバックアップし、アプリを終了してから上と同じapt installで更新する。展開版は新しい場所に展開し、以前の版を残す。自動取得、バックグラウンド通信、管理者権限での自動実行は行わない。0.28以前の展開版からの移行は新規導入と同じ。元のプロジェクトと素材フォルダーを一緒に保管する。

インストール版の削除は `sudo apt remove smidja`。旧版へ戻る場合は退避したプロジェクトと旧パッケージを用意し、削除後に旧版を導入する。新しい形式のプロジェクトが旧版で開ける保証はない。展開版は同じフォルダーに自作の曲や録音がないことを確認してから取り除く。

### 不具合報告

```sh
smidja doctor
smidja bug-report report.md
```

引数のないdoctorは版、OS種別、CPUアーキテクチャ、SDLの版、補助コマンドの有無を表示する。録音デバイスを開かず、外部コマンドを実行しない。bug-reportは同じ情報を含む新規Markdownファイルを作成する。既存ファイルには上書きしない。F8なら `SMIDJA-report-001.md` から空いている番号になる。内容を確認し、再現手順と期待した動作を書き足してから、必要な箇所だけを[GitHubのIssue](https://github.com/kajisho5/smidja/issues/new)に転記する。Issueは公開されるため、録音、個人情報や秘密情報は載せない。

## 64　署名付きの配布物を確認する

署名付きの版では、同じ版の `release.json`、`release.json.sig` と導入したいパッケージを保存する。別の信頼できる経路で入手した配布者のEd25519公開鍵を `trusted.pub` として用意する。OpenSSHの `ssh-keygen -lf trusted.pub` で鍵の指紋を照合する。同じ配布ページの鍵だけを根拠にしない。OpenSSHクライアントが必要。

信頼済みのSMIDJA 0.30.0以降を持っていれば、次を実行する。展開版でも末尾のパッケージ名を置き換えて使える。

```sh
smidja update-verify release.json release.json.sig trusted.pub smidja_0.30.0_amd64.deb
```

署名とファイルの両方が正しければ `signature_verified` と `package_verified` がtrueになる。インストール済みより古い版は拒否する。同じ版は再照合できる。新版の導入には `update_available` の表示も確認する。署名付きのはずのファイルで署名や鍵が欠けている場合、失敗した場合は導入を中止する。通常の `update-check` は署名を検証しない。

### 初回導入と0.29以前の利用者

ダウンロードしたプログラムを実行する前に、信頼済み公開鍵とOpenSSH、Python 3、sha256sumを使う。空の作業フォルダーに4ファイルだけを置く。次は0.30.0の.debを確認する例。成功時に表示された対象ファイルがOKであることを確認する。

```sh
(
  set -eu
  printf 'smidja %s\n' "$(cat trusted.pub)" > allowed_signers
  ssh-keygen -Y verify -f allowed_signers -I smidja -n smidja-release -s release.json.sig < release.json
  file=smidja_0.30.0_amd64.deb
  hash=$(python3 -c 'import json,sys; print(json.load(open("release.json"))["files"][sys.argv[1]])' "$file")
  printf '%s  %s\n' "$hash" "$file" | sha256sum --check -
)
```

署名の対象はrelease.jsonの全バイトで、そこに含まれるファイル名とSHA-256を通じて2種類のパッケージを検証する。サイトの文章や試聴音声、配布時刻、最新版であること、鍵の失効状況までは保証しない。依存関係の一覧は各パッケージ内の `Licenses/dependencies.json` にある。配布ページからも同じ一覧を入手できる。

## 65　セッション一覧と録音の復旧

1. 起動画面で **F2** を押す。通常起動では `~/Music/SMIDJA`、`smidja studio` では作業ディレクトリが対象。直下と直下の `Session-数字` フォルダーから、新しい順に最大256件を表示する。
2. ↑↓、Page Up / Down、Home / End、ホイールで選ぶ。F5で再検索、Escで戻る。Enterかダブルクリックで曲を開く。通常の曲も別名で開きたいときは **C** を使う。
3. Autosave（最新）、Previous（その前）、Partial mic（中断録音）を開くと、同じ場所に `Recovered-001.json` などの空き名でコピーを作る。復旧元は残る。録音は単独のトラックになるので、元の曲への配置は確認し直す。再生後、必要に応じてSで保存する。

元の曲を開いて最新の自動保存が壊れている場合、読み取れる前世代を試し、両方とも使えなければ元の曲を開く。壊れたJSONを置き換える際は `SMIDJA-Damaged-….bak` に退避する。素材の欠落、機材の不足、容量不足、ロックの競合までは修復できない。

録音中は別スレッドで `Mic-partial-….wav` を書き、約1秒ごとにヘッダーとデータを同期する。強制終了直前の音は失われることがある。録音中のファイルは復旧できない。短尺モードで「backup stopped」が出た場合、メモリへの録音は続くが、復旧できるのは書き込みが途切れる前まで。Rで止めて保存する。通常の録音と復旧で作ったWAVの両方を置ける空き容量を用意する。

端末でも一覧と別名復旧を使える。最後の2行では一覧で確認したファイル名に置き換える。

```sh
smidja sessions ~/Music/SMIDJA
smidja recover-session ~/Music/SMIDJA/Session-001/SMIDJA-Recovery-xxxx.json
smidja recover-session ~/Music/SMIDJA/Mic-partial-xxxx.wav
```

VST3・LV2のオフライン処理は別プロセスで監視する。出力WAVが15秒間増えない場合か、処理全体が30秒と入力秒数の3倍の合計を超えた場合は打ち切る。失敗時は元の曲を変更しない。重い機材が時間切れになる可能性がある。信頼できる機材だけを使う。

## 66　大規模なセッションの編集

通常モード、Disk Editorとも音声、MIDI、バスを合わせて256行まで。たとえばバスを8本使う場合、残りは248本。すべての行とマスターを一緒にステム出力すると最大257ファイルになる。総計48時間の上限にはマスターも含む。65行以上の曲は旧版では開けない。

Disk Editorのトラック一覧で固定レーンを閉じて使う。上部には表示中の行番号と総数が出る。

| 操作 | 移動先 |
|---|---|
| Ctrl＋G → 番号 → Enter | 指定した行。テンキーも使える。Backspaceで訂正、Escで取り消し |
| Ctrl＋Home / Ctrl＋End | 先頭行 / 最終行 |
| Ctrl＋PageUp / Ctrl＋PageDown | 6行前 / 6行後。端では先頭か末尾まで |

例として99番だけをミュートするには、Ctrl＋G、9、9、Enter、Mの順に押す。番号は先頭を1とし、バスも数える。範囲外の番号でEnterを押した場合は再入力できる。

初期表示と画像出力では見えている素材の波形を先に作る。移動後は波形が描かれるまでクリップの枠だけが見えることがある。画面外へ移動した素材の波形は解放する。再生と書き出しには画面外のトラックも含まれる。大きな曲はDisk Editorを使い、録音用の行とディスクの空きも確保しておく。

## 67　ソロとマイク録音待機

Disk Editorで **T** を押してトラック一覧に戻る。固定レーンが開いているときは **O** で閉じる。行のボタンとキーボードの操作は次の通り。

| 行のボタン | キーボード | 操作 |
|---|---|---|
| S | Ctrl＋J | 選択した音声・MIDI・バスのソロを切り替える。全解除でマスターへ戻る |
| R | Ctrl＋R | 選択した音声行の録音待機を切り替える。全解除で新規行に戻る |
| M | M | ミュートを切り替える |
| − / ＋ | ↓ / ↑ | 音量の倍率を0.05ずつ変更。範囲は0〜4 |
| 画面上部のMic | R | 録音を開始・停止する。Shift＋RはIn〜Outのパンチ録音 |

行の **R** は録音を開始しない。例えば4行目に録音するにはCtrl＋G、4、Enter、Ctrl＋Rの順に押す。4行目に赤いR1が出たらRで開始、RかSpaceで停止、Sで別名保存。ソロは白、録音待機は赤で表示する。選択行を変えても録音先は変わらない。ソロと待機の設定は曲に保存されない。通常のWAV出力はソロに関係なくミックス全体を使う。

ソロでは対象行のFX、音量、パン、ミュートを通した信号を、送り先に入る前で聴く。下流のバスの音まで確認したいときはそのバスをソロにする。再生中は新しい処理の準備ができてから切り替わる。画面録画の音声には試聴中の信号が入る。

録音待機は最大8行。凍結中、テンポ追従中、MIDI、バスには指定できない。録音前の編集がレーンに残っていない場合は先に退避し、録音区間だけを置き換える。ループでは最後まで録れた最新の周回を採用し、端数も別レーンに残す。完走前に停止した場合はその区間を採用する。フェードなどの保護で自動的に差し替えられない場合は元の編集を残す。Oでレーンを開いて確認し、範囲を指定してShift＋Enterで採用する。Enterだけでは行全体が選択レーンの内容になる。

1行の上限は退避分を含む64レーン。曲が256行でも空きレーンに録音できる。退避用と録音用の空きが足りない場合は開始できない。Zで録音前に戻し、Yでやり直せる。

## 68　複数ソロと同時録音、フェーダー

Disk Editorのトラック一覧（T）で操作する。入力と出力は48 kHz。最初はヘッドホンの音量を下げておく。

1. OSで録音に使う入力機器を選ぶ。録音したい音声行の **R** を順に押す。キーボードならCtrl＋Gで番号を選び、Ctrl＋Rで待機を切り替える。**R1** は機器の入力1、**R2** は入力2を表す。自動割り当てでは待機を途中で外すと後続の番号が詰まるため、録音直前に番号を確認する。
2. **Rキー** で開始し、RまたはSpaceで停止する。複数の機器を束ねる機能はない。入力は既定の1機器から使用する最大の入力番号まで、最大8チャンネルを要求する。実際に使える数と割り当ては機器とOSの設定による。無指定は従来どおりモノラルの新規行。Ctrl＋Shift＋Rで全待機を解除する。
3. 複数入力の開始・停止とループ境界は共通。最も空きの少ない行に合わせて録音可能な周回数を決める。各入力は独立したモノラル信号を左右に複製したWAVになる。全体メーターは録音対象の入力の最大値、独立ヘッドホン返しのマイク音は録音対象の入力の平均。Z / Yで1回の録音全体を取り消し・やり直しできる。
4. **Sボタン** またはCtrl＋Jで複数行をソロにする。Ctrl＋Shift＋Jで全解除。トラックとそのメイン出力先のバスを同時に選ぶと、バス側だけを合算する。並列センドの戻りは独立して選べる。ミュートは維持する。合算時の音量に注意。
5. 行の下部にある横線を左右にドラッグして音量を試聴する。倍率は左端が0、中央が1、右端が4。マウスを離すと1回の編集として確定し、ドラッグ中にEscを押すと元の値に戻る。録音中は操作できない。試聴は先読み済みの音声の後から反映される。Sキーで別名保存する。

## 69　入力番号の固定と入力別メーター

例えば、機器の入力8を4行目に、入力2を7行目に録音する。

1. Disk EditorのTracksで **Ctrl＋G、4、Enter** の順に押し、**Ctrl＋8** で録音待機にする。下線付きの赤い **R8** を確認する。
2. **Ctrl＋G、7、Enter** で7行目を選び、**Ctrl＋2** を押す。R2とR8だけを待機にすると、その2入力だけを別々のモノラル素材として記録する。OSの既定の1台から48 kHzで8入力を開ける必要がある。番号の並びはOSの設定による。
3. **Rキー** で録音を開始する。上部のR番号ごとに直近約100ミリ秒のピークをdBFSで表示する。バーの範囲は−60〜0 dBFS。**!** は録音中に一度でもフルスケールに達した警告。アナログ入力の歪みを断定するものではない。1秒以上−80 dBFS未満だと表示が薄くなり、入力が途絶えると全体に **No input** と出る。
4. **Rキー** または **Space** で停止する。**Z** で全入力のテイクを一括で取り消し、**Y** でやり直せる。**Sキー** で別名保存する。

下線付きの番号は他の行の待機を解除しても固定される。別の行に固定済みの番号は重複指定できない。行のRボタンまたはCtrl＋Rで待機を解除すると固定も外れる。再度Ctrl＋Rを押すと自動割り当てに戻る。自動の行には、固定番号を除いた空き番号を待機順に割り当て直す。録音前に赤い番号を確認する。固定と待機は画面を閉じると解除され、プロジェクトの配線や書き出しに影響しない。

## 70　ステレオ録音と録音前の入力確認

Disk EditorのTracksで音声行を選び、**Ctrl＋Shift＋1〜4** を押す。順に **1/2、3/4、5/6、7/8** のペアを1行に固定する。小さい番号が左、大きい番号が右。**Ctrl＋1〜8** のモノラルと併用でき、合計8入力まで。例えば4行目を7/8、7行目をR2とすると、録音後はステレオ1行とモノラル1行になる。固定済みの入力を重複指定したときは元の割り当てを維持する。

停止中に **Ctrl＋I** で入力確認を開始する。上部のメーターを見ながら機器のレベルを調整する。**Esc**、**Space** または再度 **Ctrl＋I** で終了。**Rキー** で確認を終了して本録音を開始する。切り替え時は入力を開き直す。確認中の音は録音されず、事前録音バッファーはない。確認中に行や設定を変えたいときは一度終了する。

既定ではメーターのみ。事前に音量を下げ、独立したヘッドホン出力をSMIDJA_CUE_TARGETで指定した場合だけ、そこへマイク音を返す。モノラルは中央、ステレオは左右を保ち、各行の返しを平均する。通常のマスターや保存用WAVに返しは混ぜない。

## 71　複数のMIDIポートを同時に録音する

MIDI 1.0では1ポートにつき16チャンネル。LinuxのDisk Editorで最大16ポートを同時に受信する。1台の鍵盤のチャンネル数や同時発音数が増えるわけではない。音声入力8本とは別に管理する。

```sh
./smidja midi-inputs
./smidja midi-new keys.json Keys
./smidja to-disk keys.json disk.json
SMIDJA_MIDI_INPUTS=/dev/snd/midiC1D0:/dev/snd/midiC2D0 ./smidja studio disk.json
```

表示されたRawMIDIデバイスのパスをコロンで区切る。**P** でPianoに移動し、対象トラックを選び **B** で開始、再度 **B** またはSpaceで停止。複数ポートのときは発音したポートごとに新しい行を作り、選択行の設定と配線を引き継ぐ。1ポートだけなら従来の重ね録り。空き行をポート数以上確保する。ループでは各ポートで周回ごとにテイクを作る。入力が途絶えた場合は全ポートを止める。ポートごとのモニターは内蔵音源で最大32音。時刻は画面側で読み取った共通の演奏位置で、機器固有のタイムスタンプには対応していない。

MIDIファイルは各トラックのMIDI Portメタイベントを読み書きする。画面上のポート1がファイルのポート0。編集中の1行は1ポートまで。途中でポートを切り替えるファイルは編集用にトラックを分ける。音色変更とバンク選択はチャンネルごとに保持する。内蔵3音色での試聴は、プログラム32〜39をBass、88〜95をPad、それ以外をKeysに近似する。発音中の音は元の音色を保つ。GMドラムを含む音色の確認には次節を参照。

```sh
./smidja midi-edit keys.json a.json Keys port 1
./smidja midi-edit a.json b.json Keys bank 0 0 0
./smidja midi-edit b.json c.json Keys program 0 0 33
./smidja midi-export c.json parts.mid
```

portは0〜127、bank・bank-lsb・programの引数は順に時刻（四分音符960ティック）、チャンネル0〜15、値0〜127。

## 72　手持ちのSoundFontでMIDIをWAVにする

信頼できるSF2を用意する。音源データは同梱しない。次のコマンドは既存ファイルを上書きしない。

```sh
./smidja sf2-info MyBank.sf2
./smidja sf2-render input.mid MyBank.sf2 output.wav
./smidja session-disk audio.json output.wav
./smidja studio audio.json
```

sf2-infoはバンク0に足りないプログラム番号と、ドラム用128番バンクのプログラム0の有無を表示する。GM認証や全キーの発音保証ではない。sf2-renderはファイルから直接、48 kHz・ステレオ・32ビット浮動小数点WAVを作る。SMF形式0と1の四分音符基準、最大16ポート、各ポートの10番チャンネルを打楽器として扱う。音源の切り替えはバンクMSBとプログラム変更で行う。非ゼロのバンクLSBを指定した変更、使うプリセットの欠損、全編が無音の結果はエラー。曲中のごく小さい音や範囲外のキーだけが鳴らないことはある。

RustySynth 1.3.8のオフライン処理。内部ブロック8フレーム、末尾の余韻は2秒。MIDIは4 MiB・20万イベントまで、SF2は512 MiBまで、出力は余韻込みで3時間まで。SysEx、GS/XG固有の拡張は対象外。SF3とSFZの対応範囲は74節を参照。出力のピークは1を超え得るため試聴前に確認する。出力したJSONには音源とMIDIのSHA-256を含む。配布できない音源は共有物に含めず、利用条件に従って出力WAVを共有する。Pianoで音源を指定する方法は次節を参照。

## 73　PianoでSoundFontを弾く

信頼できる、ローカルに複製してよい **SoundFont 2（.sf2）** を用意する。音源ファイルは別途必要。かんたんな試し方は次の通り。

1. 通常編集またはDisk Editorで **P** を押す。左の一覧から対象のMIDIトラックを選ぶ。空のトラックは **N** で作成できる。
2. **.sf2をPiano画面にドロップ**する。選択中の1トラックに適用される。通常編集では停止して操作する。Disk Editorの再生中の交換は74節を参照。音量を下げて試す。
3. 左の **BANK CH** の左右をクリックしてチャンネルを選ぶ。下の番号の左右をクリックすると、そのバンクで利用可能な曲頭の音色を順送り・逆送りできる。画面は1〜128、MIDI値は0〜127。GMの打楽器はCH 10、標準セットは表示001。音色名はSF2のプリセット名。
4. 左の鍵盤で試聴し、グリッドをクリックして音符を置く。選んだチャンネルは新規の音符に使う。既存の音符をクリックするとその音符のチャンネルと時刻の音色を試聴する。曲中の音色変更は残る。外部鍵盤は **B** で録音し、入力機器側のチャンネルを使う。
5. **Space** で再生、**S** でプロジェクトを別名保存、**E** でWAV出力。**V** は内蔵音源に戻す。**Z / Y** で取り消し・やり直し。SF2を外しても音色変更イベントは残る。

### ファイルから一括で割り当てる

```sh
./smidja session-disk song.json input.mid
./smidja sf2-assign song.json gm.json --all MyBank.sf2
./smidja studio gm.json
./smidja mix gm.json mix.wav
```

`--all` は全MIDIトラックが対象。1行だけなら実際のトラック名を指定する。解除するには最後の引数に `builtin` を指定する。元のJSONと同じフォルダーで新しい名前を使う。

### 別のPCで開く

登録時に音源を利用者の音源フォルダーへ複製する。既定は `$XDG_DATA_HOME/smidja/sf2`、未設定なら `~/.local/share/smidja/sf2`。変更する場合は `SMIDJA_SF2_DIR` に絶対パスを設定する。共有前に音源の利用条件を確認する。プロジェクトには内容のSHA-256だけを記録する。取り消しや解除後も登録ファイルは残る。

移行先では同じ版のSMIDJAで `./smidja sf2-install MyBank.sf2` を実行する。登録結果の識別子がプロジェクトの `sf2` と一致すれば再生できる。欠損・内容の変更・使用するプリセットの欠番はエラー。別の音源にする場合は `sf2-assign` で別名保存する。MIDIファイルだけの受け渡しでは音源の指定は伝わらない。

### 長い曲のシーク

Disk Editorは発音中のサンプル、ペダル、残響を復元するため、必要に応じ曲頭から再計算する。何度も移動する場合は、いったんフリーズすると再計算を省ける。以下のKeysは実際のトラック名に置き換える。空き容量は48 kHzで1分あたり約23 MB必要。素材と復元情報はプロジェクトの隣に残す。

```sh
./smidja mix-freeze gm.json fast.json Keys
./smidja studio fast.json
./smidja mix-thaw fast.json editable.json Keys
```

フリーズにはサイドチェイン入力やテンポ追従などの制約がある。解除後の再生には元のSF2が必要。

### 再生の範囲

トラックごとに独立したRustySynth 1.3.8を使用する。通常編集は事前に発音した音声を再生し、Disk Editorはワーカーがブロック単位で合成する。入力モニターは別の発音器を使う。各発音器の上限は64ボイスで、1音で複数ボイスを使う音源もある。録音時の返しと鍵盤試聴にはトラックのFXやフェーダーは含まれない。ドラムを重ね録りするときは新しいトラックを使う。

音色変更、バンクMSB、サステイン、ピッチベンドに対応。非ゼロのバンクLSBによる音色変更、SysExやGS・XG固有の設定は未対応。各パートの末尾で音源の出力を切る。余韻が必要な場合は左の **+ 1 bar** で長さを延ばす。72節のファイル変換では別途2秒の余韻を付ける。同じポート・同じチャンネルを複数行で共有するSMFは、行をまたぐ制御を編集前にまとめること。プロジェクトの各行は独立して発音する。

## 74　SF3とSFZの読み込み

Pianoでトラックを選び、信頼できる **.sf2、.sf3、.sfz** をドロップする。左の **BANK CH** でチャンネルを、下の番号で曲頭の音色を選ぶ。試聴、録音、保存と解除は73節を参照。

Disk Editorは再生中も交換できる。読み込みと検証を行う間は今の音を再生し、交換先の準備ができたら約10ミリ秒でクロスフェードする。読み込み中の画面操作は待たされることがある。大きい音源や長い曲では反映に時間がかかる。通常編集では停止して交換する。実機の負荷によって途切れる可能性がある。

```sh
./smidja bank-info MyBank.sf3
./smidja bank-install MyBank.sf3
./smidja session-disk song.json song.mid
./smidja bank-assign song.json gm.json --all MyBank.sf3
./smidja studio gm.json
./smidja bank-render song.mid MyBank.sf3 mix.wav
```

- **SF3** はサンプル単位でモノラルのOgg Vorbisを格納したSoundFont 3に対応。圧縮・非圧縮サンプルの混在は未対応。変換前・変換後ともに上限512 MiB。展開時には追加の空きメモリーが必要。非可逆圧縮なので圧縮前の波形との一致は保証しない。
- **SFZ** は下記の範囲を、プログラム0（画面001）の単一楽器へ変換する。通常と打楽器の両方のバンクに同じ楽器を配置する。他の音色番号が残っている場合は、新規トラックで使うか音色指定を編集する。定義ファイルはUTF-8で1 MiB、最大2,048リージョン。
- 登録時に各音源を自己完結したSF2に変換し、73節のローカル音源フォルダーに保存する。プロジェクトの `sf2` と出力JSONの `sf2_sha256` は変換後の内容を識別する。再登録には同じ定義と全サンプルが必要。元のファイルは変更しない。変換や共有が許可されている音源だけを使う。
- `bank-info`、`bank-install`、`bank-assign`、`bank-render` には従来の `sf2-*` 名も使える。直接のWAV出力は末尾に2秒の余韻を付ける。

### SFZの例

```text
<control> default_path=Samples/
<group> key=C4 ampeg_release=0.12
<region> lovel=1 hivel=64 sample=Soft.wav
<region> lovel=65 hivel=127 sample=Strong.wav
```

C4はMIDIノート60。SFZと同じディレクトリ以下のWAVを相対パスで指定する。絶対パス、親への移動、シンボリックリンクは使えない。WAVは8〜192 kHzのモノラルまたはステレオ、整数8/16/24/32ビットまたは浮動小数点32ビット。16ビットに変換する。内蔵リバーブはオフ。

対応する見出しは `control`、`global`、`master`、`group`、`region`。次の指定を読み取る。

- `default_path`、`sample`、`key`、`lokey`、`hikey`、`pitch_keycenter`、`lovel`、`hivel`
- `volume`（−57.6〜0 dB）、`pan`（モノラルで−100〜100）、`transpose`（±120半音）、`tune`（±99セント）
- `ampeg_attack`、`ampeg_release`（0〜100秒、SoundFontの単位に近似）
- `loop_mode` は `no_loop`、`loop_continuous`、`loop_sustain`。ループ時は `loop_start` と `loop_end`（最終フレームを含む）を明示する。

未対応の命令、キースイッチ、ラウンドロビン、外部定義の読み込みなどはエラーにする。対応範囲でも他のサンプラーと音が異なる場合がある。

## 75　MIDIをポート別・チャンネル別にWAV化する

```sh
./smidja bank-stems song.mid MyBank.sf3 ByPort port
./smidja bank-stems song.mid MyBank.sf3 ByChannel channel
```

発音イベントのあるポート、またはポートとチャンネルの組み合わせごとに、48 kHzステレオWAVを作る。同じ番号のチャンネルもポートが違えば別ファイルになる。先頭の無音、テンポ変更、最終休符と末尾の余韻2秒を含め、全ファイルの長さを揃える。出力先には新しいフォルダー名を指定する。

`port-001-ch-10.wav` は1番ポートの10番チャンネル。番号は1始まり。対応表、ピーク、フレーム数、音源とMIDIの識別子は `stems.json` に保存する。無音のパートやプリセット不足などで処理に失敗した場合は出力フォルダーを公開しない。

各ステムを独立して合成するため、同時発音数の制限や残響の処理により、合算結果が全体の直接変換と異なる場合がある。プロジェクトのFXやバスを含む出力には従来の `render-stems` を使う。
