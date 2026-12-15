//! Hardware PWM backend contracts and a Linux PWM sysfs implementation.
//!
//! The sysfs backend intentionally requires channels to be exported by an
//! explicit deployment step. It never changes boot overlays or exports a
//! global PWM channel implicitly.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const DUTY_SCALE_PPM: u32 = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PwmRoute {
    pub gpio: u32,
    pub channel: u32,
}

impl PwmRoute {
    pub fn for_pi4_gpio(gpio: u32) -> Result<Self, PwmError> {
        let channel = match gpio {
            12 | 18 => 0,
            13 | 19 => 1,
            _ => return Err(PwmError::UnsupportedPi4Gpio(gpio)),
        };
        Ok(Self { gpio, channel })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PwmPolarity {
    Normal,
    Inversed,
}

impl PwmPolarity {
    fn as_sysfs(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Inversed => "inversed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PwmConfig {
    period_ns: u64,
    duty_cycle_ns: u64,
    polarity: PwmPolarity,
}

impl PwmConfig {
    pub fn new(
        period_ns: u64,
        duty_cycle_ns: u64,
        polarity: PwmPolarity,
    ) -> Result<Self, PwmError> {
        if period_ns == 0 {
            return Err(PwmError::ZeroPeriod);
        }
        if duty_cycle_ns > period_ns {
            return Err(PwmError::DutyExceedsPeriod {
                duty_cycle_ns,
                period_ns,
            });
        }
        Ok(Self {
            period_ns,
            duty_cycle_ns,
            polarity,
        })
    }

    pub fn from_frequency_duty_ppm(
        frequency_hz: u64,
        duty_ppm: u32,
        polarity: PwmPolarity,
    ) -> Result<Self, PwmError> {
        if frequency_hz == 0 || frequency_hz > 1_000_000_000 {
            return Err(PwmError::InvalidFrequency(frequency_hz));
        }
        if duty_ppm > DUTY_SCALE_PPM {
            return Err(PwmError::InvalidDutyPpm(duty_ppm));
        }
        let period_ns = 1_000_000_000 / frequency_hz;
        let duty_cycle_ns =
            ((period_ns as u128 * duty_ppm as u128) / DUTY_SCALE_PPM as u128) as u64;
        Self::new(period_ns, duty_cycle_ns, polarity)
    }

    pub fn period_ns(self) -> u64 {
        self.period_ns
    }

    pub fn duty_cycle_ns(self) -> u64 {
        self.duty_cycle_ns
    }

    pub fn polarity(self) -> PwmPolarity {
        self.polarity
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PwmState {
    pub config: PwmConfig,
    pub enabled: bool,
}

pub trait PwmBackend {
    fn apply(&mut self, route: PwmRoute, state: PwmState) -> Result<(), PwmError>;
    fn disable(&mut self, route: PwmRoute) -> Result<(), PwmError>;
}

#[derive(Debug, Error)]
pub enum PwmError {
    #[error("GPIO {0} does not provide Raspberry Pi 4 hardware PWM")]
    UnsupportedPi4Gpio(u32),
    #[error("PWM period must be greater than zero")]
    ZeroPeriod,
    #[error("PWM duty cycle {duty_cycle_ns} ns exceeds period {period_ns} ns")]
    DutyExceedsPeriod { duty_cycle_ns: u64, period_ns: u64 },
    #[error("PWM frequency must be in 1..=1000000000 Hz, got {0}")]
    InvalidFrequency(u64),
    #[error("PWM duty must be in 0..={DUTY_SCALE_PPM} ppm, got {0}")]
    InvalidDutyPpm(u32),
    #[error("PWM channel {channel} is outside pwmchip{chip} range 0..{npwm}")]
    ChannelOutOfRange { chip: u32, channel: u32, npwm: u32 },
    #[error("PWM channel is not exported: {0}")]
    ChannelNotExported(PathBuf),
    #[error("failed to {operation} {path}: {source}")]
    Io {
        operation: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("invalid integer in {path}: {value}")]
    InvalidInteger { path: PathBuf, value: String },
}

#[derive(Debug)]
pub struct LinuxSysfsPwmBackend {
    root: PathBuf,
    chip: u32,
}

impl LinuxSysfsPwmBackend {
    pub fn new(chip: u32) -> Self {
        Self::with_root("/sys/class/pwm", chip)
    }

    pub fn with_root(root: impl Into<PathBuf>, chip: u32) -> Self {
        Self {
            root: root.into(),
            chip,
        }
    }

    fn chip_path(&self) -> PathBuf {
        self.root.join(format!("pwmchip{}", self.chip))
    }

    fn channel_path(&self, route: PwmRoute) -> Result<PathBuf, PwmError> {
        let chip_path = self.chip_path();
        let npwm_path = chip_path.join("npwm");
        let value = read_trimmed(&npwm_path)?;
        let npwm = value.parse::<u32>().map_err(|_| PwmError::InvalidInteger {
            path: npwm_path,
            value,
        })?;
        if route.channel >= npwm {
            return Err(PwmError::ChannelOutOfRange {
                chip: self.chip,
                channel: route.channel,
                npwm,
            });
        }
        let channel_path = chip_path.join(format!("pwm{}", route.channel));
        if !channel_path.is_dir() {
            return Err(PwmError::ChannelNotExported(channel_path));
        }
        Ok(channel_path)
    }

    fn write_attribute(
        &self,
        channel_path: &Path,
        attribute: &'static str,
        value: &str,
    ) -> Result<(), PwmError> {
        let path = channel_path.join(attribute);
        let mut file = OpenOptions::new()
            .write(true)
            .open(&path)
            .map_err(|source| PwmError::Io {
                operation: "open",
                path: path.clone(),
                source,
            })?;
        file.write_all(value.as_bytes())
            .map_err(|source| PwmError::Io {
                operation: "write",
                path,
                source,
            })
    }
}

impl PwmBackend for LinuxSysfsPwmBackend {
    fn apply(&mut self, route: PwmRoute, state: PwmState) -> Result<(), PwmError> {
        let channel = self.channel_path(route)?;

        // Disable and clear duty first so reducing the period cannot violate
        // the kernel's duty <= period invariant partway through the update.
        self.write_attribute(&channel, "enable", "0")?;
        self.write_attribute(&channel, "duty_cycle", "0")?;
        self.write_attribute(&channel, "polarity", state.config.polarity().as_sysfs())?;
        self.write_attribute(&channel, "period", &state.config.period_ns().to_string())?;
        self.write_attribute(
            &channel,
            "duty_cycle",
            &state.config.duty_cycle_ns().to_string(),
        )?;
        if state.enabled {
            self.write_attribute(&channel, "enable", "1")?;
        }
        Ok(())
    }

    fn disable(&mut self, route: PwmRoute) -> Result<(), PwmError> {
        let channel = self.channel_path(route)?;
        self.write_attribute(&channel, "enable", "0")
    }
}

fn read_trimmed(path: &Path) -> Result<String, PwmError> {
    fs::read_to_string(path)
        .map(|value| value.trim().to_string())
        .map_err(|source| PwmError::Io {
            operation: "read",
            path: path.to_path_buf(),
            source,
        })
}

#[derive(Debug, Default)]
pub struct FakePwmBackend {
    states: HashMap<PwmRoute, PwmState>,
}

impl FakePwmBackend {
    pub fn state(&self, route: PwmRoute) -> Option<PwmState> {
        self.states.get(&route).copied()
    }
}

impl PwmBackend for FakePwmBackend {
    fn apply(&mut self, route: PwmRoute, state: PwmState) -> Result<(), PwmError> {
        self.states.insert(route, state);
        Ok(())
    }

    fn disable(&mut self, route: PwmRoute) -> Result<(), PwmError> {
        if let Some(state) = self.states.get_mut(&route) {
            state.enabled = false;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn state(enabled: bool) -> PwmState {
        PwmState {
            config: PwmConfig::from_frequency_duty_ppm(1_000, 250_000, PwmPolarity::Normal)
                .unwrap(),
            enabled,
        }
    }

    fn temporary_root() -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        std::env::temp_dir().join(format!("pi4gpio-pwm-{}-{unique}", std::process::id()))
    }

    fn create_sysfs_fixture(root: &Path) -> PathBuf {
        let chip = root.join("pwmchip7");
        let channel = chip.join("pwm0");
        fs::create_dir_all(&channel).unwrap();
        fs::write(chip.join("npwm"), "2\n").unwrap();
        for attribute in ["period", "duty_cycle", "polarity", "enable"] {
            fs::write(channel.join(attribute), "").unwrap();
        }
        channel
    }

    #[test]
    fn pi4_routes_share_two_hardware_channels() {
        assert_eq!(PwmRoute::for_pi4_gpio(12).unwrap().channel, 0);
        assert_eq!(PwmRoute::for_pi4_gpio(18).unwrap().channel, 0);
        assert_eq!(PwmRoute::for_pi4_gpio(13).unwrap().channel, 1);
        assert_eq!(PwmRoute::for_pi4_gpio(19).unwrap().channel, 1);
        assert!(matches!(
            PwmRoute::for_pi4_gpio(17),
            Err(PwmError::UnsupportedPi4Gpio(17))
        ));
    }

    #[test]
    fn frequency_and_duty_are_validated_before_backend_access() {
        let config =
            PwmConfig::from_frequency_duty_ppm(1_000, 250_000, PwmPolarity::Normal).unwrap();
        assert_eq!(config.period_ns(), 1_000_000);
        assert_eq!(config.duty_cycle_ns(), 250_000);
        assert!(matches!(
            PwmConfig::from_frequency_duty_ppm(0, 1, PwmPolarity::Normal),
            Err(PwmError::InvalidFrequency(0))
        ));
        assert!(matches!(
            PwmConfig::from_frequency_duty_ppm(1, DUTY_SCALE_PPM + 1, PwmPolarity::Normal),
            Err(PwmError::InvalidDutyPpm(_))
        ));
    }

    // 周波数の入力境界を検証する。
    #[test]
    fn pwm_frequency_boundaries() {
        let min = PwmConfig::from_frequency_duty_ppm(1, 500_000, PwmPolarity::Normal).unwrap();

        assert_eq!(min.period_ns(), 1_000_000_000);

        let max = PwmConfig::from_frequency_duty_ppm(1_000_000_000, 500_000, PwmPolarity::Normal)
            .unwrap();

        assert_eq!(max.period_ns(), 1);

        for frequency in [0, 1_000_000_001, u64::MAX] {
            assert!(matches!(
                PwmConfig::from_frequency_duty_ppm(
                    frequency,
                    500_000,
                    PwmPolarity::Normal,
                ),
                Err(PwmError::InvalidFrequency(value))
                    if value == frequency
            ));
        }
    }

    // デューティ比の入力境界を検証する。
    #[test]
    fn pwm_duty_boundaries() {
        for duty in [0, 1, 999_999, 1_000_000] {
            let config =
                PwmConfig::from_frequency_duty_ppm(1_000, duty, PwmPolarity::Normal).unwrap();

            assert_eq!(config.duty_cycle_ns(), u64::from(duty));
        }

        for duty in [1_000_001, u32::MAX] {
            assert!(matches!(
                PwmConfig::from_frequency_duty_ppm(
                    1_000,
                    duty,
                    PwmPolarity::Normal,
                ),
                Err(PwmError::InvalidDutyPpm(value))
                    if value == duty
            ));
        }
    }

    // 不正な周期・デューティ時間を拒否する。
    #[test]
    fn pwm_period_and_duty_validation() {
        assert!(matches!(
            PwmConfig::new(0, 0, PwmPolarity::Normal),
            Err(PwmError::ZeroPeriod)
        ));

        assert!(matches!(
            PwmConfig::new(100, 101, PwmPolarity::Normal),
            Err(PwmError::DutyExceedsPeriod {
                duty_cycle_ns: 101,
                period_ns: 100,
            })
        ));

        assert!(PwmConfig::new(100, 100, PwmPolarity::Normal,).is_ok());
    }

    // 整数除算による丸めと極性の保持を検証する。
    #[test]
    fn pwm_rounding_and_polarity() {
        let config = PwmConfig::from_frequency_duty_ppm(3, 500_000, PwmPolarity::Inversed).unwrap();

        assert_eq!(config.period_ns(), 333_333_333);
        assert_eq!(config.duty_cycle_ns(), 166_666_666);
        assert_eq!(config.polarity(), PwmPolarity::Inversed);
    }

    // PWM設定途中で属性へのアクセスに失敗した場合、
    // 後続の設定処理が中断されることを検証する。
    #[test]
    fn sysfs_backend_stops_apply_on_missing_attribute() {
        let attributes = ["enable", "duty_cycle", "polarity", "period"];

        let cases = [
            ("enable", [None, Some("7"), Some("normal"), Some("2000000")]),
            (
                "duty_cycle",
                [Some("0"), None, Some("normal"), Some("2000000")],
            ),
            ("polarity", [Some("0"), Some("0"), None, Some("2000000")]),
            ("period", [Some("0"), Some("0"), Some("inversed"), None]),
        ];

        for (missing, expected) in cases {
            let root = temporary_root();
            let channel = create_sysfs_fixture(&root);

            // 設定変更前の状態を模擬する。
            fs::write(channel.join("enable"), "1").unwrap();
            fs::write(channel.join("duty_cycle"), "7").unwrap();
            fs::write(channel.join("polarity"), "normal").unwrap();
            fs::write(channel.join("period"), "2000000").unwrap();

            let missing_path = channel.join(missing);
            fs::remove_file(&missing_path).unwrap();

            let route = PwmRoute::for_pi4_gpio(12).unwrap();
            let mut backend = LinuxSysfsPwmBackend::with_root(&root, 7);

            let pwm_state = PwmState {
                config: PwmConfig::from_frequency_duty_ppm(1_000, 250_000, PwmPolarity::Inversed)
                    .unwrap(),
                enabled: true,
            };

            assert!(matches!(
                backend.apply(route, pwm_state),
                Err(PwmError::Io {
                    operation: "open",
                    path,
                    ..
                }) if path == missing_path
            ));

            // 障害発生箇所以降の属性が変更されていないことを確認する。
            for (attribute, expected_value) in attributes.iter().copied().zip(expected) {
                let path = channel.join(attribute);

                match expected_value {
                    Some(value) => {
                        assert_eq!(
                            fs::read_to_string(&path).unwrap(),
                            value,
                            "missing={missing}, attribute={attribute}"
                        );
                    }
                    None => {
                        assert!(!path.exists());
                    }
                }
            }

            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn fake_backend_tracks_apply_and_safe_disable() {
        let route = PwmRoute::for_pi4_gpio(12).unwrap();
        let mut backend = FakePwmBackend::default();
        backend.apply(route, state(true)).unwrap();
        assert_eq!(backend.state(route), Some(state(true)));
        backend.disable(route).unwrap();
        assert_eq!(backend.state(route), Some(state(false)));
    }

    #[test]
    fn sysfs_backend_requires_preexported_channel_and_applies_safe_sequence() {
        let root = temporary_root();
        let channel = create_sysfs_fixture(&root);
        let route = PwmRoute::for_pi4_gpio(12).unwrap();
        let mut backend = LinuxSysfsPwmBackend::with_root(&root, 7);

        backend.apply(route, state(true)).unwrap();
        assert_eq!(
            fs::read_to_string(channel.join("period")).unwrap(),
            "1000000"
        );
        assert_eq!(
            fs::read_to_string(channel.join("duty_cycle")).unwrap(),
            "250000"
        );
        assert_eq!(
            fs::read_to_string(channel.join("polarity")).unwrap(),
            "normal"
        );
        assert_eq!(fs::read_to_string(channel.join("enable")).unwrap(), "1");
        backend.disable(route).unwrap();
        assert_eq!(fs::read_to_string(channel.join("enable")).unwrap(), "0");

        fs::remove_dir_all(root).unwrap();
    }

    // 反転極性がsysfsへ正しく反映されることを検証する。
    #[test]
    fn sysfs_backend_applies_inversed_polarity() {
        let root = temporary_root();
        let channel = create_sysfs_fixture(&root);
        let route = PwmRoute::for_pi4_gpio(12).unwrap();
        let mut backend = LinuxSysfsPwmBackend::with_root(&root, 7);

        let pwm_state = PwmState {
            config: PwmConfig::from_frequency_duty_ppm(1_000, 250_000, PwmPolarity::Inversed)
                .unwrap(),
            enabled: true,
        };

        backend.apply(route, pwm_state).unwrap();

        assert_eq!(
            fs::read_to_string(channel.join("polarity")).unwrap(),
            "inversed"
        );
        assert_eq!(
            fs::read_to_string(channel.join("period")).unwrap(),
            "1000000"
        );
        assert_eq!(
            fs::read_to_string(channel.join("duty_cycle")).unwrap(),
            "250000"
        );
        assert_eq!(fs::read_to_string(channel.join("enable")).unwrap(), "1");

        fs::remove_dir_all(root).unwrap();
    }

    // 無効状態の適用と再有効化を検証する。
    #[test]
    fn sysfs_backend_applies_disabled_state_and_reenables() {
        let root = temporary_root();
        let channel = create_sysfs_fixture(&root);
        let route = PwmRoute::for_pi4_gpio(12).unwrap();
        let mut backend = LinuxSysfsPwmBackend::with_root(&root, 7);

        backend.apply(route, state(true)).unwrap();
        backend.apply(route, state(false)).unwrap();

        assert_eq!(fs::read_to_string(channel.join("enable")).unwrap(), "0");
        assert_eq!(
            fs::read_to_string(channel.join("period")).unwrap(),
            "1000000"
        );
        assert_eq!(
            fs::read_to_string(channel.join("duty_cycle")).unwrap(),
            "250000"
        );
        assert_eq!(
            fs::read_to_string(channel.join("polarity")).unwrap(),
            "normal"
        );

        backend.apply(route, state(true)).unwrap();

        assert_eq!(fs::read_to_string(channel.join("enable")).unwrap(), "1");

        fs::remove_dir_all(root).unwrap();
    }

    // 通常極性から反転極性への変更を検証する。
    #[test]
    fn sysfs_backend_changes_normal_to_inversed_polarity() {
        let root = temporary_root();
        let channel = create_sysfs_fixture(&root);
        let route = PwmRoute::for_pi4_gpio(12).unwrap();
        let mut backend = LinuxSysfsPwmBackend::with_root(&root, 7);

        backend.apply(route, state(true)).unwrap();

        assert_eq!(
            fs::read_to_string(channel.join("polarity")).unwrap(),
            "normal"
        );

        let inversed_state = PwmState {
            config: PwmConfig::from_frequency_duty_ppm(1_000, 250_000, PwmPolarity::Inversed)
                .unwrap(),
            enabled: true,
        };

        backend.apply(route, inversed_state).unwrap();

        assert_eq!(
            fs::read_to_string(channel.join("polarity")).unwrap(),
            "inversed"
        );
        assert_eq!(fs::read_to_string(channel.join("enable")).unwrap(), "1");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sysfs_backend_rejects_unexported_channel_without_writing() {
        let root = temporary_root();
        let chip = root.join("pwmchip7");
        fs::create_dir_all(&chip).unwrap();
        fs::write(chip.join("npwm"), "2\n").unwrap();
        let route = PwmRoute::for_pi4_gpio(12).unwrap();
        let mut backend = LinuxSysfsPwmBackend::with_root(&root, 7);

        assert!(matches!(
            backend.apply(route, state(true)),
            Err(PwmError::ChannelNotExported(_))
        ));

        fs::remove_dir_all(root).unwrap();
    }

    // Reject malformed channel counts before writing PWM attributes.
    #[test]
    fn sysfs_backend_rejects_invalid_npwm() {
        let root = temporary_root();
        let channel = create_sysfs_fixture(&root);
        let npwm = root.join("pwmchip7").join("npwm");

        fs::write(&npwm, "invalid\n").unwrap();

        let route = PwmRoute::for_pi4_gpio(12).unwrap();
        let mut backend = LinuxSysfsPwmBackend::with_root(&root, 7);

        assert!(matches!(
            backend.apply(route, state(true)),
            Err(PwmError::InvalidInteger { path, value })
                if path == npwm && value == "invalid"
        ));

        for attribute in ["enable", "duty_cycle", "period", "polarity"] {
            assert_eq!(fs::read_to_string(channel.join(attribute)).unwrap(), "");
        }

        fs::remove_dir_all(root).unwrap();
    }

    // Reject missing channel count attributes.
    #[test]
    fn sysfs_backend_rejects_missing_npwm() {
        let root = temporary_root();
        let channel = create_sysfs_fixture(&root);
        let npwm = root.join("pwmchip7").join("npwm");

        fs::remove_file(&npwm).unwrap();

        let route = PwmRoute::for_pi4_gpio(12).unwrap();
        let mut backend = LinuxSysfsPwmBackend::with_root(&root, 7);

        assert!(matches!(
            backend.apply(route, state(true)),
            Err(PwmError::Io {
                operation: "read",
                path,
                ..
            }) if path == npwm
        ));

        for attribute in ["enable", "duty_cycle", "period", "polarity"] {
            assert_eq!(fs::read_to_string(channel.join(attribute)).unwrap(), "");
        }

        fs::remove_dir_all(root).unwrap();
    }

    // Reject channels outside the hardware channel range.
    #[test]
    fn sysfs_backend_rejects_out_of_range_channel() {
        let root = temporary_root();
        let channel = create_sysfs_fixture(&root);

        let route = PwmRoute {
            gpio: 12,
            channel: 2,
        };

        let mut backend = LinuxSysfsPwmBackend::with_root(&root, 7);

        assert!(matches!(
            backend.apply(route, state(true)),
            Err(PwmError::ChannelOutOfRange {
                chip: 7,
                channel: 2,
                npwm: 2,
            })
        ));

        for attribute in ["enable", "duty_cycle", "period", "polarity"] {
            assert_eq!(fs::read_to_string(channel.join(attribute)).unwrap(), "");
        }

        fs::remove_dir_all(root).unwrap();
    }
}
