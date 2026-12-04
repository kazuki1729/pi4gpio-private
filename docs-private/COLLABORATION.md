# Pi4gpio共同開発ガイド

## 最初に読む案内

Pi4gpioはRaspberry Pi 4のGPIO・I2C・SPI・UARTをRust製daemonから仲介し、接続ごとの
資源所有権と切断時の解放を管理するプロジェクトです。Python clientが操作の窓口になります。
将来の目標はpigpio互換性、PWM、波形出力、遠隔操作の拡充です。

ここは`kazuki1729/pi4gpio-private`です。日常の実装、設計、Issue、PRをここに集約します。
公開成果物は`ours-labs/pi4gpio`、配備・監視・実環境の証拠は別のPrivate運用正本で管理します。
開発に参加するために運用正本へのアクセスや実機の認証情報を取得する必要はありません。
リポジトリ管理者から招待を受け、アクセスできることを確認してください。

## 現在地と証拠の読み方

2026-11-30にGitHubのdefault branchが`main`であることを確認しました。
案内整理前の基点は`b6d1dbd0cf9fa2e63e43b495f4b61def4501328e`です。
以後は最新mainと、そのSHAに対応するActionsの結果を確認してください。

| 範囲 | 状態と制約 |
|---|---|
| 公開0.1.2 | ローカルGPIO/I2C/SPI/UART、所有権管理、Python client。過去に24時間受入試験を実施 |
| protocol discovery | `hello`によるversion・capability照会を実装 |
| pigpiod部分互換 | loopback限定の実験的frontend。対応コマンドはsupport matrixを参照。全面互換の主張はしない |
| 通知 | handle・report framing・bounded queueの基盤。外部入力を連続取得するhardware samplerは未接続 |
| DMA | 計画、ABI、ioctl transport、provider leaseの抽象契約とhardware-free試験。実働kernel backendは未完成 |
| PWM・波形・遠隔操作 | 一部基盤は存在するが、製品全体の実機受入・精度保証は未完了 |

過去の合格記録は現在の配備や連続運用を保証しません。運用は2026-09-30に承認のうえ停止した
記録があります。開発者が監視timerや実機serviceを独断で再開しないでください。

## コードと文書の入口

- [`crates/pi4gpio-daemon`](../crates/pi4gpio-daemon)：通信、request処理、所有権管理
- [`crates/pi4gpio-hw`](../crates/pi4gpio-hw)：hardware操作と試験用の抽象契約
- [`clients/python`](../clients/python)：Python clientと回帰試験
- [`protocol`](../protocol)：protocol、support matrix、互換試験
- [`scripts`](../scripts)：開発・検証補助。実機操作scriptは実行前に内容を確認
- [`docs/CAPABILITIES.md`](../docs/CAPABILITIES.md)：公開版と未Release機能の境界
- [`docs/DECISIONS.md`](../docs/DECISIONS.md)：採用した設計判断。DMAは末尾の決定も読む
- [`PIGPIO_SUPERSET_ROADMAP.md`](../PIGPIO_SUPERSET_ROADMAP.md)：目標と受入条件。実装済み一覧ではない
- [`PRIVATE_DEVELOPMENT.md`](../PRIVATE_DEVELOPMENT.md)：開発正本・運用正本・公開正本の関係

古いhandoffやtest-preparation文書は履歴資料です。現在の手順はCI、対象コード、上記文書を
照合してください。記述が食い違う場合は、Issueに対象SHAと箇所を示して相談します。

## 実機なしで始める

LinuxまたはWSLの作業用環境にGit、Rust（`rust-toolchain.toml`に従う）、Pythonを用意します。
WindowsネイティブでLinux hardware crateの実行成功を前提にしません。

```bash
git clone https://github.com/kazuki1729/pi4gpio-private.git
cd pi4gpio-private
git switch main
git pull --ff-only
git switch -c feature/short-topic
python3 -m venv .venv
. .venv/bin/activate
python -m pip install -e clients/python
```

まずPythonのhardware-free試験を実行します。

```bash
python -m unittest discover -s clients/python/tests -v
python -m unittest discover -s protocol/tests -v
```

Rust変更時はCIと同じ基本checkを実行します。

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace
cargo test --workspace
```

完全なmatrix、aarch64 cross-build、Private script試験の実行方法は
[CI](../.github/workflows/ci.yml)と[Private試験workflow](../.github/workflows/private-operations.yml)を
正本とします。kernel関連変更では該当workflowと専用testも確認してください。
失敗・skip・未実行はそのままPRへ書き、実機合格へ読み替えません。
通常の開発環境でsudo、module load、GPIO出力、配備scriptの実行は不要です。

## 最初に取り組める作業

次は候補であり、担当割当や完了済みIssueではありません。着手前に既存Issue・PRを確認し、
一つのIssueで目的、対象path、受入条件を決めます。

1. capability文書とsupport matrixの記述をコード・testと照合する。
2. fake backendでprotocolの不正入力、境界値、切断時cleanupの回帰試験を増やす。
3. DMA契約の未実装境界を確認し、hardware-freeな変更単位を提案する。

kernel patch、DMA resource取得、mmap、実機波形の実装は影響が広いため、設計Issueで
対象kernelと所有権・停止順序・検証方法を合意してから進めます。

## PRとレビュー

1. mainからtopic branchを作り、同じfileを編集する作業は担当者間で調整します。
2. 目的、変更点、実行したtestと結果、未実行範囲を日本語でPRに記載します。
3. 公開API・protocol変更は互換性と関連文書、hardware変更は安全停止と実機受入条件を示します。
4. 対象SHAのCIとレビューを確認してから管理者がmergeします。未完了はDraft PRを使います。

branch protectionやreview必須設定が有効であるとは、この手順だけでは保証しません。
レビュー担当・merge権限は管理者と確認します。候補SHAが更新されたという理由だけで
利用者へ再承認を求める必要はありません。

認証情報、実host、raw運用logをcommitしないでください。実機service操作、配備、kernel更新、
再起動、公開は通常のcode reviewとは別の承認対象です。
OURS Labs公開は管理者の個別承認と公開前監査を経ます。このPrivate文書は公開しません。
