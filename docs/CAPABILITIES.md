# Capabilities

This document describes product behavior, not a delivery schedule. A capability is listed as available only after its implementation, security controls, automated tests, and user documentation are complete.

| Area | 0.1.2 status | Notes |
| --- | --- | --- |
| GPIO input and output | Available | BCM GPIO numbering |
| GPIO edge monitoring | Available | Timestamped, bounded edge collection |
| I2C transfers | Available | Kernel `i2c-dev` backend |
| SPI transfers | Available | Kernel `spidev` backend |
| UART transfers | Available | Kernel `termios` backend |
| Resource ownership | Available | Scoped to one client connection |
| Disconnect cleanup | Available | Releases resources owned by the disconnected session |
| Python client | Available | Local Unix-socket client |
| Hardware PWM and servo pulses | Not available | No public API or timing guarantee |
| Waveform generation | Not available | No queued pulse or DMA waveform engine |
| Remote control | Not available | No network listener or remote authentication |
| pigpiod protocol compatibility | Not available | Native Pi4gpio protocol only |
| Bit-banged buses and script engine | Not available | Not part of the current public contract |

## Unreleased functionality on `main`

The source on `main` includes a bus-free, read-only `hello` operation for native protocol version and capability discovery. It preserves existing version 1 hardware request formats and does not acquire GPIO, I2C, SPI, or UART resources.

Private development also includes an opt-in, IPv4-loopback-only pigpiod binary listener for basic GPIO commands 0-4, read-only queries 16/17, and command 86 (`hardware_PWM`). Commands 19-21 and 99 provide a transport-only notification foundation: up to 32 in-band handles, begin/pause/close state, disconnect cleanup, little-endian 12-byte report framing, a pluggable sampler contract, and a bounded 256-report queue per handle. A full or disconnected queue closes that handle fail-closed instead of allowing unbounded memory growth. Compatibility-endpoint writes can publish observed bank-level transitions, but no continuous hardware sampler is attached, so external input edges, watchdog flags, alive reports, timing precision, and callback conformance remain unavailable. It is disabled by default, rejects commands outside that allowlist with an explicit error, and releases the connection's owned resources on disconnect. It has no unauthenticated LAN bind option; remote development use requires an SSH port forward. This partial frontend is not included in the 0.1.2 release artifacts and is not a claim of general pigpiod compatibility. The machine-readable matrix distinguishes transport foundations, locally implemented adapters, and commands that have passed comparative conformance testing.

A hardware-free DMA sampling plan is present for later Raspberry Pi 4 integration. Its default is a 5 us PCM-paced logical ring, with supported compatibility periods of 1, 2, 4, 5, 8, and 10 us. Ring size is bounded and power-of-two, DMA channel assignment is declared as kernel-mediated, and overrun is an explicit error that requires a stop or safe-state decision. A versioned fixed-width helper contract models all-or-nothing PCM/DMA/GPIO resource acquisition, an opaque read-only ring mapping, monotonic consumer acknowledgement, observable producer position, overrun shutdown, idempotent stop, and file-close cleanup. The contract reserves extension fields and rejects unknown flags, but does not assign ioctl numbers. No model allocates DMA memory, exposes physical or DMA addresses, accesses registers, loads a working kernel component, or provides a timing guarantee.

Unsupported features must not be inferred from internal types, experimental branches, or issue discussions.
