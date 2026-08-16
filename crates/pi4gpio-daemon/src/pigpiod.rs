//! Restricted pigpiod binary compatibility frontend.
//!
//! The listener is opt-in, binds only to IPv4 loopback, and accepts only the
//! explicitly implemented GPIO and hardware PWM commands. Remote use therefore requires an
//! explicit SSH port forward; this module never creates a LAN-facing listener.

use crate::client::ClientId;
use crate::command::{
    Command, GpioAction, HardwareCommand, NotificationAction, Pull, PwmAction, QueryAction,
};
use crate::lock::BusId;
use crate::notification::{NotificationError, NotificationReport};
use crate::protocol::Response;
use crate::socket::{cleanup_client_resources, dispatch_for_client, ClientResources, Peripherals};
use pi4gpio_hw::gpio::GpioMode;
use pi4gpio_hw::pwm::{PwmConfig, PwmPolarity, PwmRoute, PwmState};
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub const PI_CMD_MODES: u32 = 0;
pub const PI_CMD_MODEG: u32 = 1;
pub const PI_CMD_PUD: u32 = 2;
pub const PI_CMD_READ: u32 = 3;
pub const PI_CMD_WRITE: u32 = 4;
pub const PI_CMD_TICK: u32 = 16;
pub const PI_CMD_HWVER: u32 = 17;
pub const PI_CMD_NB: u32 = 19;
pub const PI_CMD_NP: u32 = 20;
pub const PI_CMD_NC: u32 = 21;
pub const PI_CMD_HP: u32 = 86;
pub const PI_CMD_NOIB: u32 = 99;
pub const PIGPIOD_HEADER_BYTES: usize = 16;
pub const HARDWARE_PWM_EXTENSION_BYTES: usize = 4;
pub const PI4_HARDWARE_PWM_MAX_HZ: u32 = 187_500_000;
pub const HARDWARE_PWM_DUTY_SCALE: u32 = 1_000_000;
pub const PI_BAD_GPIO: i32 = -3;
pub const PI_BAD_MODE: i32 = -4;
pub const PI_BAD_LEVEL: i32 = -5;
pub const PI_BAD_PUD: i32 = -6;
pub const PI_NO_HANDLE: i32 = -24;
pub const PI_BAD_HANDLE: i32 = -25;
pub const PI_NOT_HPWM_GPIO: i32 = -95;
pub const PI_BAD_HPWM_FREQ: i32 = -96;
pub const PI_BAD_HPWM_DUTY: i32 = -97;
pub const PI_INIT_FAILED: i32 = -1;
pub const PI_BAD_PARAM: i32 = -81;
pub const PI_UNKNOWN_COMMAND: i32 = -88;
pub const PI_HPWM_ILLEGAL: i32 = -100;
const PIGPIO_USER_GPIO_MAX: u32 = 53;

#[derive(Debug, Default, Clone, Copy)]
pub struct PigpiodFrontend;

impl PigpiodFrontend {
    pub fn decode_frame(&self, frame: &[u8]) -> Result<Command, PigpiodDecodeError> {
        if frame.len() < PIGPIOD_HEADER_BYTES {
            return Err(PigpiodDecodeError::TruncatedHeader {
                actual: frame.len(),
            });
        }

        let command_number = word(frame, 0);
        let gpio = word(frame, 4);
        let parameter = word(frame, 8);
        let extension_bytes = word(frame, 12) as usize;
        let expected_extension = expected_extension_bytes(command_number)
            .ok_or(PigpiodDecodeError::UnsupportedCommand(command_number))?;
        if extension_bytes != expected_extension {
            return Err(PigpiodDecodeError::InvalidExtensionLength {
                expected: expected_extension,
                actual: extension_bytes,
            });
        }
        let expected = PIGPIOD_HEADER_BYTES + extension_bytes;
        if frame.len() != expected {
            return Err(PigpiodDecodeError::InvalidFrameLength {
                expected,
                actual: frame.len(),
            });
        }
        match command_number {
            PI_CMD_TICK => return Ok(Command::Query(QueryAction::Tick)),
            PI_CMD_HWVER => return Ok(Command::Query(QueryAction::HardwareRevision)),
            PI_CMD_NOIB => return Ok(Command::Notification(NotificationAction::OpenInBand)),
            PI_CMD_NB => {
                return Ok(Command::Notification(NotificationAction::Begin {
                    handle: gpio,
                    bits: parameter,
                }))
            }
            PI_CMD_NP => {
                return Ok(Command::Notification(NotificationAction::Pause {
                    handle: gpio,
                }))
            }
            PI_CMD_NC => {
                return Ok(Command::Notification(NotificationAction::Close {
                    handle: gpio,
                }))
            }
            _ => {}
        }

        if gpio > PIGPIO_USER_GPIO_MAX {
            return Err(PigpiodDecodeError::InvalidGpio(gpio));
        }

        let gpio_command = |action| Command::Hardware(HardwareCommand::Gpio { pin: gpio, action });
        match command_number {
            PI_CMD_MODES => {
                let mode = match parameter {
                    0 => GpioMode::Input,
                    1 => GpioMode::Output,
                    2 => GpioMode::Alt5,
                    3 => GpioMode::Alt4,
                    4 => GpioMode::Alt0,
                    5 => GpioMode::Alt1,
                    6 => GpioMode::Alt2,
                    7 => GpioMode::Alt3,
                    _ => return Err(PigpiodDecodeError::InvalidMode(parameter)),
                };
                return Ok(gpio_command(GpioAction::SetMode { mode }));
            }
            PI_CMD_MODEG => return Ok(gpio_command(GpioAction::GetMode)),
            PI_CMD_PUD => {
                let pull = match parameter {
                    0 => Pull::None,
                    1 => Pull::Down,
                    2 => Pull::Up,
                    _ => return Err(PigpiodDecodeError::InvalidPull(parameter)),
                };
                return Ok(gpio_command(GpioAction::SetPull { pull }));
            }
            PI_CMD_READ => return Ok(gpio_command(GpioAction::ReadLevel)),
            PI_CMD_WRITE => {
                let value = match parameter {
                    0 => false,
                    1 => true,
                    _ => return Err(PigpiodDecodeError::InvalidLevel(parameter)),
                };
                return Ok(gpio_command(GpioAction::Write { value }));
            }
            PI_CMD_HP => {}
            _ => unreachable!("command allowlist checked above"),
        }

        let frequency_hz = parameter;
        let duty_ppm = word(frame, PIGPIOD_HEADER_BYTES);

        let route = PwmRoute::for_pi4_gpio(gpio)
            .map_err(|_| PigpiodDecodeError::UnsupportedHardwarePwmGpio(gpio))?;
        if duty_ppm > HARDWARE_PWM_DUTY_SCALE {
            return Err(PigpiodDecodeError::InvalidDuty(duty_ppm));
        }
        if frequency_hz > PI4_HARDWARE_PWM_MAX_HZ {
            return Err(PigpiodDecodeError::InvalidFrequency(frequency_hz));
        }

        let resource = BusId::Pwm {
            chip: 0,
            channel: route.channel,
        };
        if frequency_hz == 0 {
            return Ok(Command::Release { resource });
        }

        let config = PwmConfig::from_frequency_duty_ppm(
            u64::from(frequency_hz),
            duty_ppm,
            PwmPolarity::Normal,
        )
        .map_err(|_| PigpiodDecodeError::InvalidFrequency(frequency_hz))?;
        Ok(Command::Hardware(HardwareCommand::Pwm {
            gpio,
            action: PwmAction::Apply {
                state: PwmState {
                    config,
                    // pigpio keeps hardware PWM selected when duty is zero;
                    // only frequency zero requests stop.
                    enabled: true,
                },
            },
        }))
    }

    pub fn encode_result(
        &self,
        request_frame: &[u8],
        result: i32,
    ) -> Result<[u8; PIGPIOD_HEADER_BYTES], PigpiodDecodeError> {
        if request_frame.len() < PIGPIOD_HEADER_BYTES {
            return Err(PigpiodDecodeError::TruncatedHeader {
                actual: request_frame.len(),
            });
        }

        let mut response = [0_u8; PIGPIOD_HEADER_BYTES];
        response[0..12].copy_from_slice(&request_frame[0..12]);
        response[12..16].copy_from_slice(&result.to_le_bytes());
        Ok(response)
    }
}

pub(crate) async fn handle_client(
    stream: TcpStream,
    peer: SocketAddr,
    peripherals: Arc<Peripherals>,
) -> io::Result<()> {
    let client_id = ClientId::from_loopback_peer(peer)?;
    println!("pi4gpiod: compatibility client connected ({client_id:?})");

    let (mut reader, mut writer) = stream.into_split();
    let mut resources = ClientResources::default();
    let result = process_requests(
        &mut reader,
        &mut writer,
        &client_id,
        &peripherals,
        &mut resources,
    )
    .await;

    cleanup_client_resources(&peripherals, &mut resources);
    println!("pi4gpiod: compatibility client disconnected ({client_id:?})");
    result
}

async fn process_requests(
    reader: &mut tokio::net::tcp::OwnedReadHalf,
    writer: &mut tokio::net::tcp::OwnedWriteHalf,
    client_id: &ClientId,
    peripherals: &Arc<Peripherals>,
    resources: &mut ClientResources,
) -> io::Result<()> {
    loop {
        let mut header = [0_u8; PIGPIOD_HEADER_BYTES];
        match reader.read_exact(&mut header).await {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(error) => return Err(error),
        }

        let command_number = word(&header, 0);
        let Some(expected_extension) = expected_extension_bytes(command_number) else {
            write_result(writer, &header, PI_UNKNOWN_COMMAND).await?;
            // The extension layout of non-allowlisted commands is deliberately
            // not parsed. Close to avoid losing stream framing.
            return Ok(());
        };

        let extension_bytes = word(&header, 12) as usize;
        if extension_bytes != expected_extension {
            write_result(writer, &header, PI_BAD_PARAM).await?;
            return Ok(());
        }

        let mut extension = vec![0_u8; extension_bytes];
        if !extension.is_empty() {
            if let Err(error) = reader.read_exact(&mut extension).await {
                if error.kind() == io::ErrorKind::UnexpectedEof {
                    write_result(writer, &header, PI_BAD_PARAM).await?;
                    return Ok(());
                }
                return Err(error);
            }
        }

        let frame = [header.as_slice(), extension.as_slice()].concat();
        let command = match PigpiodFrontend.decode_frame(&frame) {
            Ok(command) => command,
            Err(error) => {
                let code = error.pigpio_result_code().unwrap_or(PI_BAD_PARAM);
                write_result(writer, &header, code).await?;
                continue;
            }
        };

        if command == Command::Notification(NotificationAction::OpenInBand) {
            let (handle, receiver) = match peripherals.notifications.open_in_band() {
                Ok(opened) => opened,
                Err(NotificationError::NoHandle) => {
                    write_result(writer, &header, PI_NO_HANDLE).await?;
                    continue;
                }
                Err(NotificationError::BadHandle(_)) => unreachable!("open cannot return bad handle"),
            };
            if let Err(error) = write_result(writer, &header, handle as i32).await {
                let _ = peripherals.notifications.close(handle);
                return Err(error);
            }
            let result = stream_notifications(reader, writer, receiver).await;
            let _ = peripherals.notifications.close(handle);
            return result;
        }

        let peripherals = Arc::clone(peripherals);
        let client_id = client_id.clone();
        let mut owned_resources = std::mem::take(resources);
        let (response, owned_resources) = tokio::task::spawn_blocking(move || {
            let response =
                dispatch_for_client(&command, &client_id, &peripherals, &mut owned_resources);
            (response, owned_resources)
        })
        .await
        .expect("compatibility dispatch task panicked");
        *resources = owned_resources;
        write_result(
            writer,
            &header,
            response_result_code(&response, command_number),
        )
        .await?;
    }
}

async fn write_result(
    writer: &mut tokio::net::tcp::OwnedWriteHalf,
    request_header: &[u8; PIGPIOD_HEADER_BYTES],
    result: i32,
) -> io::Result<()> {
    let response = PigpiodFrontend
        .encode_result(request_header, result)
        .expect("complete request header");
    writer.write_all(&response).await
}

fn response_result_code(response: &Response, command_number: u32) -> i32 {
    if response.ok {
        if matches!(command_number, PI_CMD_MODEG | PI_CMD_TICK | PI_CMD_HWVER) {
            return response.number.unwrap_or(0) as i32;
        }
        if command_number == PI_CMD_READ {
            return i32::from(response.value.unwrap_or(false));
        }
        return 0;
    }
    match response.error.as_deref() {
        Some("hw_error:notification:no_handle") => PI_NO_HANDLE,
        Some("hw_error:notification:bad_handle") => PI_BAD_HANDLE,
        Some(error) if error.starts_with("locked_by:") && command_number == PI_CMD_HP => {
            PI_HPWM_ILLEGAL
        }
        _ => PI_INIT_FAILED,
    }
}

fn expected_extension_bytes(command: u32) -> Option<usize> {
    match command {
        PI_CMD_MODES
        | PI_CMD_MODEG
        | PI_CMD_PUD
        | PI_CMD_READ
        | PI_CMD_WRITE
        | PI_CMD_TICK
        | PI_CMD_HWVER
        | PI_CMD_NB
        | PI_CMD_NP
        | PI_CMD_NC
        | PI_CMD_NOIB => Some(0),
        PI_CMD_HP => Some(HARDWARE_PWM_EXTENSION_BYTES),
        _ => None,
    }
}

async fn stream_notifications(
    reader: &mut tokio::net::tcp::OwnedReadHalf,
    writer: &mut tokio::net::tcp::OwnedWriteHalf,
    mut receiver: tokio::sync::mpsc::UnboundedReceiver<NotificationReport>,
) -> io::Result<()> {
    loop {
        tokio::select! {
            report = receiver.recv() => match report {
                Some(report) => {
                    let encoded = report.encode();
                    writer.write_all(&encoded).await?;
                }
                None => return Ok(()),
            },
            input = reader.read_u8() => match input {
                Ok(_) => return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "notification connection is write-only after NOIB",
                )),
                Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
                Err(error) => return Err(error),
            },
        }
    }
}

fn word(frame: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(
        frame[offset..offset + 4]
            .try_into()
            .expect("validated pigpiod word boundary"),
    )
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PigpiodDecodeError {
    #[error("pigpiod header requires {PIGPIOD_HEADER_BYTES} bytes, got {actual}")]
    TruncatedHeader { actual: usize },
    #[error("pigpiod command {0} is not implemented by this adapter")]
    UnsupportedCommand(u32),
    #[error("pigpiod command extension requires {expected} bytes, got {actual}")]
    InvalidExtensionLength { expected: usize, actual: usize },
    #[error("pigpiod frame requires {expected} bytes, got {actual}")]
    InvalidFrameLength { expected: usize, actual: usize },
    #[error("GPIO {0} is outside the pigpiod user GPIO range")]
    InvalidGpio(u32),
    #[error("GPIO mode must be 0..=7, got {0}")]
    InvalidMode(u32),
    #[error("GPIO level must be 0 or 1, got {0}")]
    InvalidLevel(u32),
    #[error("GPIO pull setting must be 0..=2, got {0}")]
    InvalidPull(u32),
    #[error("GPIO {0} is not a supported Raspberry Pi 4 hardware PWM route")]
    UnsupportedHardwarePwmGpio(u32),
    #[error("hardware PWM frequency must be 0..={PI4_HARDWARE_PWM_MAX_HZ}, got {0}")]
    InvalidFrequency(u32),
    #[error("hardware PWM duty must be 0..={HARDWARE_PWM_DUTY_SCALE}, got {0}")]
    InvalidDuty(u32),
}

impl PigpiodDecodeError {
    pub fn pigpio_result_code(&self) -> Option<i32> {
        match *self {
            Self::InvalidGpio(_) => Some(PI_BAD_GPIO),
            Self::InvalidMode(_) => Some(PI_BAD_MODE),
            Self::InvalidLevel(_) => Some(PI_BAD_LEVEL),
            Self::InvalidPull(_) => Some(PI_BAD_PUD),
            Self::UnsupportedHardwarePwmGpio(gpio) if gpio > 53 => Some(PI_BAD_GPIO),
            Self::UnsupportedHardwarePwmGpio(_) => Some(PI_NOT_HPWM_GPIO),
            Self::InvalidFrequency(_) => Some(PI_BAD_HPWM_FREQ),
            Self::InvalidDuty(_) => Some(PI_BAD_HPWM_DUTY),
            Self::TruncatedHeader { .. }
            | Self::UnsupportedCommand(_)
            | Self::InvalidExtensionLength { .. }
            | Self::InvalidFrameLength { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hardware_pwm_frame(gpio: u32, frequency_hz: u32, duty_ppm: u32) -> Vec<u8> {
        [
            PI_CMD_HP.to_le_bytes(),
            gpio.to_le_bytes(),
            frequency_hz.to_le_bytes(),
            (HARDWARE_PWM_EXTENSION_BYTES as u32).to_le_bytes(),
            duty_ppm.to_le_bytes(),
        ]
        .concat()
    }

    fn basic_frame(command: u32, gpio: u32, parameter: u32) -> Vec<u8> {
        [
            command.to_le_bytes(),
            gpio.to_le_bytes(),
            parameter.to_le_bytes(),
            0_u32.to_le_bytes(),
        ]
        .concat()
    }

    #[test]
    fn basic_gpio_commands_translate_to_shared_gpio_actions() {
        let fixtures = [
            (
                basic_frame(PI_CMD_MODES, 12, 7),
                GpioAction::SetMode {
                    mode: GpioMode::Alt3,
                },
            ),
            (basic_frame(PI_CMD_MODEG, 12, 0), GpioAction::GetMode),
            (
                basic_frame(PI_CMD_PUD, 12, 2),
                GpioAction::SetPull { pull: Pull::Up },
            ),
            (basic_frame(PI_CMD_READ, 12, 0), GpioAction::ReadLevel),
            (
                basic_frame(PI_CMD_WRITE, 12, 1),
                GpioAction::Write { value: true },
            ),
        ];

        for (frame, expected_action) in fixtures {
            assert_eq!(
                PigpiodFrontend.decode_frame(&frame),
                Ok(Command::Hardware(HardwareCommand::Gpio {
                    pin: 12,
                    action: expected_action,
                }))
            );
        }
    }

    #[test]
    fn basic_gpio_validation_maps_to_pigpio_errors() {
        let fixtures = [
            (
                basic_frame(PI_CMD_READ, 54, 0),
                PigpiodDecodeError::InvalidGpio(54),
                PI_BAD_GPIO,
            ),
            (
                basic_frame(PI_CMD_MODES, 12, 8),
                PigpiodDecodeError::InvalidMode(8),
                PI_BAD_MODE,
            ),
            (
                basic_frame(PI_CMD_PUD, 12, 3),
                PigpiodDecodeError::InvalidPull(3),
                PI_BAD_PUD,
            ),
            (
                basic_frame(PI_CMD_WRITE, 12, 2),
                PigpiodDecodeError::InvalidLevel(2),
                PI_BAD_LEVEL,
            ),
        ];

        for (frame, expected_error, expected_code) in fixtures {
            let error = PigpiodFrontend.decode_frame(&frame).unwrap_err();
            assert_eq!(error, expected_error);
            assert_eq!(error.pigpio_result_code(), Some(expected_code));
        }
    }

    #[test]
    fn read_only_query_commands_ignore_header_parameters() {
        assert_eq!(
            PigpiodFrontend.decode_frame(&basic_frame(PI_CMD_TICK, u32::MAX, u32::MAX)),
            Ok(Command::Query(QueryAction::Tick))
        );
        assert_eq!(
            PigpiodFrontend.decode_frame(&basic_frame(PI_CMD_HWVER, u32::MAX, u32::MAX)),
            Ok(Command::Query(QueryAction::HardwareRevision))
        );
    }

    #[test]
    fn notification_control_commands_translate_to_typed_actions() {
        let fixtures = [
            (
                basic_frame(PI_CMD_NOIB, u32::MAX, u32::MAX),
                NotificationAction::OpenInBand,
            ),
            (
                basic_frame(PI_CMD_NB, 7, 0x0000_0010),
                NotificationAction::Begin {
                    handle: 7,
                    bits: 0x0000_0010,
                },
            ),
            (
                basic_frame(PI_CMD_NP, 7, u32::MAX),
                NotificationAction::Pause { handle: 7 },
            ),
            (
                basic_frame(PI_CMD_NC, 7, u32::MAX),
                NotificationAction::Close { handle: 7 },
            ),
        ];
        for (frame, action) in fixtures {
            assert_eq!(
                PigpiodFrontend.decode_frame(&frame),
                Ok(Command::Notification(action))
            );
        }
    }

    #[test]
    fn command_86_fixture_translates_to_shared_pwm_command() {
        let decoded = PigpiodFrontend
            .decode_frame(&hardware_pwm_frame(12, 1_000, 250_000))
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
    fn zero_frequency_translates_to_channel_release() {
        let decoded = PigpiodFrontend
            .decode_frame(&hardware_pwm_frame(18, 0, 500_000))
            .unwrap();
        assert_eq!(
            decoded,
            Command::Release {
                resource: BusId::Pwm {
                    chip: 0,
                    channel: 0,
                },
            }
        );
    }

    #[test]
    fn zero_duty_keeps_pwm_enabled_like_pigpio() {
        let decoded = PigpiodFrontend
            .decode_frame(&hardware_pwm_frame(13, 1_000, 0))
            .unwrap();
        let Command::Hardware(HardwareCommand::Pwm {
            action: PwmAction::Apply { state },
            ..
        }) = decoded
        else {
            panic!("wrong command");
        };
        assert_eq!(state.config.duty_cycle_ns(), 0);
        assert!(state.enabled);
    }

    #[test]
    fn malformed_and_unsupported_frames_fail_before_dispatch() {
        assert_eq!(
            PigpiodFrontend.decode_frame(&[0; 12]),
            Err(PigpiodDecodeError::TruncatedHeader { actual: 12 })
        );

        let mut unsupported = hardware_pwm_frame(12, 1_000, 250_000);
        unsupported[0..4].copy_from_slice(&5_u32.to_le_bytes());
        assert_eq!(
            PigpiodFrontend.decode_frame(&unsupported),
            Err(PigpiodDecodeError::UnsupportedCommand(5))
        );

        let mut wrong_extension = hardware_pwm_frame(12, 1_000, 250_000);
        wrong_extension[12..16].copy_from_slice(&8_u32.to_le_bytes());
        assert_eq!(
            PigpiodFrontend.decode_frame(&wrong_extension),
            Err(PigpiodDecodeError::InvalidExtensionLength {
                expected: 4,
                actual: 8,
            })
        );
    }

    #[test]
    fn pigpio_limits_are_enforced_before_hardware_dispatch() {
        assert_eq!(
            PigpiodFrontend.decode_frame(&hardware_pwm_frame(17, 1_000, 250_000)),
            Err(PigpiodDecodeError::UnsupportedHardwarePwmGpio(17))
        );
        assert_eq!(
            PigpiodFrontend.decode_frame(&hardware_pwm_frame(
                12,
                PI4_HARDWARE_PWM_MAX_HZ + 1,
                250_000,
            )),
            Err(PigpiodDecodeError::InvalidFrequency(
                PI4_HARDWARE_PWM_MAX_HZ + 1
            ))
        );
        assert_eq!(
            PigpiodFrontend.decode_frame(&hardware_pwm_frame(
                12,
                1_000,
                HARDWARE_PWM_DUTY_SCALE + 1,
            )),
            Err(PigpiodDecodeError::InvalidDuty(HARDWARE_PWM_DUTY_SCALE + 1))
        );
    }

    #[test]
    fn result_response_echoes_request_header_and_signed_status() {
        let frame = hardware_pwm_frame(12, 1_000, 250_000);
        let response = PigpiodFrontend
            .encode_result(&frame, PI_NOT_HPWM_GPIO)
            .unwrap();

        assert_eq!(&response[0..4], &PI_CMD_HP.to_le_bytes());
        assert_eq!(&response[4..8], &12_u32.to_le_bytes());
        assert_eq!(&response[8..12], &1_000_u32.to_le_bytes());
        assert_eq!(
            i32::from_le_bytes(response[12..16].try_into().unwrap()),
            -95
        );
    }

    #[test]
    fn validation_errors_map_to_official_pigpio_result_codes() {
        assert_eq!(
            PigpiodDecodeError::InvalidGpio(54).pigpio_result_code(),
            Some(PI_BAD_GPIO)
        );
        assert_eq!(
            PigpiodDecodeError::UnsupportedHardwarePwmGpio(17).pigpio_result_code(),
            Some(PI_NOT_HPWM_GPIO)
        );
        assert_eq!(
            PigpiodDecodeError::InvalidFrequency(PI4_HARDWARE_PWM_MAX_HZ + 1).pigpio_result_code(),
            Some(PI_BAD_HPWM_FREQ)
        );
        assert_eq!(
            PigpiodDecodeError::InvalidDuty(HARDWARE_PWM_DUTY_SCALE + 1).pigpio_result_code(),
            Some(PI_BAD_HPWM_DUTY)
        );
        assert_eq!(
            PigpiodDecodeError::UnsupportedCommand(5).pigpio_result_code(),
            None
        );
    }

    #[test]
    fn unsupported_and_malformed_transport_errors_are_explicit() {
        assert_eq!(PI_UNKNOWN_COMMAND, -88);
        assert_eq!(PI_BAD_PARAM, -81);
    }

    #[test]
    fn internal_dispatch_results_are_conservative() {
        assert_eq!(response_result_code(&Response::ok(), PI_CMD_MODES), 0);
        assert_eq!(
            response_result_code(&Response::value(false), PI_CMD_READ),
            0
        );
        assert_eq!(response_result_code(&Response::value(true), PI_CMD_READ), 1);
        assert_eq!(
            response_result_code(&Response::value(true), PI_CMD_WRITE),
            0
        );
        assert_eq!(response_result_code(&Response::number(7), PI_CMD_MODEG), 7);
        assert_eq!(
            response_result_code(&Response::number(0x1234_5678), PI_CMD_TICK),
            0x1234_5678
        );
        assert_eq!(
            response_result_code(&Response::number(0x00a0_3111), PI_CMD_HWVER),
            0x00a0_3111
        );
        assert_eq!(
            response_result_code(&Response::locked_by("another-client"), PI_CMD_HP),
            PI_HPWM_ILLEGAL
        );
        assert_eq!(
            response_result_code(&Response::locked_by("another-client"), PI_CMD_WRITE),
            PI_INIT_FAILED
        );
        assert_eq!(
            response_result_code(&Response::hw_error("backend failure"), PI_CMD_WRITE),
            PI_INIT_FAILED
        );
        assert_eq!(
            response_result_code(
                &Response::hw_error("notification:no_handle"),
                PI_CMD_NOIB
            ),
            PI_NO_HANDLE
        );
        assert_eq!(
            response_result_code(
                &Response::hw_error("notification:bad_handle"),
                PI_CMD_NB
            ),
            PI_BAD_HANDLE
        );
    }
}
