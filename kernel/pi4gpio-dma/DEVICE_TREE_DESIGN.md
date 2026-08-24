# Device Tree resource design

## 状態

設計条件と2026-08-25の読み取り専用preflightまで。overlayは未作成、未compile、未適用である。観測結果の詳細は`docs-private/BCM2711_DMA_RUNTIME_PREFLIGHT_20260825.md`を参照する。

## 必須条件

将来のoverlayは既存`brcm,bcm2835-dma` nodeへPi4gpio専用channelのopt-in propertyを追加する。
別helper nodeへDMA register subrangeを渡さない。provider拡張は次のresourceをall-or-nothingで
所有できなければ専用leaseを提供しない。

1. providerがgeneric DMAEngine poolへ登録する前に除外したlegacy channel 6
2. providerだけがmapする`0x7e007600/0x100`相当のchannel registerと`dma6` IRQ
3. PCM DREQ pacerを安全に制御できるresource
4. GPIO bank 0 level registerのread-only access

channel 6は既存maskに含まれた状態でproviderがopt-in propertyを読み、generic poolから内部的に
除外する。helperはchannel subrangeを再mapしない。PCM/I2S audio driverがPCM resourceを
所有している場合はresourceを奪わず`-EBUSY`で開始を拒否する。helper停止時はDMA ACTIVE解除、
callback同期、PCM DREQ停止、coherent memory解放の順序を保証する。

## overlayをまだ作らない理由

channel番号、DMA40/legacy channel種別、register range、IRQ、既存provider maskはkernel branchと実機Device Treeで異なる可能性がある。さらに現在のlegacy providerは複数channelを含む`0xb00`のresource全体をmapするため、maskだけを変更してhelperへ`0x100`のsubrangeを渡すとMMIO ownershipが重複する。推測した値や重複rangeをoverlayへ固定すると、kernel driverとの二重所有や誤ったMMIO accessを発生させる。

次の値は対象Piと固定source commitから確認済みである。

- kernel releaseとRaspberry Pi kernel commit `89050b1059997d38d55462b323b099a6436dc10d`
- `/proc/device-tree`または`dtc`で展開したDMA・PCM・GPIO node
- `brcm,dma-channel-mask`
- 確認時点のchannel利用状態と、channel 6のregister subrange・IRQ
- PCM/I2S driverのbind状態とaudio利用要件（確認済み、開始時再確認が必要）

## overlay作成の停止条件

固定sourceへのprovider patchがarm64 buildと静的解析を通り、opt-inなしの既存動作不変と
fail-closed leaseを確認できるまで、overlay、module load手順、配備script、systemd設定を
作成しない。
