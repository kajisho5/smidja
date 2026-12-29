# Linuxパッケージと配布サイトを作る

## Gitから作成する

Linux x86-64で `studio/` から実行する。Rust 1.91以上、sccache、Git、SDL2開発パッケージ、Bash、GNU coreutils、tar、zip、unzip、dpkg-deb、desktop-file-validate、OpenSSHクライアントを用意する。作業用に空のフォルダーを選ぶ。公式ビルドの作業中に個人の曲や手元の機材を入力にしない。

```sh
export VOLUND_ROOT="$PWD/../../volund-build"
git clone https://github.com/kajisho5/volund.git "$VOLUND_ROOT"
git -C "$VOLUND_ROOT" checkout --detach "$(cat release/volund-rev)"
release/from-source.sh ../candidate
release/smoke.sh ../candidate
release/check-signing.sh ../candidate
release/from-source.sh ../repeat
diff -qr ../candidate ../repeat
```

- VOLUNDのコミットと未変更の状態を確認し、コンプレッサーとEQをforgeで生成する。画面側のVOLUNDは別の固定版。機材のIDとロックはそのまま使う。
- CargoのLinux用メタデータからビルド用を含む外部依存一覧を作り、ライセンス本文とNOTICEを収集する。対象はCargo依存とVOLUNDの機材生成用ソース。OS、外部コマンド、コンパイラーと標準ライブラリの監査は別に行う。midlyとcom-scrape-typesには宣言があるが本文がないため同じ標準ライセンスの本文を同梱し、sdl2-sysにはバインディングのMITとSDLのZlib両方を付ける。未知のローカル依存や本文不足はビルドエラーにする。
- 練習譜と基準PCMを照合し、デモセッション、固定レーンの実画面、試聴ページを生成する。試聴用テンプレートは同梱練習譜の既知の音声だけが対象。音が変わった場合は由来と結果を確認する。個人のプロジェクトには `./ShareWeb` を使う。
- 最後のコミットの時刻をSOURCE_DATE_EPOCHの初期値とし、パッケージ内の日時、権限、ファイル順をそろえる。配布用ビルドでは開発者のCargoディレクトリとソースの絶対パスを置換し、ホームと作業フォルダーのパスが残っていないか本体と機材を検査する。比較するのは同じOS、パス、ツールチェーンと入力での反復ビルド。異なる環境で同じバイナリができるとは限らない。
- GitHub Actionsの「Linux release candidate」は手動実行。Ubuntu 24.04で2回作り、結果が一致したときに未署名の候補だけを7日間保存する。リポジトリの閲覧者が取得できるため、公開を許可した素材だけを使用する。秘密鍵は不要で、タグやReleaseは作成しない。

## 署名

`check-signing.sh` は使い捨ての鍵とコピーだけを使う。署名する前に、配布予定のコミットとライセンス、素材の権利、インストール、更新、削除、設定と曲の保持を確認する。新たな依存の条件や実機の入出力も確認する。承認済みのEd25519署名鍵をサイトと作業ツリーの外に保管し、対応する公開鍵と指紋を独立した経路で利用者に知らせる。

```sh
release/sign.sh ../candidate /secure/smidja-release /secure/smidja-release.pub
```

署名は信頼済みのローカルビルドで2パッケージと版を確認した後に行う。両ファイルがその公開鍵で検証できた場合だけrelease.json.sigを追加し、サイトの手順を切り替える。既に署名済みの場合は新しい候補を作る。更新情報の署名はサイト全体、試聴ページや作品の署名を兼ねない。利用者の検証は操作ガイド64節を参照。

## 配布前

- GitHub Releasesの下書きには同じ候補の.deb、tar.gz、release.json、release.json.sig、SHA256SUMS、dependencies.jsonをまとめる。署名後に生成し直さない。利用者と同じ手順でダウンロード、指紋と署名、ファイル照合を試す。
- 静的ホストには出力フォルダーの内容だけを配置する。HTTPS、サブパス、JSON、SVG、WAVとHTTP Range、サポート窓口を確認する。スクリプトは公開や配信先の設定を行わない。
- 従来の `release/build.sh TRUSTED_PORTABLE_ASSETS REVIEWED_PLAYER_DIR NEW_SITE_DIR` は信頼済みの旧教材を再構成する用途に限る。この経路は渡した機材を実行し、Example、ScoreReview、Licensesをコピーする。個人の作業フォルダーを渡さない。現行ビルドの機材、依存関係、許諾と一致するか別に確認する。
