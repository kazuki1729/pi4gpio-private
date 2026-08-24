# ADR-0003: 既存bcm2835-dma providerが専用channel leaseを所有する

**Status:** Accepted

**Date:** 2026-08-25

**Deciders:** kazuki1729

## Context

対象Raspberry Pi 4のkernel package `linux-image-6.12.75+rpt-rpi-v8`
`1:6.12.75-1+rpt1`のDebian changelogは、対応するRaspberry Pi Linux commitを
`89050b1059997d38d55462b323b099a6436dc10d`と記録している。公式repositoryでも
同commitと対象fileのGit blobを確認し、`pinned-kernel-source.json`へ固定した。

固定sourceの`bcm2835_dma_probe()`はplatform resource全体を一度mapし、resourceの
開始addressから`chan_start`を求めた後、controller原点へbaseを補正する。Device Treeの
maskから選んだchannelを同じ`dma_device`へ登録し、generic clientのxlateは物理番号を
指定せず空きchannelを取得する。このためmask bitだけを外して別helperがchannel subrangeを
mapするとMMIO ownershipが重複する。

対象Device Treeとruntimeの読み取り専用確認では、legacy channel 6はmask `0x07f5`に含まれ、
register subrangeは`0x7e007600/0x100`、interrupt nameは`dma6`、specifierは86である。
観測時点でgeneric clientは表示されなかったが、これは予約の証拠ではない。

## Decision

Pi4gpio用channel 6の予約とleaseは、固定commitへ適用するPrivateな
`bcm2835-dma` provider拡張が所有する。providerはDevice Treeの明示的なopt-in propertyを
probe時に読み、channel 6をgeneric DMAEngine channel listへ追加する前に除外する。propertyが
ない通常bootでは既存動作を変えない。

providerは既存の一回だけのMMIO mappingとIRQ管理を維持し、Pi4gpio helperへMMIO pointer、
physical address、DMA addressを渡さない。将来のGPL-only内部APIはopaque ownerとgenerationを
使った単一leaseとし、二重取得、stale owner、generation overflowをfail-closedで拒否する。
releaseはDMA停止とcallback同期が完了するまでchannelをgeneric poolにも次leaseにも戻さない。

今回実装するのはhardware-freeなsource manifest、lease状態機械、host C test、文書だけである。
provider patch、Device Tree property、overlay、IRQ request、MMIO、DMA、module loadは実装しない。

## Options Considered

### Option A: 既存providerが専用channel leaseを所有する

| Dimension | Assessment |
| --- | --- |
| MMIO ownership | provider一箇所だけ |
| generic client隔離 | probe時にchannel 6をpoolから除外 |
| source coupling | 固定kernel commitへのPrivate patchが必要 |
| rollback | opt-in propertyなしで既存動作 |
| 判定 | Accepted |

### Option B: providerをchannel 6の前後で複数instanceへ分割する

| Dimension | Assessment |
| --- | --- |
| MMIO ownership | channel rangeは非重複化可能 |
| IRQ ownership | 固定sourceにinstance間shared IRQの既知FIXMEがある |
| Device Tree変更 | node、reg、interrupt配列を大きく変更 |
| provider共通状態 | instance間のownership検証が追加で必要 |
| 判定 | Rejected for first runtime increment |

### Option C: maskからchannel 6を除外し、別helperがsubrangeをmapする

| Dimension | Assessment |
| --- | --- |
| MMIO ownership | 既存providerの広いresource mapと重複 |
| 実装量 | 小さい |
| 安全性 | 二重ownershipを解消できない |
| 判定 | Rejected |

### Option D: 起動後に任意の空きDMAEngine channelを取得する

| Dimension | Assessment |
| --- | --- |
| 互換性 | 標準DMAEngine allocation |
| channel identity | 起動順とclient状態に依存 |
| mixed chain | 標準callbackでは要件を表現できない |
| 判定 | Rejected |

## Trade-off Analysis

Option Aはkernel providerへPrivate patchを維持する負担がある。一方、MMIO・IRQ・channel poolの
単一ownerを維持し、opt-inがない通常環境を変えず、Pi4gpio専用のmixed-chain契約を最小範囲へ
閉じ込められる。Option Bはdriverが複数instanceを想定していても、固定source自身がinstance間の
shared IRQ判定に未解決点を記録しており、最初のruntime incrementとして不利である。

## Consequences

- channel 6は候補から設計上の専用channelへ固定するが、実際の予約成立は将来のpatched kernelを
  bootして確認するまで`reservation_proven=false`とする。
- Pi4gpio helperはDMA channel MMIOをmapしない。
- provider patchはcommit `89050b1059997d38d55462b323b099a6436dc10d`以外へ自動適用しない。
- kernel package更新時はsource manifest、patch適用性、DT、IRQ、client状態を再確認する。
- provider APIは任意の物理addressやraw control blockを受け取らず、検証済みのtyped planだけを
  provider側でcontrol blockへ変換する。
- compile-only moduleのload拒否、runtime API不在、実機非変更を維持する。

## Action Items

1. [x] package changelogと公式repositoryからsource commit・tree・blobを固定する。
2. [x] channel 6のmask、register subrange、interrupt name・specifierを照合する。
3. [x] 単一owner、generation、quiesce後releaseのhardware-free contractを追加する。
4. [ ] 固定sourceへopt-in propertyとprovider-owned reservationを加えるpatchを作成する。
5. [ ] patchを固定source treeへ適用し、arm64 kernel buildと静的解析を通す。
6. [ ] 分離実機とrollbackが承認された後だけoverlay・boot・module試験を行う。
