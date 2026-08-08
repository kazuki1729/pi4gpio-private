# Enforcing exclusive hardware access

Pi4gpio arbitrates only clients that connect through `pi4gpiod`. It cannot prevent another process from opening `/dev/gpiochip*`, `/dev/i2c-*`, `/dev/spidev*`, or a UART directly.

## Current Week09 policy

Week09 Ver3 uses the Pi4gpio backend. Its systemd drop-in hides physical GPIO, I2C, SPI, and UART devices from the client process, so only `pi4gpiod` can own them. Direct mode remains available only as a deliberate rollback path.

Before enabling a Pi4gpio client in production:

1. Stop or isolate every process that can access the same hardware directly.
2. Confirm device ownership with `fuser` or equivalent read-only inspection.
3. Apply `PrivateDevices=yes` and `DevicePolicy=closed` to the client service.
4. Allow only the Pi4gpio Unix socket required by the client.
5. Verify that the client has no physical-device file descriptors after startup.

The example drop-in is `systemd/sensor-tiered-client-pi4gpio-exclusive.conf`.

## Rollback to direct access

Rollback is manual. Do not implement automatic fallback from Pi4gpio to direct access because an in-flight operation may otherwise be executed twice or overlap a still-running daemon.

1. Stop the Pi4gpio-backed client.
2. Confirm that the client's connection has closed and the daemon released its cached hardware handles.
3. Confirm that no process holds the target devices.
4. Disable the exclusive Pi4gpio drop-in.
5. Start the direct-mode client and verify that it is the sole hardware owner.

Historical releases once required restarting the daemon to release cached I2C, SPI, and UART descriptors. That defect was fixed and hardware-verified before production migration, but ownership must still be checked during rollback.

## Scope

Changing shared udev permissions is intentionally avoided because it can affect unrelated projects on the same Raspberry Pi. Prefer per-service systemd restrictions and explicit verification.
