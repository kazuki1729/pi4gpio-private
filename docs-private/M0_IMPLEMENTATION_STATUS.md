# M0 実装状況

確認日: 2026-08-15

## 完了済み

- native protocol v1 の bus-free `hello` と capability negotiation
- native protocol と pigpiod command の機械可読対応表
- native wire request から分離した型付き内部 command / edge event / error 境界
- generation ID付きresource leaseによるownership境界
- frontend共通decode contractとnative frontend conformance harness
- 実機出力を行わない GPIO timeline compiler と決定論的 scheduler
- timeline の件数、期間、GPIO mask、時刻順、set/clear競合、時刻overflowの事前検証

## 未完了

- 将来のpigpiod frontendをnative frontendと同じ期待値fixtureで検証するadapter実装
- hardware PWMのdaemon command dispatch・wire capability・電気的波形受入
- DMA waveform backend
- remote transportと認証・認可
- pigpiod互換frontend

## 運用上の境界

今回の変更は開発用Private正本の内部基盤であり、新しい公開capabilityは追加しない。稼働中の30日検証環境への配備、service再起動、設定変更、OURS Labs公開正本への昇格は別の承認と検証を要する。

hardware PWMの初期backend contract、fake backend、Linux sysfs backendは実装済みである。読み取り専用preflightにより、実機overlay、2 channelのkernel公開、GPIO 12/13のalternate function、group write権限、channel未使用を確認した。続く単発受入でchannel 0のexport、1 kHz・25% duty相当の10秒enable、disable、duty 0、unexport、既存service継続を確認した。daemon内部では物理channel単位のgeneration付きlease、alias GPIO競合防止、stale handle拒否、disable成功前にunlockしないfail-closed cleanupを追加した。電気的な実波形、周波数精度、jitter、音声との同時利用は未検証であり、公開capabilityとしては引き続き未提供とする。詳細は`docs-private/HARDWARE_PWM_PREFLIGHT_20260815.md`を参照する。
