# Pi4gpio

Pi4gpio is a Raspberry Pi 4 hardware-access daemon written in Rust. It provides a shared local API for GPIO, I2C, SPI, and UART while arbitrating resources between clients.

## Current status

Pi4gpio 0.1.2 and the Python client 0.1.1 are production-validated with `rpi-sensor-lib` 0.2.4. The Week09 Ver3 deployment completed a 24-hour 17-minute run with 8,740 PostgreSQL rows and no sequence gaps, sensor-column nulls, communication failures, or service restarts.

The current daemon supports:

- GPIO input/output and timestamped edge monitoring
- I2C, SPI, and UART byte operations
- per-connection resource ownership and automatic cleanup on disconnect
- bounded transfer, wait, and edge-count requests
- a local Unix-domain socket API
- a dependency-free Python client

The following items are roadmap work and are not implemented in 0.1.2:

- TCP or other network listeners, remote authentication, and API keys
- hardware PWM, servo pulses, and waveform generation
- pigpiod protocol compatibility
- bit-banged I2C/SPI, 1-Wire, and a script engine

Do not expose the current Unix-socket protocol over a network bridge. See [NETWORK_POLICY.md](NETWORK_POLICY.md) for the accepted future security model and [PIGPIO_SUPERSET_ROADMAP.md](PIGPIO_SUPERSET_ROADMAP.md) for planned compatibility work.

## Responsibilities

The daemon owns raw hardware operations, per-connection arbitration, and cleanup. Sensor names, decoding, validation, persistence, and sampling schedules belong to client applications.

Pi4gpio cannot detect a process that bypasses the daemon and opens a hardware device directly. Deployments that require exclusive access must combine Pi4gpio with systemd device restrictions described in [EXCLUSIVE_ACCESS.md](EXCLUSIVE_ACCESS.md).

## Repository layout

- `crates/pi4gpio-daemon` — `pi4gpiod`, the Unix-socket server and resource arbiter
- `crates/pi4gpio-hw` — Linux hardware access with platform-specific unsafe code kept local
- `clients/python` — the `pi4gpio_client` Python package
- `systemd` — service and client-hardening examples
- `scripts` — validation, fault-injection, and rollback helpers

## Build

For Raspberry Pi 4 (`aarch64-unknown-linux-gnu`):

```bash
cargo build --release --target aarch64-unknown-linux-gnu
```

## Test

Run the full suite on Linux/aarch64:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
PYTHONPATH=clients/python python3 -m unittest discover -s clients/python/tests -v
python3 -m unittest discover -s scripts/tests -v
```

## Documentation

- [docs/DECISIONS.md](docs/DECISIONS.md) — current architectural decisions
- [PIGPIO_SUPERSET_ROADMAP.md](PIGPIO_SUPERSET_ROADMAP.md) — future compatibility roadmap
- [FEATURE_PRIORITY.md](FEATURE_PRIORITY.md) — original MVP priorities and current completion status
- [MIGRATION_PLAN.md](MIGRATION_PLAN.md) — completed Week09 migration and retained rollback policy
- [VERIFICATION_LOG.md](VERIFICATION_LOG.md) — chronological hardware-validation evidence
- [FAULT_INJECTION.md](FAULT_INJECTION.md) — safe fault-injection procedure
- [EXCLUSIVE_ACCESS.md](EXCLUSIVE_ACCESS.md) — operating-system enforcement against direct access
- [SESSION_HANDOFF.md](SESSION_HANDOFF.md), [TEST_PREPARATION_CHECKPOINT.md](TEST_PREPARATION_CHECKPOINT.md), and [WEEK09_CUTOVER_20260723.md](WEEK09_CUTOVER_20260723.md) — historical records; not current policy

## License

[MIT](LICENSE)
