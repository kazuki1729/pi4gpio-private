# Pi4gpio design decisions

## 2026-08-05: Target the pigpiod ecosystem before the direct C ABI

Status: accepted

Pi4gpio will aim to become a functional superset of pigpio on Raspberry Pi 4,
but compatibility will be delivered in layers.

The first compatibility target is the public `pigpiod` ecosystem:

- the pigpio socket command protocol;
- the Python `pigpio.pi` API;
- the `pigs` command-line workflows;
- notifications, callbacks, PWM, servo pulses, and waves.

The in-process `libpigpio.so` C ABI is a later target.  Claiming complete pigpio
compatibility before that ABI and the documented edge cases pass conformance
tests would be misleading.

Pi4gpio's native protocol remains separate.  It may expose stronger guarantees
than the compatibility endpoint, including authenticated authorization,
per-session ownership, bounded operations, request identifiers, explicit safe
states, and no automatic replay of uncertain hardware mutations.

## 2026-08-05: One execution core, two protocol front ends

Status: accepted

The native Pi4gpio endpoint and the pigpio-compatible endpoint must translate
requests into the same internal command model and resource arbiter.  Hardware
must not be controlled independently by two protocol implementations.

The pigpio-compatible TCP listener is disabled by default.  When enabled it
must bind only to an explicitly configured address.  The recommended remote
deployment binds to a Tailscale address and applies Pi4gpio authorization on
top.  The native Unix socket remains available for local services.

## 2026-08-05: Separate hardware PWM from DMA-paced waves

Status: accepted

Pi4gpio will expose two timing backends on BCM2711:

1. The hardware PWM peripheral for GPIO 12, 13, 18, and 19 where the required
   alternate function is available.
2. A DMA-paced timeline engine for software PWM, servo pulses, arbitrary wave
   output, and accurately timestamped GPIO sampling on the remaining user GPIO.

Both backends reserve their GPIO and shared clock/DMA resources through the
same ownership system as GPIO, I2C, SPI, and UART.  Low-level register, DMA, and
memory-mapping code remains isolated in the hardware crate.

## 2026-08-05: Safety is part of the superset claim

Status: accepted

Pi4gpio will not define "superset" as a larger function list alone.  Native
clients must additionally receive:

- per-client and per-resource authorization;
- bounded waveform uploads and execution time;
- atomic wave compilation before GPIO state changes;
- explicit cancellation and a configured safe state on disconnect or watchdog
  expiry;
- content hashes for uploaded wave programs;
- idempotency keys and short-lived result caching for remote mutations;
- observable ownership, contention, underrun, overrun, and timing-error metrics.

Exactly-once execution cannot be guaranteed across every network and process
failure.  APIs must report an indeterminate outcome rather than silently
replaying a mutation whose completion is unknown.

## 2026-08-11: Start M0 without changing the deployed 30-day verification build

Status: accepted

M0 starts with a bus-free, read-only `hello` operation on the existing
newline-delimited JSON transport. Existing version 1 hardware request and
response shapes remain valid. Capability negotiation does not acquire a
resource, and unsupported requested capabilities are reported explicitly.

The deployed Raspberry Pi build remains unchanged while the 30-day operational
verification is running. M0 changes are developed and tested on a separate
branch and require a later deployment decision before they can reach that Pi.

Version 1 timestamps are Linux `CLOCK_MONOTONIC` nanoseconds with a per-boot,
unspecified epoch. A timestamp is not UTC and is not comparable across reboots
without a separately recorded clock-correlation sample.

## 2026-08-16: Decouple notification sampling and bound report queues

Status: accepted

Notification sources implement a backend-independent sampler contract and feed
the transport in caller-bounded batches. The contract preserves 32-bit tick
wrap and complete bank levels without assigning timing guarantees to a backend
that has not passed hardware acceptance.

Each in-band notification handle has a bounded 256-report queue. A full queue
or disconnected consumer closes that handle fail-closed instead of allowing
unbounded memory growth. This behavior remains a transport foundation rather
than a pigpio callback conformance claim. Attaching a DMA, MMIO, or kernel GPIO
sampler requires a separate implementation and hardware timing decision.

## 2026-08-16: Model DMA sampling before privileged hardware integration

Status: accepted

The first DMA sampling increment is a hardware-free logical model. It uses a
5 microsecond default and the 1, 2, 4, 5, 8, and 10 microsecond compatibility
periods, PCM DREQ pacing, a bounded power-of-two sample ring, and explicit
overrun failure. Logical descriptors alternate GPIO bank 0 capture and a
PCM-paced delay and form a closed ring, but contain no physical addresses or
binary BCM2711 control blocks.

The plan declares PCM pacing, GPIO bank 0 read access, and a kernel-assigned DMA
channel as resources. A later privileged component must translate the plan,
allocate coherent memory, acquire resources atomically, and stop safely on an
overrun. The main daemon will not gain direct `/dev/mem` access as part of this
decision. Building or loading that kernel component requires separate review.

## 2026-08-16: Define a versioned kernel DMA helper boundary before a driver

Status: accepted

The first kernel-helper increment is a hardware-free contract and fake adapter.
Version 1 request and response structures use fixed-width integer fields,
explicit sizes, zeroed reserved extension fields, and rejection of unknown
flags. They do not contain pointers, physical addresses, DMA addresses,
platform-sized integers, enums, bitfields, or assigned ioctl numbers.

Starting a sampling session acquires the PCM pacer, a kernel-assigned DMA
channel, and GPIO bank 0 read access atomically. Success returns an opaque lease
identifier and an opaque token for a future read-only ring mapping. Producer
and acknowledged consumer sequences are observable. A non-monotonic or
producer-ahead acknowledgement is rejected, ring overrun halts further sample
production, and an explicit stop preserves the overrun reason.

Stop is idempotent only for the most recently stopped lease. A stale lease can
never stop a newer session. Closing the future device file must halt sampling
and release every resource owned by that file. Coherent DMA allocation and
freeing remain kernel-owned for the same device and lifetime; user space never
receives a physical or DMA address. Assigning ioctl numbers, implementing the
kernel component, mapping coherent memory, and translating logical descriptors
to BCM2711 control blocks require separate review and hardware validation.

## 2026-08-17: Reserve BCM2711 resources instead of forcing a generic DMAEngine chain

Status: accepted

The Raspberry Pi `bcm2835-dma` provider exposes slave, cyclic, and memory-copy
operations but does not implement the interleaved preparation callback. Its
cyclic operation selects one direction and one slave peripheral address. That
contract cannot represent alternating GPIO-register-to-memory capture and
memory-to-PCM-FIFO pacing in one closed chain.

The first operational helper will therefore use a BCM2711-specific DMA control
block chain on a channel explicitly reserved outside the generic provider's
channel mask. It must acquire the DMA channel, PCM pacer, and GPIO bank 0 read
resource atomically. If PCM/I2S audio or another driver owns any required
resource, sampling fails closed instead of stealing it. Simultaneous PCM audio
and this sampling backend are not an initial goal.

Private development first adds only a fixed-width C UAPI layout, cross-language
size checks, Kconfig and Device Tree requirements, and a module skeleton whose
initialization always returns `EOPNOTSUPP`. It assigns no ioctl numbers and has
no DMA allocation, MMIO, device node, mmap, or hardware access. An overlay is
not generated until the target Pi kernel, expanded Device Tree, DMA channel
mask, IRQ, and PCM binding state have been observed.

## 2026-08-23: runtime実装前にDMA停止順序を抽象契約として固定する

Status: accepted

kernel DMA helperの停止処理は、sample生成停止、callback同期、read-only
mapping失効、coherent ring解放、DMA・PCM・GPIO resource解放の順序を守る。
途中の操作が失敗した場合は次の段階へ進まず、memoryとresource leaseを保持して
retry可能な状態に留める。完了済み停止への再要求は状態を変えない。

この決定はhardware非依存の状態機械とfake試験だけを追加する。BCM2711の
register操作、kernel callback API、mmap失効方法、resource解放APIへの対応付けは
対象kernelとDevice Treeを確認した後の別reviewとし、現段階では推測しない。

## 2026-08-23: ioctl番号より先にerrno変換境界を固定する

Status: accepted

future kernel helperの既知操作は成功時0、失敗時はLinuxの負errnoを返す。
内部の型付きerrorは利用者空間へ直接公開せず、ABI version不一致は
`EPROTONOSUPPORT`、不正fieldは`EINVAL`、resource競合は`EBUSY`、存在しない
leaseは`ENOENT`、stale leaseは`ESTALE`、停止済みleaseは`ESHUTDOWN`、sequence
範囲違反は`ERANGE`、ring・値overflowは`EOVERFLOW`、内部停止失敗は`EIO`へ
一箇所で変換する。

未知ioctl commandはLinux規約上`ENOTTY`だが、command番号自体をまだ割り当てない
ため今回のadapter対象外とする。adapterはkernel call、device node、copy_from_user、
mmap、DMA、MMIOを実行せず、hardware非依存のerror contractだけを検証する。

## 2026-08-23: 固定幅ioctl ABI version 1を割り当てる

Status: accepted

kernel DMA helperのioctl typeにはLinux ioctl-number registryで未使用の文字`'4'`
（0x34）を使用し、`0x00`から`0x1f`までの32 command枠を確保する。version 1は
`CAPABILITIES=0x00`、`START=0x01`、`STATUS=0x02`、`ACKNOWLEDGE=0x03`、
`STOP=0x04`とし、`0x05..0x0f`を互換なversion 1拡張、`0x10..0x1f`を
非互換ABI revision用に予約する。

各操作は固定幅requestとresponseを一つのenvelopeに入れた`_IOWR`とする。
C/Rustで128、168、144、152、128 byteのlayoutを固定し、nativeと32-bitの
C compileおよびRust testで一致を検証する。未知・予約commandは`ENOTTY`、将来の
user copy失敗は`EFAULT`とするが、今回追加するのは番号・layout・error分類だけである。
moduleは引き続き初期化時に`EOPNOTSUPP`を返し、ioctl callback、file operations、
`copy_from_user`、`copy_to_user`、device node、mmap、DMA、MMIOは実装しない。

## 2026-08-25: ioctl transportをhardware backendから分離する

Status: accepted

対象Piの読み取り専用preflightでkernel `6.12.75+rpt-rpi-v8`、legacy DMA mask
`0x07f5`、DMA40 mask `0x3000`、現在のMMC・SPI・HDMI client、disabled I2S、
closed PCMを確認した。ただし空きchannelは時点依存であり、installed packageに対応する
正確なkernel source commitも未固定なので、overlayとresource backendは実装しない。

先にhardware非依存のioctl transportだけをcompileする。exact command以外は
`ENOTTY`、request prefixのuser copy失敗は`EFAULT`、backend未接続は
`EOPNOTSUPP`とする。payloadはzero初期化し、requestだけをcopy-inしてcaller由来の
responseを消去する。backendは成功時0または負errnoだけを返し、正値は`EIO`へ
fail-closed変換する。成功時だけ固定幅envelope全体をcopy-outする。

transportは`file_operations`へ登録せず、module初期化も引き続き`EOPNOTSUPP`で拒否する。
device node、mmap、DMA、MMIO、PCM、GPIO、Device Tree、service、実機出力は変更しない。
固定幅layoutは32/64 bitで同一だが、将来の`.compat_ioctl`登録では
`compat_ptr_ioctl`または同等のpointer変換を明示し、compat user pointerを直接仮定しない。
また、既存DMA providerはmask対象外channelを操作しなくても広い`reg` resourceをmapする。
mask除外だけでhelperへchannel subrangeを渡さず、provider instance分割とprovider拡張を
比較してMMIO・IRQ・shared registerの非重複ownershipを決めるまでoverlayを停止する。

## 2026-08-25: DMA channel 6を既存provider所有の専用leaseにする

Status: accepted

対象kernel packageのchangelogからRaspberry Pi Linux commit
`89050b1059997d38d55462b323b099a6436dc10d`を固定した。固定sourceと実機Device Treeを照合し、
legacy channel 6を`0x7e007600/0x100`、interrupt `dma6` specifier 86として確認した。観測時点で
generic clientはないが、patched kernelのboot確認までは予約成立を主張しない。

既存`bcm2835-dma` providerを拡張し、Device Treeの明示的opt-inがある場合だけchannel 6を
generic DMAEngine poolへ登録する前に除外する。providerが既存MMIO mappingとIRQを一意に所有し、
helperへはopaque ownerとgenerationに束縛した単一leaseだけを提供する。helperはchannel subrange、
physical address、DMA address、MMIO pointerを受け取らない。

複数provider instanceへの分割は、固定sourceにinstance間shared IRQ判定の既知FIXMEがあり、
Device Tree変更も大きいため初期方式には採用しない。mask bitだけを外した別helper mappingと、
起動後の任意DMAEngine channel取得も採用しない。

今回のincrementはsource manifest、hardware-free lease状態機械、host C/Python test、文書だけとする。
provider patch、overlay、module load、MMIO、DMA、GPIO／PCM出力、service、配備は次のreviewまで
実装しない。
