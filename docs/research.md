# 先行例と採用候補　2026年12月28日

**優先して比較するのは、操作と配線の分離、音声の再現性、AIの編集を取り消す仕組み。** GitHubのスターは認知度の参考値。実用性は同じ試験素材で判断する。

## MUSAから取り入れたいこと

[公式紹介](https://sigboost.audio/musa/)で確認した仕組みと、SMIDJAでの採用案を分ける。実機での検証は未実施。

| 公式の紹介内容 | 採用案 |
|---|---|
| 本体機能も交換可能な拡張、AIで操作画面を書き換える | メニュー、部品の形、機材、編集手順を独立して交換。Rust側が受け取るのは検査可能な画面定義と操作 |
| MCP、利用者のAPIキー、ローカル保存、生成エンドポイント | ローカル優先。外部AIを交換でき、音声の送信先と費用を事前表示。生成サービスは任意接続 |
| セッション、ドラムラック、専用VST3ブリッジ、Link、ARA2、MIDI 2.0 | 他DAWとの並行利用、同期、装置と録音の互換試験に追加 |
| ステム分離、採譜、ピッチとタイミング、BPM・調・コード、リハーモナイズ、Scala、仮歌 | 非破壊の派生テイクで比較。元の演奏や確定したパートを保護。モデルと音声の利用条件を確認 |
| 映像、可視化、画面録画、逆再生、スクラッチ | 標準録画と映像同期、範囲処理、可視化の拡張を計画 |

## Xの反響

Yahoo!リアルタイム検索の公開結果から、AI DAW、musa DAW、DAW MCP、AIネイティブ DAW、DAW GitHub、REAPER AI、AI DTM DAW、AI DAW open source、DAW エージェント、AI作曲 OSSを確認。取得時の値で、全体の流行や増加率は判定できない。

| 投稿 | いいね | 再投稿 | 要件への反映 |
|---|---:|---:|---|
| [MUSA発表](https://x.com/kuguma/status/2137512269395394578) | 451 | 91 | 人とAIで道具も作る |
| [MCPと演奏・歌唱の工程](https://x.com/bravebass/status/2131904333289779611) | 85 | 6 | AIの作業と人の録音履歴を区別 |
| [AI MIDI Orchestratorの紹介](https://x.com/patchscoop/status/2135662194310386054) | 67 | 8 | 採用済みパートを固定し別案を追加 |
| [Timeless Engineの紹介](https://x.com/yosshibox/status/2137076861159289280) | 14 | 2 | タイミング・音高の編集を独立した操作にする |

## GitHub調査の範囲

[全取得結果をスター順で開く（CSV）](github-stars.csv)

GitHub連携で43検索、各上位100件まで。重複を除いた検索結果764件に、提供メモと技術基盤からの候補を追加。計834の名前を照合し、公開ページで星数を取得した826件を移転先でまとめ、824件を記録した。一般のAIツール、同名の別分野、フォークもCSVに含む。824件すべてがAIネイティブDAWという意味ではない。非公開、検索語外、未索引、取得上限以降は網羅できない。星を取得できない項目はゼロと区別した。

下の2表は関連度で選び、それぞれスター順に並べた。説明はSMIDJA向けの採用・検証案。各製品の実動作や安全性を保証しない。ライセンスは公開ページの表示を手掛かりとし、?・NOASSERTIONは要確認。コード、モデル、素材、フォント、バイナリは個別に原文と配布条件を精査する。GPL・AGPL等の条件を確認せずに取り込まない。採用候補の動作を整理し、自作部分はRustで設計する。

## AIとDAWの操作　37件

| ★ | リポジトリ | ライセンス表示 | 採用・検証したい点 |
|---:|---|---|---|
| 4,934 | [storytold/soundcraft](https://github.com/storytold/soundcraft) | Apache-2.0 | RustでGUI・CLI・AIの編集経路を統一 |
| 3,645 | [ahujasid/ableton-mcp](https://github.com/ahujasid/ableton-mcp) | MIT | トラックとクリップを操作するMCPの粒度 |
| 907 | [tuneflow/tuneflow-py](https://github.com/tuneflow/tuneflow-py) | MIT | 制作工程別に拡張の入力と出力を定義 |
| 455 | [adamjmurray/producer-pal](https://github.com/adamjmurray/producer-pal) | MIT | AIごとのアダプターとスクリプトを分離 |
| 421 | [miskibin/synkopa](https://github.com/miskibin/synkopa) | AGPL-3.0 | 自動操作を1回で取り消す、オフライン解析 |
| 293 | [Conceptual-Machines/magda-core](https://github.com/Conceptual-Machines/magda-core) | GPL-3.0 | 人とAIが同じ音声・MIDI混在トラックを操作 |
| 285 | [MongLong0214/logic-pro-mcp](https://github.com/MongLong0214/logic-pro-mcp) | MIT | 変更後に実際の状態を読み直し検証 |
| 241 | [rosasynthesiz/flstudio-mcp](https://github.com/rosasynthesiz/flstudio-mcp) | MIT | 既存DAWへの接続手順と操作の分類 |
| 234 | [bonfire-systems/reaper-mcp](https://github.com/bonfire-systems/reaper-mcp) | MIT | 録音準備、編集、解析、レンダーのAPI分割 |
| 173 | [xDarkzx/Reaper-MCP](https://github.com/xDarkzx/Reaper-MCP) | Apache-2.0 | REAPERの操作範囲を比較試験に追加 |
| 169 | [TwelveTake-Studios/reaper-mcp](https://github.com/TwelveTake-Studios/reaper-mcp) | MIT | ミックスと納品の連続操作 |
| 146 | [Goldwaterfung/Stratawright](https://github.com/Goldwaterfung/Stratawright) | MIT | CLIと操作ガイドをAI・人で共有 |
| 131 | [op0ai/wav0](https://github.com/op0ai/wav0) | AGPL-3.0 | 音作りを繰り返す操作面 |
| 116 | [dreamrec/LivePilot](https://github.com/dreamrec/LivePilot) | NOASSERTION | 接続診断と導入手順 |
| 84 | [luolianst/tsov](https://github.com/luolianst/tsov) | AGPL-3.0 | 読取権限から始める連携 |
| 59 | [wretcher207/reaper-daemon](https://github.com/wretcher207/reaper-daemon) | MIT | ファイルを介した非同期ジョブ |
| 57 | [mthines/reaper-mcp](https://github.com/mthines/reaper-mcp) | MIT | 変更前後の測定、A/Bスナップショット |
| 44 | [muser-audio/muser](https://github.com/muser-audio/muser) | Apache-2.0 | 複数候補の一括試聴とバス別レポート |
| 25 | [iltempe/openband](https://github.com/iltempe/openband) | MIT | Web試作とデスクトップの装置差 |
| 24 | [heshengtao/ai-daw](https://github.com/heshengtao/ai-daw) | Apache-2.0 | 動作中の曲へMCP経由で編集を反映 |
| 21 | [alacrity-ai/sequenzia](https://github.com/alacrity-ai/sequenzia) | ? | ピアノロールの編集体験 |
| 11 | [cristonj/VibeDAW](https://github.com/cristonj/VibeDAW) | MIT | 人とAIが同じ音符・装置を編集 |
| 10 | [ramigb/ramiwebdaw](https://github.com/ramigb/ramiwebdaw) | AGPL-3.0 | コマンド一覧からMCPの操作を構成 |
| 10 | [hrubiian/daw-ai](https://github.com/hrubiian/daw-ai) | Apache-2.0 | 版の確認、レンダー、ミックス解析と試聴の循環 |
| 9 | [gradetwo/yeban](https://github.com/gradetwo/yeban) | GPL-3.0 | 曲の概要を小節単位に圧縮し差分を渡す |
| 8 | [Eqarx/AgentDAW](https://github.com/Eqarx/AgentDAW) | GPL-3.0 | オフラインの多重トラック処理 |
| 7 | [knobo/aura-daw](https://github.com/knobo/aura-daw) | GPL-3.0 | リアルタイム処理とローカル推論の分離 |
| 6 | [Link2theWorld/melorb-app](https://github.com/Link2theWorld/melorb-app) | NOASSERTION | 変更群をまとめて確定・取消 |
| 2 | [lout33/hackdaw](https://github.com/lout33/hackdaw) | MIT | 人とAIの両方が読める曲データ |
| 1 | [unihad/unidaw](https://github.com/unihad/unidaw) | AGPL-3.0 | 曲の分岐をツリーとして保持 |
| 1 | [nebulusneighbor/icarus](https://github.com/nebulusneighbor/icarus) | GPL-3.0 | Linuxで人・操作機器・AIが同じ操作APIを使う |
| 1 | [kroq86/fastmix-ai](https://github.com/kroq86/fastmix-ai) | NOASSERTION | 計測、変更、再計測、採否を一周させる |
| 1 | [gogoymh/composing-mcp](https://github.com/gogoymh/composing-mcp) | MIT | 帯域とマスキングの比較レポート |
| 0 | [romanbelaire/waveform-mcp](https://github.com/romanbelaire/waveform-mcp) | MIT | 版固定・書き出し前の復旧点 |
| 0 | [artistagentone/agent-daw](https://github.com/artistagentone/agent-daw) | AGPL-3.0 | 開いた曲の履歴とエージェントの共存 |
| 0 | [archydre/agent-daw](https://github.com/archydre/agent-daw) | MIT | ヘッドレスの非破壊編集と復元後のPCM比較 |
| 0 | [apicalshark/vibewhl](https://github.com/apicalshark/vibewhl) | GPL-3.0 | 2段階の音量調整とステム納品 |

## 音声・録画・UI・拡張の関連基盤　39件

| ★ | リポジトリ | ライセンス表示 | 採用・検証したい点 |
|---:|---|---|---|
| 191,702 | [ollama/ollama](https://github.com/ollama/ollama) | MIT | ローカルAIへの任意接続 |
| 130,163 | [earendil-works/pi](https://github.com/earendil-works/pi) | MIT | 複数AIを切り替える仕組み |
| 116,631 | [openai/whisper](https://github.com/openai/whisper) | MIT | 録画字幕と発話位置の検索 |
| 81,889 | [obsproject/obs-studio](https://github.com/obsproject/obs-studio) | GPL-2.0 | 映像ソースの合成、音声トラックを分離 |
| 70,903 | [FFmpeg/FFmpeg](https://github.com/FFmpeg/FFmpeg) | NOASSERTION | 外部プロセスで変換・多重化・解析 |
| 28,590 | [deezer/spleeter](https://github.com/deezer/spleeter) | MIT | ステム分離と再編集 |
| 24,123 | [facebookresearch/audiocraft](https://github.com/facebookresearch/audiocraft) | MIT | 外部生成機能のモデル条件と権利の分離 |
| 20,564 | [a2ui-project/a2ui](https://github.com/a2ui-project/a2ui) | Apache-2.0 | AIが作った配置の段階表示 |
| 20,236 | [vercel-labs/json-render](https://github.com/vercel-labs/json-render) | Apache-2.0 | 登録部品と許可した操作だけで画面を生成 |
| 19,059 | [bytecodealliance/wasmtime](https://github.com/bytecodealliance/wasmtime) | Apache-2.0 | 拡張に渡す資源と権限の制限 |
| 10,585 | [librosa/librosa](https://github.com/librosa/librosa) | ISC | テンポ・オンセット・音高解析の参照 |
| 10,467 | [facebookresearch/demucs](https://github.com/facebookresearch/demucs) | MIT | 分離後の残差評価 |
| 6,611 | [spotify/pedalboard](https://github.com/spotify/pedalboard) | GPL-3.0 | エフェクトの一括処理を比較 |
| 6,308 | [spotify/basic-pitch](https://github.com/spotify/basic-pitch) | Apache-2.0 | ピッチベンド付き音声MIDI変換 |
| 6,022 | [xiph/rnnoise](https://github.com/xiph/rnnoise) | BSD-3-Clause | マイク用ノイズ抑制 |
| 5,894 | [extism/extism](https://github.com/extism/extism) | BSD-3-Clause | 拡張の呼び出し境界 |
| 5,567 | [Ardour/ardour](https://github.com/Ardour/ardour) | NOASSERTION | Linuxの録音・編集・同期の比較 |
| 4,334 | [robbert-vdh/yabridge](https://github.com/robbert-vdh/yabridge) | GPL-3.0 | Windows用機材との連携可否 |
| 4,288 | [modelcontextprotocol/rust-sdk](https://github.com/modelcontextprotocol/rust-sdk) | NOASSERTION | RustでMCPの公開操作を記述 |
| 4,076 | [RustAudio/cpal](https://github.com/RustAudio/cpal) | Apache-2.0 | Linuxでの音声機器列挙と入出力試験 |
| 3,871 | [MTG/essentia](https://github.com/MTG/essentia) | AGPL-3.0 | 素材の自動タグと特徴抽出 |
| 3,596 | [SeaDve/Kooha](https://github.com/SeaDve/Kooha) | GPL-3.0 | Linuxの画面選択と録画開始の手順 |
| 3,317 | [modelcontextprotocol/ext-apps](https://github.com/modelcontextprotocol/ext-apps) | NOASSERTION | AI側の埋め込み操作面 |
| 2,434 | [steinbergmedia/vst3sdk](https://github.com/steinbergmedia/vst3sdk) | MIT | VST3の公式契約と検証 |
| 2,401 | [free-audio/clap](https://github.com/free-audio/clap) | MIT | プラグインとホストの契約 |
| 2,228 | [falkTX/Carla](https://github.com/falkTX/Carla) | ? | 装置探索とホスト隔離 |
| 1,790 | [magenta/mt3](https://github.com/magenta/mt3) | Apache-2.0 | 複数楽器の採譜 |
| 1,555 | [slhck/ffmpeg-normalize](https://github.com/slhck/ffmpeg-normalize) | NOASSERTION | 一括処理の音量測定と補正手順 |
| 1,520 | [Tracktion/tracktion_engine](https://github.com/Tracktion/tracktion_engine) | NOASSERTION | レンダーと編集モデルの分割を比較 |
| 1,395 | [DBraun/DawDreamer](https://github.com/DBraun/DawDreamer) | GPL-3.0 | オフライン処理の比較対象 |
| 854 | [flatpak/xdg-desktop-portal](https://github.com/flatpak/xdg-desktop-portal) | ? | Waylandでの収録対象の許可 |
| 601 | [reaper-oss/sws](https://github.com/reaper-oss/sws) | MIT | 拡張アクションの移行試験 |
| 417 | [cfillion/reapack](https://github.com/cfillion/reapack) | LGPL-3.0 | 拡張の配布・更新・旧版復帰。現行の開発先も確認 |
| 390 | [bilelmoussaoui/ashpd](https://github.com/bilelmoussaoui/ashpd) | MIT | Rustからのポータル利用 |
| 251 | [prokopyl/clack](https://github.com/prokopyl/clack) | Apache-2.0 | RustのCLAPホスト候補 |
| 129 | [helgoboss/reaper-rs](https://github.com/helgoboss/reaper-rs) | MIT | REAPER APIとの型対応 |
| 81 | [Perlence/rpp](https://github.com/Perlence/rpp) | BSD-3-Clause | RPPの読込と再出力の比較 |
| 31 | [bolangi/nama](https://github.com/bolangi/nama) | Artistic-2.0 | 版管理と曲の履歴 |
| 0 | [kajisho5/volund](https://github.com/kajisho5/volund) | Apache-2.0 | 必須基盤。表示、DSP、生成、検査、測定 |

## 朝のメモとの照合

提供メモのdaw-ai、archydre/agent-daw、muserを重点比較対象にする。初回調査時は提供メモからの引き継ぎ。第0.5稿で前2件の公開コードを確認し、archydre版の3試験を合成試験信号で追試した。[研究ノート](paper.md)に条件を記載。MUSAは製品公式、muserは別のGitHubプロジェクト。MAGDA・Clack・Meadowlarkは公開リポジトリを確認。特許、未公開の商用実装、全候補の安定性は未調査。

試験は同じWAV、同じ操作、同じ測定範囲を使う。GUIがなくても編集できるか、装置の状態を含めて復元できるか、レンダーの差が再現するか、採否理由を残せるかを個別に記録する。試験前は「未測定」とする。

## 検索記録

ID 0〜42は下記に sort:stars を加えた検索。43以降は個別候補を照合。件数は重複を除く前。

| ID | 検索・補足 | 件数 |
|---|---|---:|
| 0 | "AI-native" DAW | 44 |
| 1 | "AI-native" "music production" | 11 |
| 2 | "AI DAW" stars:>0 | 12 |
| 3 | "agentic DAW" | 26 |
| 4 | DAW mcp stars:>=5 | 86 |
| 5 | REAPER mcp stars:>=3 | 30 |
| 6 | AI DAW stars:>=20 | 61 |
| 7 | DAW LLM stars:>=3 | 36 |
| 8 | music production agent stars:>=10 | 15 |
| 9 | music source separation stars:>=500 | 10 |
| 10 | audio to midi stars:>=200 | 29 |
| 11 | music generation stars:>=2000 | 21 |
| 12 | music transcription stars:>=500 | 6 |
| 13 | music information retrieval stars:>=500 | 2 |
| 14 | AI mastering stars:>=20 | 100 |
| 15 | DAW rust stars:>=100 | 12 |
| 16 | reaper rpp stars:>=10 | 9 |
| 17 | AI mixing audio stars:>=50 | 11 |
| 18 | music copilot stars:>=10 | 11 |
| 19 | daw agent stars:>=5 | 55 |
| 20 | DAW linux stars:>=300 | 18 |
| 21 | vst AI stars:>=50 | 11 |
| 22 | music production MCP stars:>=10 | 12 |
| 23 | audio editor AI stars:>=100 | 6 |
| 24 | AI MIDI stars:>=100 | 21 |
| 25 | DAW topic:artificial-intelligence | 11 |
| 26 | DAW topic:ai | 94 |
| 27 | topic:ai-daw | 8 |
| 28 | topic:music-production topic:ai | 85 |
| 29 | topic:reaper stars:>=100 | 17 |
| 30 | "AI-native" "digital audio workstation" | 14 |
| 31 | "AI-first" DAW | 7 |
| 32 | "agent-native" DAW | 7 |
| 33 | "AI-powered DAW" | 12 |
| 34 | "AI music production" DAW | 12 |
| 35 | topic:music-production topic:llm | 48 |
| 36 | "AI mastering" audio | 34 |
| 37 | "AI mixing" music | 10 |
| 38 | "AI-native" MIDI | 16 |
| 39 | "DAW" "Claude" stars:>=10 | 34 |
| 40 | "AI-native" "audio editor" | 1 |
| 41 | "AI MIDI Orchestrator" | 0 |
| 42 | "music production" "local-first" | 13 |
| 43 | 補足候補（指定） | 34 |
| 44 | 補足候補（動的UI・AI・拡張基盤） | 15 |
| 45 | 補足候補（FFmpeg・ホスト・連携） | 8 |
| 46 | 補足候補（画面収録） | 5 |
| 47 | 補足候補（提供メモ・関連基盤） | 22 |

公開ページで星数未取得　AxonAudio91/Klyne、Lifestylerr/DAWD、Mawsome-Agency/harmonic、TanayGhanshyam/crispy-octo-guide、ameobius/opendaw-mcp、clap-rs/clack、ffmpeg-rs/ffmpeg-next、sox-ng/sox_ng
