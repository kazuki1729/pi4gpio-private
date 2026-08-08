# Historical project handoff

This document condenses the original design handoff and the operational lessons learned during the first hardware rollout. Current policy is defined by [README.md](README.md), [docs/DECISIONS.md](docs/DECISIONS.md), [NETWORK_POLICY.md](NETWORK_POLICY.md), and [PIGPIO_SUPERSET_ROADMAP.md](PIGPIO_SUPERSET_ROADMAP.md).

## Purpose

Pi4gpio was created as a maintained Raspberry Pi 4 daemon for shared GPIO, I2C, SPI, and UART access. The project uses Rust so socket handling, resource ownership, and concurrency remain memory-safe, while Linux hardware operations are isolated in the hardware crate.

The immediate goal was not to reproduce every pigpio feature. It was to support the interfaces used by `rpi-sensor-lib`, remove direct-access contention, and provide a safe migration path for Week09.

## Decisions completed

- Rust is the implementation language.
- GPIO, I2C, SPI, UART, edge monitoring, a Unix-socket protocol, and a Python client form the completed MVP.
- Sensor decoding and application policy remain outside the daemon.
- The production Week09 client uses systemd device isolation so it cannot bypass Pi4gpio.
- Remote access is future work. The current release is local-only.
- Direct access remains a manual rollback path; it is not an automatic fallback.
- Future pigpiod compatibility, PWM, and waveform work is governed by the roadmap.
- The canonical repository is [ours-labs/pi4gpio](https://github.com/ours-labs/pi4gpio).

## Operational lessons

Pi4gpio's resource table cannot arbitrate a process that opens a hardware device directly. A historical comparison service accessed the UART while a direct production client was also active, corrupting MH-Z19C request/response framing. The comparison service was changed to passive diagnostics and later removed.

Migration tests also found that cached I2C, SPI, and UART descriptors initially remained open after the last client disconnected. Cleanup was corrected so owned handles are removed and closed before the lock is released. Hardware tests then confirmed rollback to direct access without restarting the daemon.

These incidents established three durable rules:

1. Never run direct and Pi4gpio access against the same hardware concurrently.
2. Verify actual file-descriptor ownership before and after a cutover or rollback.
3. Keep fault injection dry-run by default and perform destructive tests only in an approved maintenance window.

## Production result

Week09 Ver3 was validated with Pi4gpio 0.1.2, Python client 0.1.1, and `rpi-sensor-lib` 0.2.4. A 24-hour 17-minute run produced 8,740 PostgreSQL rows with no sequence gaps, sensor-column nulls, communication failures, or service restarts.

Detailed chronological evidence remains in [VERIFICATION_LOG.md](VERIFICATION_LOG.md). The original migration sequence is summarized in [MIGRATION_PLAN.md](MIGRATION_PLAN.md).
