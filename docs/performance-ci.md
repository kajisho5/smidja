# Linux版の性能を継続して確認する

[Linux DAW performance](https://github.com/kajisho5/smidja/actions/workflows/performance.yml) は全ブランチへのpush、プルリクエストの作成・更新・再オープン、手動実行で動く。複数コミットの一括pushでは先端を測る。PRではGitHubのマージ結果を測る。

## 結果の見方

Actionsの各実行のSummaryに基準版と対象版のSHA、各項目の中央値、差、許容上限、超過した回数が出る。赤いチェックのときは、まず性能低下と計測失敗を区別する。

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
| 30秒のWAV出力 | 25% | 80 ms |

## 測定条件

[0.31.0の基準コミット](https://github.com/kajisho5/smidja/commit/9a0b71c9db9f3d324587fdf303a1376626f3efec) と対象版を同じUbuntuランナーでsccacheを使ってreleaseビルドする。基準を固定することで、小さな負荷増加の累積も追える。基準の更新は変更理由と新旧の結果を確認した上でワークフローの `BASELINE` とこの文書を同時に修正する。

Rustで異なるテスト信号を8本生成し、基準版で共通のディスクプロジェクトを作る。48 kHz、ステレオ、各30秒、等倍、FXなし。各版の書き出しを1回ずつ予備実行し、5組の試行で先に動かす版を交互に入れ替える。WAVの書き出し時間にはプロセスの起動と終了を含める。毎回、288万サンプルを生成時の合計値と照合する。

Xvfbの1280×900画面で、起動から再生線の表示を検出するまでを計測する。停止中3秒、再生中5秒のCPU時間と各区間末の常駐メモリをLinuxのprocfsから読み、再生線の移動も検証する。計測対象はエディター本体。配色や表示位置を変えるときは [画面検出](../studio/examples/performance/main.rs) も確認する。

これは仮想音声出力での相対比較。実機の低遅延性能、音切れ、FXやMIDIの負荷は別途検証する。[Ardourとの比較](performance-031.md)とは信号や起動検出、待機時間が異なる。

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
  timeout 300 studio/target/release/examples/performance \
  "$tmp/reference/studio/target/release/smidja" studio/target/release/smidja "$tmp/results"
git worktree remove "$tmp/reference"
```
