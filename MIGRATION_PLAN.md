# Week09 migration record and rollback policy

This document records the completed migration of `rpi-sensor-lib` and Week09 from direct hardware access to Pi4gpio. It is no longer a future implementation plan.

## Completed migration

`rpi-sensor-lib` supports `RPI_SENSOR_BACKEND=direct|pi4gpio`. The Pi4gpio backend covers button GPIO, BME280 over I2C, MCP3208 over SPI, MH-Z19C over UART, and bounded high-speed GPIO polling for DHT22.

The migration proceeded one interface at a time, followed by isolated integration tests, a staged Week09 cutover, daemon-restart recovery tests, and a 24-hour 17-minute Week09 Ver3 acceptance run. The validated versions are:

- Pi4gpio 0.1.2
- `pi4gpio-client` 0.1.1
- `rpi-sensor-lib` 0.2.4

The canonical library repository is [ours-labs/rpi-sensor-lib](https://github.com/ours-labs/rpi-sensor-lib).

## Safety model

Pi4gpio arbitrates only operations that pass through the daemon. A direct process can bypass its lock table, so direct and Pi4gpio clients must never access the same hardware concurrently. This is especially important for UART, where concurrent readers can corrupt command/response framing.

Production clients use systemd device restrictions so they cannot open physical GPIO, I2C, SPI, or UART devices. See [EXCLUSIVE_ACCESS.md](EXCLUSIVE_ACCESS.md).

The old continuously running comparison service was removed after it was found to compete for UART. Comparisons are now performed only during a maintenance window or from passive logs that do not touch hardware.

## Connection recovery

The Python client reconnects with bounded exponential backoff. It does not replay the request that was in flight when the connection failed because the client cannot know whether that operation was executed. The caller records one failed sample and continues with the next normal cycle.

Connection release and disconnect cleanup close cached I2C, SPI, and UART handles before releasing ownership. This fixed the residual-file-descriptor blocker discovered during the first rollback test.

## Rollback policy

Direct mode is retained as an explicit, manual rollback path. It must not be removed merely because the initial migration passed.

1. Stop the Pi4gpio-backed client.
2. Confirm that its Unix-socket connection is closed.
3. Confirm that `pi4gpiod` has released the target hardware descriptors.
4. Disable the Pi4gpio-exclusive systemd drop-in.
5. Start the direct backend and verify exclusive device ownership.

Automatic fallback is prohibited because it could overlap with an in-flight daemon operation or execute a write twice.

Removal of direct mode requires a separate recorded decision after long-term stability evidence and a tested recovery alternative. Retirement of `rpi-hw-lock` also remains conditional on confirming that every ad-hoc hardware user has migrated to Pi4gpio; that repository-wide condition has not yet been verified.

## Evidence

Detailed chronological results are preserved in [VERIFICATION_LOG.md](VERIFICATION_LOG.md). The older [TEST_PREPARATION_CHECKPOINT.md](TEST_PREPARATION_CHECKPOINT.md) and [WEEK09_CUTOVER_20260723.md](WEEK09_CUTOVER_20260723.md) are historical checkpoints, not current operating instructions.
