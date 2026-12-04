# Pi4gpio

公開資料の環境パス・ホスト名の一部には、実環境の値を置き換えた架空値を使用しています。
対象と利用上の注意は[公開資料の架空値について](PUBLIC_EXAMPLE_VALUES.md)を参照してください。

このリポジトリは **Pi4gpioのPrivate開発正本**です。共同開発に参加する方は、まず
[共同開発ガイド](docs-private/COLLABORATION.md)を読んでください。
開発の基点は`main`です。下記の英語本文は製品の技術説明として維持しています。
公開済み0.1.2、開発中の機能、実機で検証済みの範囲は異なります。

Pi4gpio is a local hardware-access daemon for Raspberry Pi 4. It provides a shared API for GPIO, I2C, SPI, and UART while enforcing per-client resource ownership.

## Released capabilities

Version 0.1.2 provides:

- GPIO input, output, and timestamped edge monitoring
- I2C, SPI, and UART byte operations
- per-connection ownership and automatic cleanup after disconnect
- bounded transfer sizes, wait durations, and edge counts
- a Unix-domain socket transport
- a dependency-free Python client

Hardware PWM, servo pulses, waveform generation, remote control, and pigpiod protocol compatibility are not available in 0.1.2. The precise support boundary is documented in [docs/CAPABILITIES.md](docs/CAPABILITIES.md).

## Unreleased functionality

The current `main` branch adds a read-only `hello` operation for native protocol version and capability discovery. Existing version 1 hardware requests keep their original shape.

Private development additionally contains an opt-in pigpiod binary listener for basic GPIO commands 0-4 (`set_mode`, `get_mode`, `set_pull_up_down`, `read`, and `write`), read-only queries 16/17 (`get_current_tick` and `get_hardware_revision`), and command 86 (`hardware_PWM`). An in-band notification transport foundation implements handle lifecycle, 12-byte report framing, a pluggable sampler contract, and bounded fail-closed report queues for commands 19-21 and 99, but does not yet attach a hardware sampler for external GPIO changes, watchdogs, or alive reports. It is disabled by default and hard-coded to IPv4 loopback on port 8888. Unsupported commands return an explicit error and close the connection. Remote development access, if needed, must use an authenticated SSH port forward. This partial frontend is not part of the 0.1.2 release and is not a general pigpiod compatibility claim.

The hardware crate also contains a hardware-free DMA sampling model. It validates supported sample periods, compiles a bounded logical PCM-paced descriptor ring, declares kernel-mediated resource requirements, derives wrapping 32-bit ticks, and detects ring overrun without silently resynchronizing. A separate version 1 kernel-helper contract uses fixed-width request and response fields, reserved extension space, atomic PCM/DMA/GPIO leases, opaque read-only mapping tokens, explicit producer and consumer positions, and fail-closed stop semantics. Its fake adapter tests overrun shutdown, stale leases, idempotent stop, and file-close cleanup. There are no ioctl numbers, physical or DMA addresses, privileged device operations, loadable kernel helper, or runtime DMA activation.

## Security boundary

The native protocol is local-only. Do not expose the Unix socket through a TCP proxy or VPN bridge. The unreleased partial pigpiod compatibility endpoint is a separate, loopback-only migration surface and does not make the native protocol network-safe. A future native remote transport requires an independently reviewed authentication, authorization, replay-protection, rate-limit, and audit design.

Pi4gpio arbitrates participating clients, but it cannot prevent another process from opening hardware devices directly. Use a dedicated service account and operating-system device permissions to keep direct access outside the daemon.

See [docs/SECURITY_MODEL.md](docs/SECURITY_MODEL.md) for the public threat model and deployment requirements.

## Responsibilities

The daemon owns raw bus operations, resource arbitration, and disconnect cleanup. Sensor decoding, value validation, persistence, and sampling schedules remain client responsibilities.

## Repository layout

- `crates/pi4gpio-daemon`: Unix-socket server and resource arbiter
- `crates/pi4gpio-hw`: Linux hardware access
- `clients/python`: `pi4gpio_client` package
- `systemd`: generic service example
- `docs`: public capability and security documentation

## Build

For Raspberry Pi 4 using a 64-bit operating system:

```bash
cargo build --release --target aarch64-unknown-linux-gnu
```

## Test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
PYTHONPATH=clients/python python3 -m unittest discover -s clients/python/tests -v
python3 -m unittest discover -s protocol/tests -v
```

Hardware acceptance results should identify the Pi model, operating-system version, architecture, tested interfaces, duration, sample count, error count, and software versions without publishing hostnames, addresses, account names, or local paths.

## License

[MIT](LICENSE)
