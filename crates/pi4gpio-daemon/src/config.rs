//! Local daemon configuration.
//!
//! The native transport is a Unix-domain socket. The optional pigpiod
//! compatibility listener is fail-closed and loopback-only so remote access
//! requires an explicit SSH port forward.

const DEFAULT_SOCKET_PATH: &str = "/run/pi4gpio/pi4gpio.sock";
const SOCKET_PATH_ENV: &str = "PI4GPIO_SOCKET_PATH";
const PIGPIOD_COMPAT_ENABLED_ENV: &str = "PI4GPIO_PIGPIOD_COMPAT_ENABLED";
pub const PIGPIOD_COMPAT_PORT: u16 = 8888;

pub struct Config {
    pub socket_path: String,
    pub pigpiod_compat_enabled: bool,
}

impl Config {
    pub fn load() -> Self {
        let socket_path =
            std::env::var(SOCKET_PATH_ENV).unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_string());
        let pigpiod_compat_enabled = std::env::var(PIGPIOD_COMPAT_ENABLED_ENV)
            .ok()
            .as_deref()
            .is_some_and(parse_enabled);
        Self {
            socket_path,
            pigpiod_compat_enabled,
        }
    }
}

fn parse_enabled(value: &str) -> bool {
    matches!(value.trim().to_ascii_lowercase().as_str(), "1" | "true")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatibility_listener_is_only_enabled_by_explicit_values() {
        assert!(parse_enabled("1"));
        assert!(parse_enabled("TRUE"));
        assert!(!parse_enabled("yes"));
        assert!(!parse_enabled("enabled"));
        assert!(!parse_enabled(""));
    }

    #[test]
    fn compatibility_port_matches_pigpiod_default() {
        assert_eq!(PIGPIOD_COMPAT_PORT, 8888);
    }
}
