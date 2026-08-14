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

- protocol operationの全variantと将来のpigpiod frontendを同じ期待値fixtureで検証するconformance matrixの拡張
- hardware PWM backend
- DMA waveform backend
- remote transportと認証・認可
- pigpiod互換frontend

## 運用上の境界

今回の変更は開発用Private正本の内部基盤であり、新しい公開capabilityは追加しない。稼働中の30日検証環境への配備、service再起動、設定変更、OURS Labs公開正本への昇格は別の承認と検証を要する。
