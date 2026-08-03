# pi4gpio

Raspberry Pi 4（BCM2711）向けの、pigpio後継となるGPIO/SPI/I2C/UART共有アクセス・デーモン。

設計の背景・意思決定の経緯は以下を参照。

- [SESSION_HANDOFF.md](SESSION_HANDOFF.md) — プロジェクトの位置づけ、pigpio不採用の理由、想定課題
- [FEATURE_PRIORITY.md](FEATURE_PRIORITY.md) — 機能優先順位（Tier分け）
- [NETWORK_POLICY.md](NETWORK_POLICY.md) — ネットワーク制御方針
- [MIGRATION_PLAN.md](MIGRATION_PLAN.md) — `rpi-sensor-lib`移行計画
- [VERIFICATION_LOG.md](VERIFICATION_LOG.md) — 実機での動作確認記録
- [FAULT_INJECTION.md](FAULT_INJECTION.md) — 隔離テストと実機systemd障害注入の安全手順
- [EXCLUSIVE_ACCESS.md](EXCLUSIVE_ACCESS.md) — directアクセスをOSレベルで排除する運用

## 現在の状態

`FEATURE_PRIORITY.md`のTier 1（GPIO・I2C・SPI・UART基本読み書き）と
Tier 2（GPIOエッジ検出/通知）を実装し、Raspberry Pi 4実機で検証済み。
Pythonクライアントライブラリ（`clients/python`）も提供する。

Pi4gpio 0.1.2、Pythonクライアント0.1.1、rpi-sensor-lib 0.2.4を使用した
Week09 Ver3の実センサー10項目による24時間17分の連続運転に合格している。
PostgreSQL 8,740行でシーケンス欠損、センサー列NULL、通信異常、サービス再起動は
いずれも0件だった。詳細な受入結果は`VERIFICATION_LOG.md`を参照する。

Pi4gpio本体はGPIO/I2C/SPI/UARTの生の操作、接続単位の排他、切断時の自動解放だけを
担当する。センサー名、値のデコード、妥当性判定、保存・送信周期はクライアント側の
責務であり、本体には含めない。GPIO高速ポーリングの終了待ちも
`idle_timeout_us`で呼び出し側が指定でき、特定の信号プロトコルへ固定しない。

デーモンは異なるバス種別の操作や、過大な転送・待機要求をロック取得前に拒否する。
これにより誤ったクライアント要求がバスを占有したり、無制限にメモリやワーカースレッド
を消費したりすることを防ぐ。

`pi4gpiod`はsystemdサービスとして非rootユーザーで常駐できる。Pi4gpioを経由しない
directアクセスはデーモン自身では検知・遮断できないため、完全な排他が必要な運用では
クライアントunitの`PrivateDevices`・`DevicePolicy`と
`EXCLUSIVE_ACCESS.md`の手順を併用する。

特定アプリケーションを用いた統合・長時間試験の履歴は`VERIFICATION_LOG.md`へ分離して
記録しており、そのアプリケーション固有ロジックはPi4gpio本体のAPI契約には含めない。

## 構成

- `crates/pi4gpio-daemon` — メインバイナリ（`pi4gpiod`）。Unixソケットサーバ・ロック機構・クライアント管理
- `crates/pi4gpio-hw` — ハードウェア直叩き層。`unsafe`を要する操作をこのクレートに局所化する
- `clients/python` — Pythonクライアントライブラリ（`pi4gpio_client`）。`rpi-sensor-lib`等がpi4gpiodと通信するために使う

## ビルド

Raspberry Pi 4（`aarch64-unknown-linux-gnu`）向け:

```bash
cargo build --release --target aarch64-unknown-linux-gnu
```

## テスト

Linux/aarch64環境で実行する。

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
PYTHONPATH=clients/python python3 -m unittest discover -s clients/python/tests -v
python3 -m unittest discover -s scripts/tests -v
```
