# BCM2711 DMA runtime読み取り専用preflight（2026-08-25）

## 目的と境界

対象Piへ開発版を配備せず、kernel DMA helperのtransport設計と将来のresource予約に必要な事実だけを読み取り専用で確認した。センサー、GPIO出力、PCM再生、DMA転送、module load、Device Tree変更、service操作は行っていない。host名、鍵、credential、raw SSH stderrは記録しない。

## 確認済み事実

- 機種: Raspberry Pi 4 Model B Rev 1.5
- kernel: `6.12.75+rpt-rpi-v8`
- package: `linux-image-6.12.75+rpt-rpi-v8` `1:6.12.75-1+rpt1`
- package changelogのLinux commit: `89050b1059997d38d55462b323b099a6436dc10d`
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

## 追加照合と設計判断

package changelogが示すcommitを公式`raspberrypi/linux` repositoryで照合し、tree
`8e4e6be885cb5459945cc4151a2be9382d952020`、`bcm2835-dma.c` blob
`f0f17bc9373f2f209e75c761b5a04c412662fb3d`、`bcm2711.dtsi` blob
`bb137d8da1a82141d58ed695a1403cf90d306e06`を固定した。

- DMA40 channel 12/13は現在のHDMI clientから奪わない。
- legacy channel 2、4、5は現在のMMC/SPI clientから奪わない。
- channel 6はmask内、`0x7e007600/0x100`、interrupt `dma6` specifier 86であり、観測時点で
  generic clientがない。shared IRQを使うchannel 7以降より初期候補として安全側なので、
  provider-owned leaseの設計channelへ固定する。ただしpatched kernelのboot確認までは予約成立と
  みなさない。
- `brcm,dma-channel-mask`からbitを除外するだけでは不十分である。現在のlegacy providerは`reg=0x7e007000/0xb00`全体をmapするため、helperが一つの`0x100` channel subrangeを直接mapするとMMIO resourceが重複する。
- ADR-0003で既存provider拡張を採用した。providerがprobe時にchannel 6をgeneric poolから除外し、
  既存MMIO mappingを一意に所有したままopaque leaseを提供する。複数instance分割は固定sourceに
  instance間shared IRQ判定の既知FIXMEがあるため初期案から外す。
- I2SがdisabledかつPCMがclosedでも、将来の開始時にはaudio resource競合を再確認し、競合時は`EBUSY`で拒否する。

## 残る停止条件

- 固定sourceへopt-in propertyとchannel 6のprovider-owned reservationを追加するPrivate patchを作る。
- patchを固定source treeへ適用し、arm64 kernel buildと静的解析をhardware-freeで通す。
- provider APIがraw physical address、DMA address、MMIO pointerをhelperへ公開しないことを確認する。
- overlay、resource取得、DMA/PCM/GPIO runtime、module load、配備は上記が揃うまで実装しない。

## 参照

- https://github.com/raspberrypi/linux/blob/rpi-6.12.y/drivers/dma/bcm2835-dma.c
- https://github.com/raspberrypi/linux/blob/rpi-6.12.y/arch/arm/boot/dts/broadcom/bcm2711.dtsi
