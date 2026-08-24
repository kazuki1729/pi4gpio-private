# BCM2711 DMA runtime読み取り専用preflight（2026-08-25）

## 目的と境界

対象Piへ開発版を配備せず、kernel DMA helperのtransport設計と将来のresource予約に必要な事実だけを読み取り専用で確認した。センサー、GPIO出力、PCM再生、DMA転送、module load、Device Tree変更、service操作は行っていない。host名、鍵、credential、raw SSH stderrは記録しない。

## 確認済み事実

- 機種: Raspberry Pi 4 Model B Rev 1.5
- kernel: `6.12.75+rpt-rpi-v8`
- package: `linux-image-6.12.75+rpt-rpi-v8` `1:6.12.75-1+rpt1`
- boot config SHA-256: `40e422cf39990b61126ab5c55292ffb7ca69570dd75b774251c0786bb817e115`
- `CONFIG_DMA_BCM2835=y`、`CONFIG_DMA_BCM2708=y`、`CONFIG_DMA_ENGINE=y`、`CONFIG_DMA_VIRTUAL_CHANNELS=y`
- `CONFIG_SND_BCM2835_SOC_I2S=m`、Device Treeの`i2s@7e203000`は`status=disabled`
- ALSAにはHDMI 2系統とHeadphonesが存在するが、確認時点の全PCM streamはclosed

### DMA provider

| provider | compatible | reg | channel mask | driver |
| --- | --- | --- | --- | --- |
| legacy | `brcm,bcm2835-dma` | `0x7e007000` / `0xb00` | `0x000007f5` | `bcm2835-dma` |
| DMA40 | `brcm,bcm2711-dma` | `0x7e007b00` / `0x400` | `0x00003000` | `bcm2835-dma` |

`/sys/kernel/debug/dmaengine/summary`では、legacy providerの8 channelのうち3本がMMC RX/TXとSPI TX/RXに使用中、残る5本が未使用だった。DMA40 providerの2 channelは両方ともHDMI audio RXに使用中だった。

Raspberry Pi `rpi-6.12.y`の`bcm2835-dma.c`はDevice Tree maskのset bitだけをchannel化し、`CONFIG_DMA_BCM2708`ではbit 0をlegacy API用として通常DMAEngine一覧から除外する。したがって観測したlegacy DMAEngine channelは、物理channel 2、4、5、6、7、8、9、10に対応すると推定できる。現在未使用に見えるのは物理channel 6から10だが、これは時点依存の状態であり予約承認ではない。

## 設計判断

- DMA40 channel 12/13は現在のHDMI clientから奪わない。
- legacy channel 2、4、5は現在のMMC/SPI clientから奪わない。
- channel 6から10も、現在未使用という理由だけで番号を固定しない。
- `brcm,dma-channel-mask`からbitを除外するだけでは不十分である。現在のlegacy providerは`reg=0x7e007000/0xb00`全体をmapするため、helperが一つの`0x100` channel subrangeを直接mapするとMMIO resourceが重複する。
- 公式driverは`reg`範囲から開始channelとchannel数を計算し、channel集合を複数instanceへ分割できる実装になっている。候補は、providerを専用channelの前後で非重複rangeへ分割する方法と、既存providerへPi4gpio用の安全なchannel lease／mixed-chain APIを追加する方法である。どちらもoverlay作成前の別architecture reviewとする。
- I2SがdisabledかつPCMがclosedでも、将来の開始時にはaudio resource競合を再確認し、競合時は`EBUSY`で拒否する。

## 残る停止条件

- installed packageと対応するRaspberry Pi kernel sourceの正確なcommitを固定する。
- channel 6から10に対するboot時・通常運用時client要求を確認し、専用channel候補を一つ選ぶ。
- 選定channelのregister subrange・IRQを確認済みsourceと展開済みDevice Treeの両方で一致させる。
- 既存providerの複数instance分割とprovider拡張を比較し、MMIO・IRQ・shared registerを二重所有しない方式を決定する。
- overlay、resource取得、DMA/PCM/GPIO runtime、module load、配備は上記が揃うまで実装しない。

## 参照

- https://github.com/raspberrypi/linux/blob/rpi-6.12.y/drivers/dma/bcm2835-dma.c
- https://github.com/raspberrypi/linux/blob/rpi-6.12.y/arch/arm/boot/dts/broadcom/bcm2711.dtsi
