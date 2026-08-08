# Historical Week09 Ver2 cutover — 2026-07-23

This is a historical checkpoint. Week09 Ver3 later became the production Pi4gpio deployment and passed the final 24-hour 17-minute acceptance run recorded in [VERIFICATION_LOG.md](VERIFICATION_LOG.md).

## Result

Week09 Ver2 was moved from direct hardware access to a separate Pi4gpio-backed environment. The client was restricted with `PrivateDevices=yes` and `DevicePolicy=closed`, continued delivering all sensor values every ten seconds, and held no physical hardware descriptors.

## Daemon restart test

The daemon was deliberately restarted while the client process remained running. The client reconnected within two seconds, data delivery continued, both services retained zero automatic restarts, and the unsent queue remained empty.

## Rollback preparation

A temporary rollback timer was created before cutover and removed after the smoke and reconnection tests passed. The original direct environment was retained. Rollback required verifying that the other Week09 version was inactive and that only the selected backend owned the target devices.

The machine-readable result is preserved in `baselines/pi4gpio_week09_cutover_20260723.json`.
