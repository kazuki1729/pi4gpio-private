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
- `pwm.hardware` capability、整数の周波数・duty contract、daemon dispatch、Python client API
- 物理PWM channel単位のlease、GPIO alias競合拒否、release・切断時のfail-closed disable
- pigpiod command 86 (`hardware_PWM`) のlittle-endian request decode、result response encode、公式error code対応、型付きPWM command変換fixture

## 未完了

- command 86以外を含むpigpiod frontend共通adapter
- hardware PWMの電気的波形受入と実環境配備
- DMA waveform backend
- remote transportと認証・認可
- pigpiod互換frontend

## 運用上の境界

今回の変更は開発用Private正本にnative PWM capabilityを実装するものであり、OURS Labsの公開capabilityは変更しない。稼働中の30日検証環境への配備、service再起動、設定変更、OURS Labs公開正本への昇格は別の承認と検証を要する。

hardware PWMの初期backend contract、fake backend、Linux sysfs backendは実装済みである。読み取り専用preflightにより、実機overlay、2 channelのkernel公開、GPIO 12/13のalternate function、group write権限、channel未使用を確認した。続く単発受入でchannel 0のexport、1 kHz・25% duty相当の10秒enable、disable、duty 0、unexport、既存service継続を確認した。daemon内部では物理channel単位のgeneration付きlease、alias GPIO競合防止、stale handle拒否、disable成功前にunlockしないfail-closed cleanupを追加した。Private native protocolは`pwm.hardware`を実装し、GPIO 12/13/18/19、`frequency_hz`、0..1,000,000の`duty_ppm`、polarity、enabledを事前検証してからdispatchする。capabilityはdaemon実装の存在を表し、targetのchannel export、pin mux、権限、実波形合格を保証しない。電気的な実波形、周波数精度、jitter、音声との同時利用は未検証であり、OURS Labs公開正本には未提供である。詳細は`docs-private/HARDWARE_PWM_PREFLIGHT_20260815.md`を参照する。

pigpiod互換層は、公式command 86の20-byte request fixtureをlittle-endianでdecodeし、GPIO・周波数・dutyを既存の型付きPWM commandへ変換する段階まで実装した。16-byte result responseはrequestのcommand・p1・p2をechoし、`PI_BAD_GPIO`、`PI_NOT_HPWM_GPIO`、`PI_BAD_HPWM_FREQ`、`PI_BAD_HPWM_DUTY`のsigned resultをencodeする。BCM2711の0..187.5 MHz、duty 0..1,000,000、frequency 0による停止を事前検証する。pigpioと異なりPi4gpioは同一channelのalias GPIO再指定を安全上拒否するため、このfixtureだけではconformantを宣言しない。TCP listener、remote transport、互換表の`conformant`変更は未実施である。
