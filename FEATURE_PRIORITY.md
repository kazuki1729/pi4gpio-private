# Feature priorities and completion status

This document records the original MVP prioritization from 2026-07-12 and its current completion status. For future scope, [PIGPIO_SUPERSET_ROADMAP.md](PIGPIO_SUPERSET_ROADMAP.md) is authoritative.

## Basis for the MVP

The first scope was selected from the hardware interfaces actually used by `rpi-sensor-lib`:

| Interface | Use |
|---|---|
| I2C | BME280 pressure sensor |
| SPI | MCP3208 analog inputs |
| GPIO | button input and DHT22 signalling |
| UART | MH-Z19C CO2 sensor |

## Tier 1: required interfaces — complete

- I2C hardware access: `crates/pi4gpio-hw/src/i2c.rs`
- SPI hardware access: `crates/pi4gpio-hw/src/spi.rs`
- GPIO input/output and pull configuration: `crates/pi4gpio-hw/src/gpio.rs`
- UART access: `crates/pi4gpio-hw/src/uart.rs`

These interfaces, the Python client, and the `rpi-sensor-lib` dual backend are implemented and hardware-validated. Week09 Ver3 now runs through Pi4gpio in production.

## Tier 2: GPIO timing — complete

Timestamped edge monitoring is implemented in `crates/pi4gpio-hw/src/gpio_watch.rs`. Hardware testing found that kernel edge delivery was not reliable enough for the DHT22 workload, so the production path uses the bounded `WatchEdgesPolled` operation. Signal decoding remains a client responsibility.

## Later work

Hardware PWM, servo pulses, waveforms, remote access, and compatibility layers were outside the MVP. They are now tracked as future milestones rather than permanently excluded features. Bit-banged buses, 1-Wire, and a script engine remain uncommitted ideas until a concrete use case justifies their maintenance cost.

## Current next step

Maintain the validated local daemon and Python client while implementing roadmap milestones independently. A roadmap feature must not be described as available until its code, security controls, tests, and user documentation are complete.
