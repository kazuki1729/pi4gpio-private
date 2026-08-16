//! Internal command model separated from the native wire representation.
//!
//! Protocol frontends translate into these types before resource acquisition.
//! This keeps future native and pigpiod-compatible frontends from duplicating
//! hardware dispatch rules.

use crate::lock::BusId;
use crate::protocol::{BusRef, Operation, PullWire, PwmPolarityWire, Request};
use pi4gpio_hw::gpio::GpioMode;
use pi4gpio_hw::pwm::{PwmConfig, PwmPolarity, PwmRoute, PwmState};
use thiserror::Error;

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Hello {
        protocol_versions: Vec<u16>,
        requested_capabilities: Vec<String>,
    },
    Release {
        resource: BusId,
    },
    Query(QueryAction),
    Notification(NotificationAction),
    Hardware(HardwareCommand),
}

#[derive(Debug, PartialEq, Eq)]
pub enum QueryAction {
    Tick,
    HardwareRevision,
}

#[derive(Debug, PartialEq, Eq)]
pub enum NotificationAction {
    OpenInBand,
    Begin { handle: u32, bits: u32 },
    Pause { handle: u32 },
    Close { handle: u32 },
}

#[derive(Debug, PartialEq, Eq)]
pub enum HardwareCommand {
    Gpio {
        pin: u32,
        action: GpioAction,
    },
    Pwm {
        gpio: u32,
        action: PwmAction,
    },
    I2c {
        bus: u8,
        addr: u8,
        action: I2cAction,
    },
    Spi {
        bus: u8,
        chip_select: u8,
        action: SpiAction,
    },
    Uart {
        port: u8,
        baud_rate: u32,
        action: UartAction,
    },
}

impl HardwareCommand {
    pub fn resource(&self) -> BusId {
        match *self {
            Self::Gpio { pin, .. } => BusId::Gpio(pin),
            Self::Pwm { gpio, .. } => {
                let route = PwmRoute::for_pi4_gpio(gpio)
                    .expect("PWM commands are validated before resource lookup");
                BusId::Pwm {
                    chip: 0,
                    channel: route.channel,
                }
            }
            Self::I2c { bus, .. } => BusId::I2c(bus),
            Self::Spi {
                bus, chip_select, ..
            } => BusId::Spi(bus, chip_select),
            Self::Uart { port, .. } => BusId::Uart(port),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pull {
    None,
    Up,
    Down,
}

impl From<PullWire> for Pull {
    fn from(value: PullWire) -> Self {
        match value {
            PullWire::None => Self::None,
            PullWire::Up => Self::Up,
            PullWire::Down => Self::Down,
        }
    }
}

impl From<PwmPolarityWire> for PwmPolarity {
    fn from(value: PwmPolarityWire) -> Self {
        match value {
            PwmPolarityWire::Normal => Self::Normal,
            PwmPolarityWire::Inversed => Self::Inversed,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum GpioAction {
    SetMode {
        mode: GpioMode,
    },
    GetMode,
    SetPull {
        pull: Pull,
    },
    ReadLevel,
    Read {
        pull: Pull,
    },
    Write {
        value: bool,
    },
    WatchEdges {
        pre_pulse_low_ms: Option<u64>,
        max_events: usize,
        timeout_ms: u64,
        pull: Pull,
    },
    WatchEdgesPolled {
        pre_pulse_low_ms: Option<u64>,
        budget_ms: u64,
        idle_timeout_us: u64,
        glitch_filter_us: u64,
        pull: Pull,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum PwmAction {
    Apply { state: PwmState },
}

#[derive(Debug, PartialEq, Eq)]
pub enum I2cAction {
    Read { length: usize },
    Write { data: Vec<u8> },
    WriteRead { data: Vec<u8>, length: usize },
}

#[derive(Debug, PartialEq, Eq)]
pub enum SpiAction {
    Transfer { data: Vec<u8> },
}

#[derive(Debug, PartialEq, Eq)]
pub enum UartAction {
    Read { length: usize },
    Write { data: Vec<u8> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeEvent {
    pub timestamp_ns: u64,
    pub rising: bool,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("{0}")]
pub struct CommandError(String);

pub trait CommandFrontend {
    fn decode(&self, payload: &str) -> Result<Command, CommandError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NativeFrontend;

impl CommandFrontend for NativeFrontend {
    fn decode(&self, payload: &str) -> Result<Command, CommandError> {
        let request: Request =
            serde_json::from_str(payload).map_err(|error| CommandError(error.to_string()))?;
        request.try_into()
    }
}

impl TryFrom<Request> for Command {
    type Error = CommandError;

    fn try_from(request: Request) -> Result<Self, Self::Error> {
        request.validate().map_err(CommandError)?;

        match (request.bus, request.op) {
            (
                None,
                Operation::Hello {
                    protocol_versions,
                    requested_capabilities,
                },
            ) => Ok(Self::Hello {
                protocol_versions,
                requested_capabilities,
            }),
            (Some(bus), Operation::Release) => Ok(Self::Release {
                resource: BusId::try_from(&bus).map_err(CommandError)?,
            }),
            (Some(BusRef::Gpio { pin }), Operation::Read { pull }) => {
                Ok(Self::Hardware(HardwareCommand::Gpio {
                    pin,
                    action: GpioAction::Read { pull: pull.into() },
                }))
            }
            (Some(BusRef::Gpio { pin }), Operation::Write { value }) => {
                Ok(Self::Hardware(HardwareCommand::Gpio {
                    pin,
                    action: GpioAction::Write { value },
                }))
            }
            (
                Some(BusRef::Pwm { gpio }),
                Operation::PwmApply {
                    frequency_hz,
                    duty_ppm,
                    polarity,
                    enabled,
                },
            ) => {
                let config =
                    PwmConfig::from_frequency_duty_ppm(frequency_hz, duty_ppm, polarity.into())
                        .map_err(|error| CommandError(error.to_string()))?;
                Ok(Self::Hardware(HardwareCommand::Pwm {
                    gpio,
                    action: PwmAction::Apply {
                        state: PwmState { config, enabled },
                    },
                }))
            }
            (
                Some(BusRef::Gpio { pin }),
                Operation::WatchEdges {
                    pre_pulse_low_ms,
                    max_events,
                    timeout_ms,
                    pull,
                },
            ) => Ok(Self::Hardware(HardwareCommand::Gpio {
                pin,
                action: GpioAction::WatchEdges {
                    pre_pulse_low_ms,
                    max_events,
                    timeout_ms,
                    pull: pull.into(),
                },
            })),
            (
                Some(BusRef::Gpio { pin }),
                Operation::WatchEdgesPolled {
                    pre_pulse_low_ms,
                    budget_ms,
                    idle_timeout_us,
                    glitch_filter_us,
                    pull,
                },
            ) => Ok(Self::Hardware(HardwareCommand::Gpio {
                pin,
                action: GpioAction::WatchEdgesPolled {
                    pre_pulse_low_ms,
                    budget_ms,
                    idle_timeout_us,
                    glitch_filter_us,
                    pull: pull.into(),
                },
            })),
            (Some(BusRef::I2c { bus, addr }), Operation::ReadBytes { length }) => {
                Ok(Self::Hardware(HardwareCommand::I2c {
                    bus,
                    addr,
                    action: I2cAction::Read { length },
                }))
            }
            (Some(BusRef::I2c { bus, addr }), Operation::WriteBytes { data }) => {
                Ok(Self::Hardware(HardwareCommand::I2c {
                    bus,
                    addr,
                    action: I2cAction::Write { data },
                }))
            }
            (Some(BusRef::I2c { bus, addr }), Operation::WriteReadBytes { data, length }) => {
                Ok(Self::Hardware(HardwareCommand::I2c {
                    bus,
                    addr,
                    action: I2cAction::WriteRead { data, length },
                }))
            }
            (Some(BusRef::Spi { bus, chip_select }), Operation::Transfer { data }) => {
                Ok(Self::Hardware(HardwareCommand::Spi {
                    bus,
                    chip_select,
                    action: SpiAction::Transfer { data },
                }))
            }
            (Some(BusRef::Uart { port, baud_rate }), Operation::ReadBytes { length }) => {
                Ok(Self::Hardware(HardwareCommand::Uart {
                    port,
                    baud_rate,
                    action: UartAction::Read { length },
                }))
            }
            (Some(BusRef::Uart { port, baud_rate }), Operation::WriteBytes { data }) => {
                Ok(Self::Hardware(HardwareCommand::Uart {
                    port,
                    baud_rate,
                    action: UartAction::Write { data },
                }))
            }
            _ => Err(CommandError(
                "validated request could not be translated".to_string(),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(json: &str) -> Result<Command, CommandError> {
        NativeFrontend.decode(json)
    }

    #[test]
    fn hello_remains_bus_free() {
        assert_eq!(
            command(
                r#"{"op":{"hello":{"protocol_versions":[1],"requested_capabilities":["gpio.read"]}}}"#
            ),
            Ok(Command::Hello {
                protocol_versions: vec![1],
                requested_capabilities: vec!["gpio.read".to_string()],
            })
        );
    }

    #[test]
    fn gpio_request_becomes_typed_command() {
        assert_eq!(
            command(r#"{"bus":{"type":"gpio","pin":17},"op":{"read":{"pull":"up"}}}"#),
            Ok(Command::Hardware(HardwareCommand::Gpio {
                pin: 17,
                action: GpioAction::Read { pull: Pull::Up },
            }))
        );
    }

    #[test]
    fn release_carries_only_the_lock_resource() {
        assert_eq!(
            command(r#"{"bus":{"type":"i2c","bus":1,"addr":118},"op":"release"}"#),
            Ok(Command::Release {
                resource: BusId::I2c(1),
            })
        );
    }

    #[test]
    fn pwm_request_becomes_validated_typed_command() {
        let decoded = command(
            r#"{"bus":{"type":"pwm","gpio":12},"op":{"pwm_apply":{"frequency_hz":1000,"duty_ppm":250000,"polarity":"normal","enabled":true}}}"#,
        )
        .unwrap();
        let Command::Hardware(HardwareCommand::Pwm {
            gpio,
            action: PwmAction::Apply { state },
        }) = decoded
        else {
            panic!("wrong command");
        };
        assert_eq!(gpio, 12);
        assert_eq!(state.config.period_ns(), 1_000_000);
        assert_eq!(state.config.duty_cycle_ns(), 250_000);
        assert!(state.enabled);
    }

    #[test]
    fn pwm_release_uses_the_physical_channel_resource() {
        assert_eq!(
            command(r#"{"bus":{"type":"pwm","gpio":18},"op":"release"}"#),
            Ok(Command::Release {
                resource: BusId::Pwm {
                    chip: 0,
                    channel: 0,
                },
            })
        );
    }

    #[test]
    fn mismatched_wire_operation_is_rejected_before_translation() {
        let error = command(
            r#"{"bus":{"type":"spi","bus":0,"chip_select":0},"op":{"read":{"pull":"none"}}}"#,
        )
        .expect_err("mismatched command must fail");
        assert_eq!(
            error.to_string(),
            "this operation is not supported for the selected bus"
        );
    }

    #[test]
    fn native_frontend_conforms_to_shared_internal_command_contract() {
        let cases = [
            (
                r#"{"op":{"hello":{"protocol_versions":[1],"requested_capabilities":[]}}}"#,
                "hello",
            ),
            (
                r#"{"bus":{"type":"gpio","pin":4},"op":"release"}"#,
                "release",
            ),
            (
                r#"{"bus":{"type":"gpio","pin":4},"op":{"read":{"pull":"down"}}}"#,
                "gpio.read",
            ),
            (
                r#"{"bus":{"type":"gpio","pin":4},"op":{"write":{"value":true}}}"#,
                "gpio.write",
            ),
            (
                r#"{"bus":{"type":"gpio","pin":4},"op":{"watch_edges":{"pre_pulse_low_ms":null,"max_events":2,"timeout_ms":10}}}"#,
                "gpio.watch_edges",
            ),
            (
                r#"{"bus":{"type":"gpio","pin":4},"op":{"watch_edges_polled":{"pre_pulse_low_ms":null,"budget_ms":10}}}"#,
                "gpio.watch_edges_polled",
            ),
            (
                r#"{"bus":{"type":"pwm","gpio":12},"op":{"pwm_apply":{"frequency_hz":1000,"duty_ppm":250000}}}"#,
                "pwm.hardware",
            ),
            (
                r#"{"bus":{"type":"i2c","bus":1,"addr":64},"op":{"read_bytes":{"length":2}}}"#,
                "i2c.read",
            ),
            (
                r#"{"bus":{"type":"i2c","bus":1,"addr":64},"op":{"write_bytes":{"data":[1]}}}"#,
                "i2c.write",
            ),
            (
                r#"{"bus":{"type":"i2c","bus":1,"addr":64},"op":{"write_read_bytes":{"data":[1],"length":2}}}"#,
                "i2c.write_read",
            ),
            (
                r#"{"bus":{"type":"spi","bus":0,"chip_select":1},"op":{"transfer":{"data":[170]}}}"#,
                "spi.transfer",
            ),
            (
                r#"{"bus":{"type":"uart","port":0,"baud_rate":115200},"op":{"read_bytes":{"length":8}}}"#,
                "uart.read",
            ),
            (
                r#"{"bus":{"type":"uart","port":0,"baud_rate":115200},"op":{"write_bytes":{"data":[65]}}}"#,
                "uart.write",
            ),
        ];

        for (payload, expected_kind) in cases {
            let decoded = NativeFrontend
                .decode(payload)
                .expect("conformance case must decode");
            let actual_kind = match decoded {
                Command::Hello { .. } => "hello",
                Command::Release { .. } => "release",
                Command::Query(QueryAction::Tick) => "pigpiod.tick",
                Command::Query(QueryAction::HardwareRevision) => "pigpiod.hardware_revision",
                Command::Notification(_) => "pigpiod.notification",
                Command::Hardware(HardwareCommand::Gpio {
                    action:
                        GpioAction::SetMode { .. }
                        | GpioAction::GetMode
                        | GpioAction::SetPull { .. }
                        | GpioAction::ReadLevel,
                    ..
                }) => "pigpiod.gpio",
                Command::Hardware(HardwareCommand::Gpio {
                    action: GpioAction::Read { .. },
                    ..
                }) => "gpio.read",
                Command::Hardware(HardwareCommand::Gpio {
                    action: GpioAction::Write { .. },
                    ..
                }) => "gpio.write",
                Command::Hardware(HardwareCommand::Gpio {
                    action: GpioAction::WatchEdges { .. },
                    ..
                }) => "gpio.watch_edges",
                Command::Hardware(HardwareCommand::Gpio {
                    action: GpioAction::WatchEdgesPolled { .. },
                    ..
                }) => "gpio.watch_edges_polled",
                Command::Hardware(HardwareCommand::Pwm {
                    action: PwmAction::Apply { .. },
                    ..
                }) => "pwm.hardware",
                Command::Hardware(HardwareCommand::I2c {
                    action: I2cAction::Read { .. },
                    ..
                }) => "i2c.read",
                Command::Hardware(HardwareCommand::I2c {
                    action: I2cAction::Write { .. },
                    ..
                }) => "i2c.write",
                Command::Hardware(HardwareCommand::I2c {
                    action: I2cAction::WriteRead { .. },
                    ..
                }) => "i2c.write_read",
                Command::Hardware(HardwareCommand::Spi {
                    action: SpiAction::Transfer { .. },
                    ..
                }) => "spi.transfer",
                Command::Hardware(HardwareCommand::Uart {
                    action: UartAction::Read { .. },
                    ..
                }) => "uart.read",
                Command::Hardware(HardwareCommand::Uart {
                    action: UartAction::Write { .. },
                    ..
                }) => "uart.write",
            };
            assert_eq!(actual_kind, expected_kind);
        }
    }
}
