# Linux版の性能を継続して確認する

[Linux DAW performance](https://github.com/kajisho5/smidja/actions/workflows/performance.yml) は全ブランチへのpush、プルリクエストの作成・更新・再オープン、手動実行、毎日03:23（日本時間）の定期実行で動く。予約時刻はランナーの混雑で遅れることがある。複数コミットの一括pushでは先端を測る。PRではGitHubのマージ結果を測る。

## 6つの試験

同じビルドを6台の独立したUbuntuランナーで並行して測る。試験間ではマシンが異なるため、各ジョブ内の数値を比較する。1件の失敗でほかの計測を中断しない。

| ジョブ | 素材と処理 | チェック内容 |
|---|---|---|
| standard | ステレオ8本、30秒 | 起動、停止と再生のCPU・RSS、WAV出力時間、全サンプル |
| wide | ステレオ64本、各12秒 | 64本で同じ項目を検査 |
| tracks128 | ステレオ128本、各12秒 | 同上と最終行の編集・保存 |
| tracks256 | ステレオ256本、各12秒 | 同上と最終行の編集・保存 |
| fx | ステレオ8本、各12秒、各トラックに4段のCLAP | 合計32インスタンス。余韻を含めたPCMと性能を比較 |
| soak | ステレオ8本、65秒を繰り返し再生 | 連続再生の音声、再生線、CPU・RSSの増加を監視 |

## 結果の見方

standard、wide、tracks128、tracks256、fxの各ジョブのSummaryに基準版と対象版のSHA、各項目の中央値、差、許容上限、超過した回数が出る。赤いチェックのときは、まず性能低下と計測失敗を区別する。

- **FAIL** は、対象版の中央値が上限を超え、かつ5組のうち3組以上で各回の上限も超えた項目。差は対象版から基準版を引いた値。CPUは1コアを100%としたパーセントポイント差。
- **Measurement incomplete** はビルド失敗、再生線の停止、PCM不一致などで測定が完了しなかった場合。ジョブのログで原因を確認する。
- 成果物の `metrics.json` に各5回の値、`summary.md` に集計表、`environment.txt` にコミットと実行環境、`run.log` に計測ログを保存する。途中で止まった場合は生成済みのファイルのみ。保存期間の指定は90日。

初期上限は基準値に「基準値×許容率」と「最小許容差」の大きい方を足す。例えば再生時の基準CPUが5%なら、上限は7%。設定は [report.rs](../studio/examples/performance/report.rs) で管理する。

| 計測対象 | 許容率 | 最小許容差 |
|---|---:|---:|
| 起動から再生線の初回表示 | 30% | 120 ms |
| 停止中と再生中のRSS（それぞれ） | 15% | 4 MiB |
| 停止中のCPU | 50% | 1ポイント |
| 再生中のCPU | 30% | 2ポイント |
| WAV出力 | 25% | 80 ms |

## 測定条件

standard、wide、fx、soakは[0.31.0の基準コミット](https://github.com/kajisho5/smidja/commit/9a0b71c9db9f3d324587fdf303a1376626f3efec) と対象版を同じUbuntuランナーでsccacheを使ってreleaseビルドする。基準を固定することで、小さな負荷増加の累積も追える。基準の更新は変更理由と新旧の結果を確認した上でワークフローの `BASELINE` または `SCALE_BASELINE` とこの文書を同時に修正する。

0.31.0は最大64行のため、tracks128とtracks256には[256行に対応した最適化前の版](https://github.com/kajisho5/smidja/commit/81c0f4233b6657738f7d6be1c771b01431590692)を使う。測定の前に対象版で範囲外の番号を入力し、再入力と訂正で99行目へ移動してミュートする。別の移動をEscで取り消した後、Ctrl＋End、音量を下げる、取り消し、やり直し、保存を実行し、コピーで99行目だけがミュートされ、音量は最終行だけが0.95、ほかは1.0で、元のプロジェクトが変更されていないことを確認する。

Rustでトラックごとに異なるテスト信号を生成し、基準版で共通のディスクプロジェクトを作る。48 kHz、ステレオ、等倍、長さは上表の通り。各版の書き出しを1回ずつ予備実行し、5組の試行で先に動かす版を交互に入れ替える。WAVの書き出し時間にはプロセスの起動と終了を含める。standard、wide、tracks128、tracks256は全サンプルを生成時の合計値と照合する。

standardは仮想音声ドライバー（SDL dummy）のときだけ、測定前に対象版で4行目と7行目を録音待機にして複数ソロの切り替えと全解除を行い、最終行へ移動する。録音試験用の子プロセスだけをSDL diskに切り替え、振幅が異なる8入力のうちCtrl＋Iで入力確認を開始し、入力7/8を4行目の左右、入力2を7行目の両側に録音する。各WAVの左右全サンプルを指定した入力と照合する。取り消しとやり直しを経て保存したコピーに各録音行の退避と録音の2レーンがあり、録音フレーム数が一致し、ほかの行と元ファイルに変更がないことを検査する。

fxは指定リビジョンのVOLUNDでSMIDJAのEQとコンプレッサーをビルドし、両版で同じバイナリを使う。順にEQ（mid +3）、コンプ（threshold −52）、EQ（high −3）、コンプ（threshold −58）。処理で波形が変化することを確認し、基準版の出力を正解として全試行を照合する。プラグイン自体の旧版比較は含まない。

Xvfbの1280×900画面で、起動から再生線の表示を検出するまでを計測する。停止中3秒、再生中5秒のCPU時間と各区間末の常駐メモリをLinuxのprocfsから読み、再生線の移動も検証する。計測対象はエディター本体。配色や表示位置を変えるときは [画面検出](../studio/examples/performance/main.rs) も確認する。

これは仮想音声出力での相対比較。実機の低遅延性能、音切れ、ほかのFXやMIDIの負荷は別途検証する。[Ardourとの比較](performance-031.md)とは信号や起動検出、待機時間が異なる。

## 連続再生の判定

pushとPRは100秒、定期実行と手動実行は1,800秒。基準版で作ったプロジェクトを対象版だけで再生する。65秒は1分のループキャッシュ上限を超えるので、周回後も読み込みが続く。10秒おきに再生線の進行とCPU・RSSを記録し、結果を `timeline.json` に残す。

- 20・30・40秒付近の3点の中央値と最後の3点の中央値を比較する。RSSが16 MiB超、またはCPUが5ポイント超増えた場合は失敗。
- SDLのディスク出力で仮想デバイスへ送ったステレオ音声を収録し、ループ境界も含め、左右の全サンプルを合計値と照合する。開始前と停止時の無音を除き、欠落、余分な無音、順序のずれ、1秒以上の無音の末尾を検知する。収録ファイルは一時ディレクトリ内だけに置く。
- 仮想デバイスの時計は実時間と異なる。検証できた音声の秒数が経過時間の90〜120%を外れた場合も失敗。実機のオーディオドライバーの限界やクロック精度を示す値ではない。

## 手元で再現する

LinuxでRust、sccache、SDL2開発パッケージ、Xvfb、xauth、xdotool、ImageMagickのimportを用意し、リポジトリのルートから実行する。

```bash
set -e
export RUSTC_WRAPPER=sccache
tmp=$(mktemp -d)
git worktree add --detach "$tmp/reference" 9a0b71c9db9f3d324587fdf303a1376626f3efec
(cd "$tmp/reference/studio" && cargo build --locked --release --features desktop --bin smidja)
(cd studio && cargo test --locked --release --features desktop --example performance)
(cd studio && cargo build --locked --release --features desktop --bin smidja --example performance)
SDL_VIDEODRIVER=x11 SDL_AUDIODRIVER=dummy xvfb-run -a -s '-screen 0 1280x900x24 -nolisten tcp' \
  timeout 600 studio/target/release/examples/performance \
  "$tmp/reference/studio/target/release/smidja" studio/target/release/smidja "$tmp/results"
git worktree remove "$tmp/reference"
```


最後の計測コマンドの末尾に `wide`、`fx "studio/plugins/eq/build/SMIDJA EQ.clap" "studio/plugins/compressor/build/SMIDJA Compressor.clap"`、または `soak 100` を付けて切り替える。出力先は試験ごとに分ける。FXは[操作ガイド](../studio/README.md)の手順で先に作る。30分の試験は `soak 1800` とし、timeoutを1,980秒以上に延ばす。

128・256本の試験は上記の `git worktree add` のSHAを `81c0f4233b6657738f7d6be1c771b01431590692` に変更し、計測コマンドの末尾に `tracks128` または `tracks256` を付ける。
