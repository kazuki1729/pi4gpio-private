# ADR-0002: BCM2711固有の排他的kernel DMA helperを採用する

**Status:** Accepted

**Date:** 2026-08-17

**Deciders:** kazuki1729

## Context

Pi4gpioのnotification samplingでは、一つのclosed descriptor ring内でGPIO bank 0 level registerからmemoryへのcaptureと、memoryからPCM FIFOへのDREQ-paced writeを交互に実行する必要がある。

Raspberry Pi kernel `rpi-6.12.y`の`bcm2835-dma` providerは`DMA_SLAVE`、`DMA_CYCLIC`、`DMA_MEMCPY`を公開するが、`device_prep_interleaved_dma`を実装していない。cyclic APIは一つのdirectionと一つのslave peripheral addressを使用するため、GPIO captureとPCM pacingを同じchainとして表現できない。

main daemonへ`/dev/mem`権限を与えず、DMA channel、PCM、GPIO、coherent memoryの所有と停止をkernelへ閉じ込める必要がある。実機のkernel・Device Tree・channel使用状況は現時点で確認できないため、channel番号やoverlayを推測してはならない。

参照:

- https://github.com/raspberrypi/linux/blob/rpi-6.12.y/drivers/dma/bcm2835-dma.c
- https://docs.kernel.org/driver-api/dmaengine/client.html
- https://docs.kernel.org/driver-api/ioctl.html
- https://docs.kernel.org/core-api/dma-api-howto.html

## Decision

初期runtime方式として、Device Treeで明示的に予約されたBCM2711 DMA channelを使用するPi4gpio固有kernel helperを採用する。既存DMAEngine provider、PCM/I2S audio driver、firmwareからresourceを強制的に奪わない。必要resourceを全て取得できない場合はfail-closedで開始を拒否する。

PCM pacerは排他的resourceとし、PCM/I2S audioとの同時利用を初期実装の非目標とする。停止・overrun・file closeではkernel側がDMAとPCM DREQを停止し、callback同期後にcoherent memoryとresourceを解放する。

最初のincrementは固定幅C UAPI header、layout試験、Kconfig、Device Tree設計条件、必ずloadを拒否するcompile-only skeletonに限定した。続くhardware非依存incrementでioctl番号とerrno境界まで固定するが、runtime API、overlay、module load、実機配備は別承認とする。

## Options Considered

### Option A: 標準DMAEngine clientだけを使用する

| Dimension | Assessment |
| --- | --- |
| Kernel integration | 標準APIを利用可能 |
| Descriptor表現 | GPIO readとPCM writeを同一cyclic chainにできない |
| 保守性 | 高いが要件を満たさない |
| 判定 | Rejected |

### Option B: BCM2711固有kernel helperと予約channel

| Dimension | Assessment |
| --- | --- |
| Kernel integration | 独自driver・Device Tree予約が必要 |
| Descriptor表現 | BCM control block chainを表現可能 |
| Isolation | kernel ownershipとfail-closed cleanupを実装可能 |
| audio共存 | 初期段階ではPCM/I2Sと排他 |
| 判定 | Accepted |

### Option C: userspaceから`/dev/mem`で直接制御する

| Dimension | Assessment |
| --- | --- |
| 実装容易性 | pigpioに近い |
| Isolation | daemon compromise時の影響が大きい |
| Resource arbitration | kernel driverとの二重所有riskがある |
| 判定 | Rejected |

### Option D: GPIO captureとPCM pacingを別DMA channelへ分割する

| Dimension | Assessment |
| --- | --- |
| Descriptor表現 | 各channelは標準cyclicで表現できる可能性がある |
| Synchronization | sample単位の順序とjitterを保証できない |
| Resource使用 | channelを余分に消費する |
| 判定 | Rejected |

## Trade-off Analysis

Option Bは実装・保守・Device Tree検証の負担が最も大きい。一方、必要なmixed-direction control block chain、安全なprivilege境界、resource cleanupを同時に満たす唯一の候補である。PCM audioとの排他は明確な制約だが、競合を隠して不正確なsamplingを継続するより安全である。

## Consequences

- Pi4gpio daemonへ`/dev/mem`権限を付与しない。
- kernel helperのUAPIとRust contractを同じ固定layoutに保つ。
- PCM/I2S audio使用中はsampling開始を拒否する。
- Device TreeでDMA channelを安全に予約できるまでruntimeを実装しない。
- provider maskのbit除外だけを予約とみなさない。既存providerの広い`reg` resourceとhelper subrangeのMMIO重複を避けるため、provider instance分割またはprovider拡張を別reviewする。
- kernel branchごとのDMA40/legacy channel差異を検証する必要がある。
- module・overlay・配備は実機証拠とrollback設計が得られるまで保留する。

## Action Items

1. [x] version 1 C UAPI headerとlayout試験を追加する。
2. [x] compile-only Kconfigとload拒否module skeletonを追加する。
3. [x] Device Tree resource予約の必須条件と停止条件を文書化する。
4. [x] 対象Piのkernel release、Device Tree、DMA mask、PCM bind状態を読み取り専用で確認する。
5. [ ] 確認済みresourceだけを使用するoverlay案を作成する。
   - 2026-08-25: package changelogから公式source commitを固定し、ADR-0003でchannel 6の
     provider-owned leaseを採用した。先に固定sourceへのprovider patchとarm64 buildを行い、
     overlayはその後まで停止する。
6. [ ] ioctl ABI、coherent memory、control block変換、停止順序を別reviewする。
   - 2026-08-23: hardware非依存の停止順序モデルとfail-closed試験を追加した。BCM2711のregister・DMA callback・mmap・resource APIへの具体的な対応付けは、対象kernel確認と別reviewまで未実装とする。
   - 2026-08-23: ioctl番号を割り当てず、内部errorからLinux errnoへのhardware非依存変換adapterを追加した。未知commandの`ENOTTY`、copy_from_userの`EFAULT`、実kernel callbackはioctl番号とruntime APIのreviewまで未実装とする。
   - 2026-08-23: ioctl magic `'4'`と32 command枠を確保し、`0x00..0x04`へ5本の固定幅`_IOWR` version 1 envelopeを割り当てた。C/Rust layout、native/32-bit encode、予約番号の`ENOTTY`分類をhardware非依存で検証した。ioctl callback、user copy、device node、mmap、coherent memory、control block変換は未実装とする。
   - 2026-08-25: 対象Piのkernel、Device Tree DMA mask、DMAEngine client、I2S/PCM状態を読み取り専用で確認した。登録されないioctl transportへexact command decode、request-only user copy、zero response、`ENOTTY`・`EFAULT`・`EOPNOTSUPP`・positive returnの`EIO`変換を追加した。source commit、専用channel、overlay、resource backend、file operations登録は未実装とする。
7. [ ] 分離実機でmodule load・unload・overrun・daemon crashを検証する。
