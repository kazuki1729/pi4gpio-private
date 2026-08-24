# Device Tree resource design

## 状態

設計条件と2026-08-25の読み取り専用preflightまで。overlayは未作成、未compile、未適用である。観測結果の詳細は`docs-private/BCM2711_DMA_RUNTIME_PREFLIGHT_20260825.md`を参照する。

## 必須条件

将来の`pi4gpio,bcm2711-dma-helper-v1` nodeは、次のresourceをall-or-nothingで所有できなければprobeを拒否する。

1. Raspberry Pi kernelのDMA providerから除外済みの専用DMA channel
2. そのchannel固有のregister rangeとIRQ
3. PCM DREQ pacerを安全に制御できるresource
4. GPIO bank 0 level registerのread-only access

DMA channelは既存`brcm,dma-channel-mask`と重複してはならない。さらにmaskのbit除外だけで安全とは扱わず、既存providerの`reg`範囲とhelperのchannel subrangeを非重複にする。PCM/I2S audio driverがPCM resourceを所有している場合はresourceを奪わず`-EBUSY`で開始を拒否する。helper停止時はDMA ACTIVE解除、callback同期、PCM DREQ停止、coherent memory解放の順序を保証する。

## overlayをまだ作らない理由

channel番号、DMA40/legacy channel種別、register range、IRQ、既存provider maskはkernel branchと実機Device Treeで異なる可能性がある。さらに現在のlegacy providerは複数channelを含む`0xb00`のresource全体をmapするため、maskだけを変更してhelperへ`0x100`のsubrangeを渡すとMMIO ownershipが重複する。推測した値や重複rangeをoverlayへ固定すると、kernel driverとの二重所有や誤ったMMIO accessを発生させる。

次の値は対象Piから読み取り専用で確認したが、installed kernel packageに対応する正確なsource commitと専用channel選定は未確定である。

- kernel release（確認済み）とRaspberry Pi kernel commit（未確定）
- `/proc/device-tree`または`dtc`で展開したDMA・PCM・GPIO node
- `brcm,dma-channel-mask`
- 確認時点のchannel利用状態（確認済み）と、専用channelのregister subrange・IRQ（未確定）
- PCM/I2S driverのbind状態とaudio利用要件（確認済み、開始時再確認が必要）

## overlay作成の停止条件

上記証拠が一つでも欠ける場合、または既存providerを非重複rangeへ分割する方式とprovider拡張方式のarchitecture reviewが完了していない場合、overlay、module load手順、配備script、systemd設定を作成しない。
