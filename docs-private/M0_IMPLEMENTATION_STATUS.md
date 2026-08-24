# M0 実装状況

確認日: 2026-08-25

## provider-owned DMA lease contract

- 対象kernel packageを公式source commit `89050b1059997d38d55462b323b099a6436dc10d`へ固定した。
- legacy channel 6、register `0x7e007600/0x100`、interrupt `dma6` specifier 86を照合した。
- providerがgeneric poolから除外したchannelだけを単一ownerへleaseし、quiesceとcallback同期後に
  解放するhardware-free C contractを追加した。
- 実際のprovider patch、Device Tree property、overlay、module load、DMA/MMIO、配備は未実装。
- 次の停止点は固定sourceへのpatch適用、arm64 kernel build、静的解析である。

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
- pigpiod basic GPIO command 0-4（mode設定・取得、pull設定、read、write）の型付きGPIO command変換と公式argument error対応
- pigpiod read-only query command 16/17（monotonic microsecond tick、Raspberry Pi hardware revision）の内部query変換
- pigpiod in-band notification command 19-21・99の32 handle上限、begin/pause/close、接続切断cleanup、12-byte report encode
- 互換endpointのGPIO write前後のbank level変化をnotification reportへ変換する限定source
- backend非依存`NotificationSampler`契約、1回の処理件数を制限するpump、handleごとの256 report有界queue、full・切断時のfail-closed解放
- fake samplerによる外部edge、32 bit tick wrap、分割burst、backpressure、consumer切断のhardware非依存試験
- BCM2711向けhardware非依存DMA sampling plan、5 us既定・PCM pacing、1/2/4/5/8/10 us周期検証、power-of-two有界ring、論理descriptor chain
- kernel割当DMA channel・PCM pacer・GPIO bank 0 readの宣言的resource要求、32 bit tick導出、明示的overrun/cursor error、fake ring試験
- version付き固定幅kernel DMA helper contract、zero reserved field・unknown flag拒否、atomic resource lease、opaque read-only mmap token、producer/consumer sequence、overrun停止、idempotent stop、file-close cleanupのfake試験
- Rust contractと一致するC UAPI layout、固定size・offset試験、Kconfig、Device Tree resource条件、module loadを必ず拒否するBCM2711 compile-only skeleton、Private CI
- hardware非依存のkernel DMA停止順序モデル（sample生成停止、callback同期、mapping失効、coherent ring解放、resource解放）、順序違反・途中失敗時のfail-closed保持、retry・完了後の冪等性試験
- ioctl magic `'4'`、32 command枠、5本の固定幅version 1 `_IOWR` envelope、C/Rust layout parity、native/32-bit encode、予約番号の`ENOTTY`分類、内部errorから`EPROTONOSUPPORT`・`EINVAL`・`EBUSY`・`ENOENT`・`ESTALE`・`ESHUTDOWN`・`ERANGE`・`EOVERFLOW`・`EIO`へのhardware非依存変換試験
- 対象Piのkernel・DMA mask・DMAEngine client・I2S/PCM状態の読み取り専用preflightと、file operationsへ未登録のioctl transport（request-only user copy、zero response、`ENOTTY`・`EFAULT`・`EOPNOTSUPP`・positive returnの`EIO`変換）
- 既定無効かつ`127.0.0.1:8888`固定のcommand 0-4・16・17・19-21・86・99限定pigpiod TCP listener
- 非allowlist commandの`PI_UNKNOWN_COMMAND`応答、frame異常の明示error、TCP切断時のPWM ownership解放

## 未完了

- `NotificationSampler`へ接続する外部GPIO input連続観測backend、watchdog/alive/event report、timing受入
- load可能なkernel component、file operationsへのioctl callback登録とbackend接続、coherent DMA memory割当、read-only mmap、論理descriptorからBCM2711 control blockへの変換、実resource lease接続、抽象停止順序からBCM2711 runtime操作への対応付け、overrun時safe-state runtime、検証済みDevice Tree overlay
- legacy pipe notification command 18と、command 5-15・22以降（86・99を除く）のpigpiod frontend adapter
- hardware PWMの電気的波形受入と実環境配備
- DMA waveform backend
- native remote transportと認証・認可
- pigpioとの比較conformance試験と、command 5-15・18・22以降（86・99を除く）の互換frontend

## 運用上の境界

今回の変更は開発用Private正本にnative PWM capabilityを実装するものであり、OURS Labsの公開capabilityは変更しない。稼働中の30日検証環境への配備、service再起動、設定変更、OURS Labs公開正本への昇格は別の承認と検証を要する。

hardware PWMの初期backend contract、fake backend、Linux sysfs backendは実装済みである。読み取り専用preflightにより、実機overlay、2 channelのkernel公開、GPIO 12/13のalternate function、group write権限、channel未使用を確認した。続く単発受入でchannel 0のexport、1 kHz・25% duty相当の10秒enable、disable、duty 0、unexport、既存service継続を確認した。daemon内部では物理channel単位のgeneration付きlease、alias GPIO競合防止、stale handle拒否、disable成功前にunlockしないfail-closed cleanupを追加した。Private native protocolは`pwm.hardware`を実装し、GPIO 12/13/18/19、`frequency_hz`、0..1,000,000の`duty_ppm`、polarity、enabledを事前検証してからdispatchする。capabilityはdaemon実装の存在を表し、targetのchannel export、pin mux、権限、実波形合格を保証しない。電気的な実波形、周波数精度、jitter、音声との同時利用は未検証であり、OURS Labs公開正本には未提供である。詳細は`docs-private/HARDWARE_PWM_PREFLIGHT_20260815.md`を参照する。

pigpiod互換層は、公式basic GPIO command 0-4の16-byte requestとcommand 86の20-byte requestをlittle-endianでdecodeし、既存の型付きGPIO/PWM commandへ変換する。GPIO mode 0..7、pull 0..2、level 0..1、GPIO 0..53をdispatch前に検証し、`PI_BAD_GPIO`、`PI_BAD_MODE`、`PI_BAD_LEVEL`、`PI_BAD_PUD`を返す。command 86ではさらに`PI_NOT_HPWM_GPIO`、`PI_BAD_HPWM_FREQ`、`PI_BAD_HPWM_DUTY`をencodeし、BCM2711の0..187.5 MHz、duty 0..1,000,000、frequency 0による停止を事前検証する。Private開発版のTCP listenerは`PI4GPIO_PIGPIOD_COMPAT_ENABLED=1`の明示設定時だけ起動し、bind先を`127.0.0.1:8888`へ固定する。非allowlist commandは`PI_UNKNOWN_COMMAND`を返して接続を閉じ、任意長extensionを読み込まない。接続ごとのsession identityと既存cleanupを共有し、切断時には所有PWMをfail-closedでdisable・releaseする。SSH port forwarding以外の遠隔公開、Piへの配備、service設定変更は未実施である。pigpioと異なりPi4gpioは同一channelのalias GPIO再指定を安全上拒否し、内部backend errorの完全なpigpio error同値性も未確定である。basic GPIO adapterも公式pigpioとの比較試験を未実施であるため、互換表は`implemented`に留めて`conformant`へ変更しない。
