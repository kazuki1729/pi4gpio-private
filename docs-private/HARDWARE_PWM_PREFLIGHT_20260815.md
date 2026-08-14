# Hardware PWM 実機preflight（2026-08-15）

## 目的

30日検証中のRaspberry Piへ開発版を配備せず、Linux kernel PWM backendの実機受入に必要な前提だけを読み取り専用で確認した。

## 確認結果

- 対象はRaspberry Pi 4 Model B Rev 1.5、aarch64 kernel 6.12系である。
- `/sys/class/pwm/pwmchip0`はBCM2835 PWM driverへ接続され、`npwm=2`を公開している。
- kernel debug stateではchannel 0/1ともconsumerなし、period 0 ns、duty 0 ns、normal polarityである。
- boot設定には2 channel PWM overlayがあり、GPIO 12/13がPWM0 channel 0/1へ割り当てられている。
- pin muxはGPIO 12=`PWM0_0`、GPIO 13=`PWM0_1`で、GPIO 18/19はinputである。
- gpiolib上でGPIO 12/13/18/19を要求中のconsumerは検出しなかった。
- PWM channelは未exportであり、実出力は開始されていない。
- `pi`ユーザーは`gpio` groupに所属し、PWM export/unexport属性は`root:gpio`のgroup writeを許可している。
- `pi4gpio.service`、sensor client、control agentはsystem serviceとしてactive/running、`NRestarts=0`である。
- 稼働中の`pi4gpiod`はGPIO/I2C/SPI/UART deviceを開いているが、PWM sysfs channelは所有していない。
- アナログ音声deviceと`pwm_bcm2835`/`snd_bcm2835` moduleが有効である。現在PWM consumerはないが、clock・channel共有条件は実測前に競合候補として扱う。

## この確認で行っていないこと

- PWM channelのexport、period・duty・polarity・enableへの書込み
- GPIOへの信号出力
- service停止・再起動、daemon配備、設定変更、再起動
- boot overlayや音声設定の変更
- 物理配線、電圧、波形の確認

## 実出力前の停止条件

次の全条件を満たすまでPWMをenableしない。

1. 物理pin 32（GPIO 12）またはpin 33（GPIO 13）が未接続、もしくは共通GNDを含め測定器へ安全に接続されている。
2. 3.3 V GPIOへ5 V、GND、低インピーダンス出力が直結されていない。
3. 使用channel、試験周波数、duty、最大enable時間、cleanup手順が明示承認されている。
4. アナログ音声を試験中に使用しないこと、および30日検証の判定を汚染しない試験時間帯が確認されている。
5. `trap`を使い、成功・失敗・SSH切断のいずれでもdisable後にunexportする試験手順を事前レビューしている。

## 推奨する最初の受入条件

- GPIO: 12（physical pin 32）
- channel: pwmchip0 channel 0
- frequency: 1 kHz
- duty: 25%
- enable: 最大10秒
- 測定: logic analyzerまたはoscilloscope
- cleanup: `enable=0`を確認してからchannel 0をunexport

この条件は公開対応範囲や周波数精度の宣言ではない。実測値、jitter、audio影響、cleanup後のservice継続性を記録してから次の周波数・duty matrixを決める。

## 単発受入結果

2026-08-15 05:14 JSTに、利用者がphysical pin 32の未接続を目視確認し、試験中にアナログ音声を使用しない条件で実施した。

- 最初の試行はPipeWireとWirePlumberによる音声control/MIDI sequencerのopenを検出し、channel export前に安全中止した。追加確認では全PCM playbackがclosedだったため、実再生とcontrol監視を区別して再試行した。
- `pwmchip0` channel 0へperiod 1,000,000 ns、duty 250,000 ns、normal polarityを設定し、enable 1を10秒維持した。
- 10秒後にもsysfsのenable 1を確認し、その後enable 0、duty 0、unexportを完了した。最終状態はconsumerなし、channel directoryなし、保持duty 0である。
- Pi4gpio、sensor client、control agentは試験前後ともactive/running、`NRestarts=0`で、試験時間帯にwarning以上のjournal entryはなかった。
- service停止・再起動、boot設定変更、daemon配備は行っていない。

Linux kernel PWM sysfsの設定・enable・時間制限・safe cleanup経路は実機合格とする。測定器を使用していないため、実際の出力波形、周波数・duty誤差、jitter、pigpio互換性は未判定のままである。
