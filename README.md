# SMIDJA

Linux向けのRust製DAWとヘッドレス編集ツール。録音、MIDI・MusicXMLの取り込み、テイク編集、ミックスから、ブラウザーで聴ける静的ページの書き出しまでをひとつの制作環境で試せます。現在は開発版です。

[操作ガイド](studio/README.md) · [仕様](docs/spec.md) · [開発状況](docs/todo.md) · [性能の自動計測](docs/performance-ci.md) · [REAPERとの比較](docs/reaper.md)

## Linux開発版 0.38.0

圧縮SF3とWAVを使うSFZの一部を読み込めます。Disk EditorのPianoでは再生しながら音源を交換できます。MIDIファイルのポート別・チャンネル別WAV出力も追加しました。[動作範囲と使い方](studio/README.md#74sf3とsfzの読み込み)

## Linux開発版 0.37.0

PianoでMIDIトラックを選び、手持ちのSF2をドロップして試聴、打ち込み、鍵盤録音、WAV出力ができます。曲を別のPCへ移すときは同じ音源を登録してください。[手順と制約](studio/README.md#73pianoでsoundfontを弾く)

## Linux開発版 0.36.0

Disk Editorはステレオペア録音、録音前の入力確認、最大16ポート×16チャンネルのMIDI同時入力に対応しました。手持ちのSF2を使ってCLIでMIDIファイルから直接WAVを作れます。[操作ガイド70〜72節](studio/README.md#70ステレオ録音と録音前の入力確認)と[音源対応の範囲](docs/instruments.md)を参照してください。

## Linux開発版 0.35.0

Disk Editorで音声行を選び、**Ctrl＋1〜8** で録音する入力番号を固定できます。録音中は画面上部に各入力のピークと警告が表示されます。[割り当てとメーターの読み方](studio/README.md#69入力番号の固定と入力別メーター)を参照してください。停止中の待機処理と初回の波形表示も改善しました。

## Linux開発版 0.34.0

Disk Editorで複数の音声・MIDI・バスをソロにして聴きながら、1台の入力機器から最大8行に同時録音できます。各行のフェーダーをドラッグして音量を調整できます。[録音先の確認とフェーダー操作](studio/README.md#68複数ソロと同時録音フェーダー)を参照してください。

## Linux開発版 0.33.0

Disk Editorで各行の **S** でソロ、**R** でマイク録音待機、**− / ＋** で音量を操作できます。録音前の編集は固定レーンに残ります。[録音先とテイクの選び方](studio/README.md#67ソロとマイク録音待機)を参照してください。多段CLAPの処理で左右の信号を並べ直す回数も減らしました。

## Linux開発版 0.32.0

トラックとバスを合計256本まで扱えます。Disk Editorでは **Ctrl＋End** で最終行へ移動し、表示範囲に入った素材の波形を順次読み込みます。[操作ガイド](studio/README.md#66大規模なセッションの編集)と[128・256トラックの自動計測](docs/performance-ci.md)を参照してください。

## Linux開発版 0.31.0

起動画面の **F2** から保存済みの曲、自動保存の直近2世代、中断したマイク録音を開けます。[復旧の手順](studio/README.md#65セッション一覧と録音の復旧)と[Ardourとの負荷比較](docs/performance-031.md)を参照してください。

## Linux版 0.30.0

配布ファイルがある場合は[操作ガイド63〜64節](studio/README.md)で照合・導入手順を確認してください。Linux x86-64、glibc 2.39以上、SDL2が対象です。インストール後はアプリ一覧のSMIDJAから、展開版は `./Start` から起動します。

- **D** で練習用の曲を開き、**Space** で再生。**S** で別名保存、**E** でWAVに出力します。
- **F1** で操作案内、**F8** で不具合報告の下書きを作成できます。自動送信はありません。
- 署名付きの更新には、別経路で確認した公開鍵と `smidja update-verify` を使います。未署名の開発版は配布元を確認できる場合だけ試してください。
- 配布する人向けの手順は[パッケージとサイトの作成](studio/release/README.md)にあります。

## ソースからビルド

Rust 1.91以上、sccacheを用意してください。デスクトップ版にはSDL2の開発パッケージも必要です。

```sh
cd studio
RUSTC_WRAPPER=sccache cargo build --locked --release --features desktop
./target/release/smidja studio
```

起動画面にWAVやMIDIをドロップします。外部機材には信頼できるローカルのファイルだけを指定してください。

## 試聴ページを作る

自分でWeb配布を許可できる音源を使います。以下は画面や機材がなくても実行できます。studioディレクトリで、新しい出力名を指定してください。

```sh
RUSTC_WRAPPER=sccache cargo build --locked --release
./target/release/smidja session-disk song.json my-recording.wav
./ShareWeb song.json website.zip
```

作品名と利用条件を確認して、静的ホストに配置可能なZIPを作成します。実際の送信・公開は行いません。音声のダウンロードを含みます。設定の公開、編集用ファイルの扱い、検査方法は[操作ガイドの62節](studio/README.md)にあります。
