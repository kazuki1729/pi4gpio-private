# Changelog

- 対象kernel package `1:6.12.75-1+rpt1`を公式Raspberry Pi Linux commit
  `89050b1059997d38d55462b323b099a6436dc10d`へ固定し、channel 6のregister subrangeとIRQを
  Device Treeと照合した。既存`bcm2835-dma` providerがgeneric poolから除外したchannelだけを
  opaque leaseとして提供するhardware-free contractと試験を追加した。provider patch、overlay、
  module load、MMIO、DMA、GPIO／PCM出力、service、配備は行っていない。

## Unreleased

- 対象Piのkernel 6.12.75、Device Tree DMA mask、DMAEngine client、I2S bind、PCM open状態を読み取り専用で確認し、登録・実行されないkernel ioctl transport境界を追加した。exact command decode、request prefixだけの`copy_from_user`、zero response、`ENOTTY`・`EFAULT`・backend未接続の`EOPNOTSUPP`・positive backend returnの`EIO`変換、成功時の`copy_to_user`をcompile-onlyで検証する。module load、file operations登録、device node、DMA/MMIO、service・センサー操作は行っていない。
- kernel DMA helperへioctl magic `'4'`、`0x00`から`0x1f`の32 command枠、5本の固定幅version 1 `_IOWR` envelopeを割り当て、C/Rust layout parity、native/32-bit command encode、予約番号の`ENOTTY`分類をhardware非依存で検証した。ioctl callback、user copy、device node、mmap、DMA・MMIO操作は追加していない。
- ioctl番号やkernel callを追加せず、kernel DMA helperの内部errorをLinux errnoへ変換するhardware非依存adapterと分類試験を追加した。
- hardware非依存のkernel DMA停止順序モデルを追加し、callback同期前のmemory解放、mapping失効前の解放、途中失敗後のresource解放を順序検証で拒否するようにした。失敗時の状態保持、retry、完了後の冪等性をfake試験で確認し、実kernel・DMA・MMIO操作は追加していない。

- Added bus-free native protocol version and capability negotiation without changing existing version 1 hardware requests.
- Added a machine-readable pigpiod command support matrix that makes no compatibility claim until conformance tests exist.
- Added opt-in, loopback-only pigpiod adapters for basic GPIO commands 0-4 and hardware PWM command 86, with official argument error codes and shared typed hardware dispatch.
- Added read-only pigpiod query adapters for the monotonic microsecond tick and Raspberry Pi hardware revision.
- Added a loopback-only pigpiod in-band notification transport foundation with bounded handles, begin/pause/close control, disconnect cleanup, 12-byte report framing, a pluggable sampler contract, and bounded fail-closed report queues; continuous external GPIO sampling is not yet attached.
- Added a hardware-free BCM2711 DMA sampling plan with a 5 us PCM-paced default, bounded power-of-two rings, logical descriptor compilation, kernel-mediated resource requirements, deterministic tick derivation, and explicit overrun detection; no privileged DMA backend is attached.
- Added a versioned, fixed-width kernel DMA helper contract and fake adapter covering atomic resource leases, opaque read-only ring mapping metadata, producer/consumer positions, overrun shutdown, idempotent stop, and file-close cleanup; no ioctl number, kernel module, or hardware call is included.
- Added a typed internal command model while preserving the native protocol version 1 wire format.
- Added a deterministic, hardware-free GPIO timeline compiler and scheduler foundation for later PWM and waveform work; no new runtime capability is exposed yet.
- Added generation-bound resource leases so stale ownership state cannot release a newer owner's handle.
- Added a frontend decoding contract and native-protocol conformance harness that future protocol frontends can share.
- Extended native frontend conformance coverage to every supported control and hardware operation variant.
- Added a hardware PWM backend contract, Raspberry Pi 4 GPIO/channel validation, a fake backend, and an opt-in Linux PWM sysfs backend; no PWM protocol capability is exposed yet.
- Distinguished locally implemented pigpiod command adapters from comparative conformance status in the support matrix.

## 0.1.2 - 2026-07-29

- Prevented a second daemon from deleting the Unix socket of a running daemon.
- Preserved connectable sockets and regular files and refused startup.
- Removed only confirmed stale sockets.

## 0.1.1 - 2026-07-28

- Added configurable `idle_timeout_us` for high-speed GPIO polling. The default remains the 0.1.0-compatible 300 microseconds.
- Added `glitch_filter_us` so callers can select a filter appropriate for the signal's minimum pulse width.
- Rejected bus/operation mismatches before acquiring a lock.
- Added safety limits for transfers, edge counts, and wait times.
- Updated the Python client to 0.1.1.

## 0.1.0

- Added basic GPIO, I2C, SPI, and UART operations and GPIO edge monitoring.
- Added per-Unix-socket-client resource ownership and automatic cleanup on disconnect.
- Added Python-client reconnection without replaying an in-flight request.
