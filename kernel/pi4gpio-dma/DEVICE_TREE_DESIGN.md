# Device Tree resource design

## 状態

設計条件のみ。overlayは未作成、未compile、未適用である。

## 必須条件

将来の`pi4gpio,bcm2711-dma-helper-v1` nodeは、次のresourceをall-or-nothingで所有できなければprobeを拒否する。

1. Raspberry Pi kernelのDMA providerから除外済みの専用DMA channel
2. そのchannel固有のregister rangeとIRQ
3. PCM DREQ pacerを安全に制御できるresource
4. GPIO bank 0 level registerのread-only access

DMA channelは既存`brcm,dma-channel-mask`と重複してはならない。PCM/I2S audio driverがPCM resourceを所有している場合はresourceを奪わず`-EBUSY`で開始を拒否する。helper停止時はDMA ACTIVE解除、callback同期、PCM DREQ停止、coherent memory解放の順序を保証する。

## overlayをまだ作らない理由

channel番号、DMA40/legacy channel種別、register range、IRQ、既存provider maskはkernel branchと実機Device Treeで異なる可能性がある。推測した値をoverlayへ固定すると、kernel driverとの二重所有や誤ったMMIO accessを発生させる。

したがって次の値は、対象Piの読み取り専用証拠が得られるまで未確定とする。

- kernel releaseとRaspberry Pi kernel commit
- `/proc/device-tree`または`dtc`で展開したDMA・PCM・GPIO node
- `brcm,dma-channel-mask`
- 利用可能channel、register subrange、IRQ
- PCM/I2S driverのbind状態とaudio利用要件

## overlay作成の停止条件

上記証拠が一つでも欠ける場合、overlay、module load手順、配備script、systemd設定を作成しない。
