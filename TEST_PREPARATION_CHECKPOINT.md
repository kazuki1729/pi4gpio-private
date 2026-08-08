# Historical test-preparation checkpoint

This file preserves the outcome of the July 2026 pre-production test phase. It is superseded by the completed Week09 Ver3 acceptance results in [VERIFICATION_LOG.md](VERIFICATION_LOG.md) and must not be used as a current runbook.

## Completed preparation

- Removed the continuously running hardware comparison service.
- Added an isolated, dry-run-by-default Pi4gpio sensor test runner.
- Prevented execution while the production Week09 service was active.
- Separated the test virtual environment from production.
- Captured the formal 24-hour direct-backend baseline.
- Completed smoke, preliminary, and 60-cycle Pi4gpio hardware tests.
- Detected and fixed cached I2C, SPI, and UART handles that remained after client release.
- Added per-connection session ownership and release/disconnect regression tests.
- Verified rollback to direct access without restarting the corrected daemon.
- Corrected the journal analysis window and added regression coverage.

## Final result reached after this checkpoint

Week09 Ver3 was migrated to the Pi4gpio backend and tested with Pi4gpio 0.1.2, Python client 0.1.1, and `rpi-sensor-lib` 0.2.4. The 24-hour 17-minute run produced 8,740 PostgreSQL rows with no sequence gaps, sensor-column nulls, communication failures, or service restarts. The client held no physical-device descriptors; only `pi4gpiod` owned GPIO, I2C, SPI, and UART devices.

Direct mode and the previous daemon backup remain rollback assets until a separate retirement decision is recorded.
