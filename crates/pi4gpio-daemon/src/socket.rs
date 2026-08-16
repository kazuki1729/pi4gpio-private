//! Local Unix-domain socket server.

use crate::client::ClientId;
use crate::command::{
    Command, CommandFrontend, EdgeEvent, GpioAction, HardwareCommand, I2cAction, NativeFrontend,
    NotificationAction, Pull, PwmAction, QueryAction, SpiAction, UartAction,
};
use crate::config::Config;
use crate::lock::{BusId, LockTable, ResourceLease};
use crate::notification::{NotificationError, NotificationHub};
use crate::protocol::{EdgeEventWire, Response};
use crate::pwm::{PwmHandle, PwmManager, PwmManagerError};
use pi4gpio_hw::gpio::{GpioChip, Level, PullMode};
use pi4gpio_hw::gpio_watch::{monotonic_now_ns, EdgeWatcher};
use pi4gpio_hw::i2c::I2cBus;
use pi4gpio_hw::pwm::{LinuxSysfsPwmBackend, PwmRoute};
use pi4gpio_hw::spi::SpiDevice;
use pi4gpio_hw::uart::UartPort;
use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::UnixStream as StdUnixStream;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, UnixListener, UnixStream};
use tokio::signal::unix::{signal, SignalKind};

const GPIOCHIP_PATH: &str = "/dev/gpiochip0";

type I2cBuses = HashMap<u8, I2cBus>;
type SpiDevices = HashMap<(u8, u8), SpiDevice>;
type UartPorts = HashMap<u8, UartPort>;

struct PeripheralHandles<I, S, U> {
    i2c: Mutex<HashMap<u8, I>>,
    spi: Mutex<HashMap<(u8, u8), S>>,
    uart: Mutex<HashMap<u8, U>>,
}

impl<I, S, U> Default for PeripheralHandles<I, S, U> {
    fn default() -> Self {
        Self {
            i2c: Mutex::new(HashMap::new()),
            spi: Mutex::new(HashMap::new()),
            uart: Mutex::new(HashMap::new()),
        }
    }
}

impl<I, S, U> PeripheralHandles<I, S, U> {
    fn close(&self, bus: BusId) -> bool {
        match bus {
            BusId::Gpio(_) | BusId::Pwm { .. } => false,
            BusId::I2c(bus) => self
                .i2c
                .lock()
                .expect("i2c mutex poisoned")
                .remove(&bus)
                .is_some(),
            BusId::Spi(bus, chip_select) => self
                .spi
                .lock()
                .expect("spi mutex poisoned")
                .remove(&(bus, chip_select))
                .is_some(),
            BusId::Uart(port) => self
                .uart
                .lock()
                .expect("uart mutex poisoned")
                .remove(&port)
                .is_some(),
        }
    }
}

pub(crate) struct Peripherals {
    locks: LockTable,
    gpio: Mutex<GpioChip>,
    pwm: PwmManager<LinuxSysfsPwmBackend>,
    handles: PeripheralHandles<I2cBus, SpiDevice, UartPort>,
    pub(crate) notifications: NotificationHub,
}

fn remove_stale_socket(path: &Path) -> io::Result<()> {
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err),
    };
    if !metadata.file_type().is_socket() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("refusing to replace non-socket path: {}", path.display()),
        ));
    }

    match StdUnixStream::connect(path) {
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AddrInUse,
            format!("another pi4gpiod is listening on {}", path.display()),
        )),
        Err(err) if err.kind() == io::ErrorKind::ConnectionRefused => std::fs::remove_file(path),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

pub async fn serve(config: &Config) -> io::Result<()> {
    let socket_path = Path::new(&config.socket_path);
    if let Some(parent) = socket_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    remove_stale_socket(socket_path)?;

    let listener = UnixListener::bind(socket_path)?;
    println!("pi4gpiod: listening on {}", config.socket_path);

    let pigpiod_listener = if config.pigpiod_compat_enabled {
        let listener = TcpListener::bind((
            std::net::Ipv4Addr::LOCALHOST,
            crate::config::PIGPIOD_COMPAT_PORT,
        ))
        .await?;
        println!(
            "pi4gpiod: pigpiod compatibility listening on 127.0.0.1:{}",
            crate::config::PIGPIOD_COMPAT_PORT
        );
        Some(listener)
    } else {
        None
    };

    let peripherals = Arc::new(Peripherals {
        locks: LockTable::new(),
        gpio: Mutex::new(GpioChip::open().map_err(|e| io::Error::other(e.to_string()))?),
        pwm: PwmManager::new(LinuxSysfsPwmBackend::new(0)),
        handles: PeripheralHandles::default(),
        notifications: NotificationHub::default(),
    });
    let mut sigterm = signal(SignalKind::terminate())?;

    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let (stream, _addr) = accepted?;
                let peripherals = Arc::clone(&peripherals);
                tokio::spawn(async move {
                    if let Err(err) = handle_client(stream, peripherals).await {
                        eprintln!("pi4gpiod: client session ended with error: {err}");
                    }
                });
            }
            accepted = accept_pigpiod(&pigpiod_listener) => {
                let (stream, peer) = accepted?;
                let peripherals = Arc::clone(&peripherals);
                tokio::spawn(async move {
                    if let Err(err) =
                        crate::pigpiod::handle_client(stream, peer, peripherals).await
                    {
                        eprintln!("pi4gpiod: compatibility session ended with error: {err}");
                    }
                });
            }
            _ = sigterm.recv() => {
                println!("pi4gpiod: received SIGTERM, shutting down");
                break;
            }
            _ = tokio::signal::ctrl_c() => {
                println!("pi4gpiod: received SIGINT, shutting down");
                break;
            }
        }
    }

    let _ = std::fs::remove_file(&config.socket_path);
    Ok(())
}

async fn accept_pigpiod(
    listener: &Option<TcpListener>,
) -> io::Result<(tokio::net::TcpStream, std::net::SocketAddr)> {
    match listener {
        Some(listener) => listener.accept().await,
        None => std::future::pending().await,
    }
}

#[derive(Default)]
pub(crate) struct ClientResources {
    held_buses: HashMap<BusId, ResourceLease>,
    held_pwm: HashMap<BusId, PwmHandle>,
}

pub(crate) fn dispatch_for_client(
    command: &Command,
    client_id: &ClientId,
    peripherals: &Peripherals,
    resources: &mut ClientResources,
) -> Response {
    dispatch(
        command,
        client_id,
        peripherals,
        &mut resources.held_buses,
        &mut resources.held_pwm,
    )
}

pub(crate) fn cleanup_client_resources(peripherals: &Peripherals, resources: &mut ClientResources) {
    let pwm_resources: Vec<_> = resources.held_pwm.keys().copied().collect();
    for resource in pwm_resources {
        if let Err(error) = release_owned_pwm(
            &peripherals.locks,
            &peripherals.pwm,
            &mut resources.held_pwm,
            resource,
        ) {
            eprintln!("pi4gpiod: failed to disable PWM during disconnect cleanup: {error}");
        }
    }

    let buses: Vec<_> = resources.held_buses.keys().copied().collect();
    for bus in buses {
        release_owned_bus(
            &peripherals.locks,
            &peripherals.handles,
            &mut resources.held_buses,
            bus,
        );
    }
}

async fn handle_client(stream: UnixStream, peripherals: Arc<Peripherals>) -> io::Result<()> {
    let client_id = ClientId::from_unix_stream(&stream)?;
    println!("pi4gpiod: client connected ({client_id:?})");

    let (reader, writer) = stream.into_split();
    let mut resources = ClientResources::default();

    let result = process_requests(
        reader,
        writer,
        &client_id,
        &peripherals,
        &mut resources.held_buses,
        &mut resources.held_pwm,
    )
    .await;

    cleanup_client_resources(&peripherals, &mut resources);
    println!("pi4gpiod: client disconnected ({client_id:?})");
    result
}

async fn process_requests(
    reader: tokio::net::unix::OwnedReadHalf,
    mut writer: tokio::net::unix::OwnedWriteHalf,
    client_id: &ClientId,
    peripherals: &Arc<Peripherals>,
    held_buses: &mut HashMap<BusId, ResourceLease>,
    held_pwm: &mut HashMap<BusId, PwmHandle>,
) -> io::Result<()> {
    let mut lines = BufReader::new(reader).lines();

    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }

        let response = match NativeFrontend.decode(&line) {
            Ok(command) => {
                let peripherals = Arc::clone(peripherals);
                let client_id = client_id.clone();
                let mut held = std::mem::take(held_buses);
                let mut pwm = std::mem::take(held_pwm);
                let (response, held, pwm) = tokio::task::spawn_blocking(move || {
                    let response =
                        dispatch(&command, &client_id, &peripherals, &mut held, &mut pwm);
                    (response, held, pwm)
                })
                .await
                .expect("dispatch task panicked");
                *held_buses = held;
                *held_pwm = pwm;
                response
            }
            Err(err) => Response::malformed(&err.to_string()),
        };

        let mut payload =
            serde_json::to_vec(&response).expect("Response serialization cannot fail");
        payload.push(b'\n');
        writer.write_all(&payload).await?;
    }

    Ok(())
}

fn dispatch(
    command: &Command,
    client_id: &ClientId,
    peripherals: &Peripherals,
    held_buses: &mut HashMap<BusId, ResourceLease>,
    held_pwm: &mut HashMap<BusId, PwmHandle>,
) -> Response {
    if let Command::Hello {
        protocol_versions,
        requested_capabilities,
    } = command
    {
        return Response::hello(protocol_versions, requested_capabilities);
    }

    if let Command::Release { resource } = command {
        if matches!(resource, BusId::Pwm { .. }) {
            return match release_owned_pwm(
                &peripherals.locks,
                &peripherals.pwm,
                held_pwm,
                *resource,
            ) {
                Ok(_) => Response::ok(),
                Err(error) => pwm_error_response(error),
            };
        }
        release_owned_bus(
            &peripherals.locks,
            &peripherals.handles,
            held_buses,
            *resource,
        );
        return Response::ok();
    }

    if let Command::Query(action) = command {
        return match action {
            QueryAction::Tick => Response::number((monotonic_now_ns() / 1_000) as u32),
            QueryAction::HardwareRevision => Response::number(hardware_revision()),
        };
    }

    if let Command::Notification(action) = command {
        let result = match action {
            NotificationAction::OpenInBand => {
                return Response::hw_error("notification open requires the in-band transport")
            }
            NotificationAction::Begin { handle, bits } => {
                peripherals.notifications.begin(*handle, *bits)
            }
            NotificationAction::Pause { handle } => peripherals.notifications.pause(*handle),
            NotificationAction::Close { handle } => peripherals.notifications.close(*handle),
        };
        return match result {
            Ok(()) => Response::ok(),
            Err(NotificationError::NoHandle) => Response::hw_error("notification:no_handle"),
            Err(NotificationError::BadHandle(_)) => Response::hw_error("notification:bad_handle"),
        };
    }

    let Command::Hardware(hardware) = command else {
        unreachable!("hello and release commands returned before hardware dispatch")
    };

    if let HardwareCommand::Pwm { gpio, action } = hardware {
        return handle_pwm(
            *gpio,
            action,
            client_id,
            &peripherals.locks,
            &peripherals.pwm,
            held_pwm,
        );
    }
    let bus = hardware.resource();

    if let Entry::Vacant(entry) = held_buses.entry(bus) {
        match peripherals.locks.try_acquire(bus, client_id.clone()) {
            Ok(lease) => {
                entry.insert(lease);
            }
            Err(holder) => return Response::locked_by(&format!("{holder:?}")),
        }
    }

    match hardware {
        HardwareCommand::Gpio { pin, action } => handle_gpio(
            *pin,
            action,
            &peripherals.gpio,
            &peripherals.notifications,
        ),
        HardwareCommand::Pwm { .. } => unreachable!("PWM returned before generic dispatch"),
        HardwareCommand::I2c { bus, addr, action } => {
            handle_i2c(*bus, *addr, action, &peripherals.handles.i2c)
        }
        HardwareCommand::Spi {
            bus,
            chip_select,
            action,
        } => handle_spi(*bus, *chip_select, action, &peripherals.handles.spi),
        HardwareCommand::Uart {
            port,
            baud_rate,
            action,
        } => handle_uart(*port, *baud_rate, action, &peripherals.handles.uart),
    }
}

fn hardware_revision() -> u32 {
    fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|cpuinfo| parse_hardware_revision(&cpuinfo))
        .unwrap_or(0)
}

fn parse_hardware_revision(cpuinfo: &str) -> Option<u32> {
    cpuinfo.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        if key.trim() != "Revision" {
            return None;
        }
        let value = value.trim().strip_prefix("0x").unwrap_or(value.trim());
        u32::from_str_radix(value, 16).ok()
    })
}

fn handle_pwm(
    gpio: u32,
    action: &PwmAction,
    client_id: &ClientId,
    locks: &LockTable,
    manager: &PwmManager<LinuxSysfsPwmBackend>,
    held_pwm: &mut HashMap<BusId, PwmHandle>,
) -> Response {
    let route =
        PwmRoute::for_pi4_gpio(gpio).expect("PWM commands are validated before hardware dispatch");
    let resource = BusId::Pwm {
        chip: 0,
        channel: route.channel,
    };
    if let Entry::Vacant(entry) = held_pwm.entry(resource) {
        match manager.acquire(locks, gpio, client_id.clone()) {
            Ok(handle) => {
                entry.insert(handle);
            }
            Err(error) => return pwm_error_response(error),
        }
    }

    let handle = held_pwm
        .get(&resource)
        .expect("PWM handle was inserted before dispatch");
    if handle.route() != route {
        return pwm_error_response(PwmManagerError::RouteConflict {
            chip: 0,
            channel: route.channel,
            active_gpio: handle.route().gpio,
            requested_gpio: gpio,
        });
    }
    match action {
        PwmAction::Apply { state } => match manager.apply(locks, handle, *state) {
            Ok(()) => Response::ok(),
            Err(error) => pwm_error_response(error),
        },
    }
}

fn release_owned_pwm(
    locks: &LockTable,
    manager: &PwmManager<LinuxSysfsPwmBackend>,
    held_pwm: &mut HashMap<BusId, PwmHandle>,
    resource: BusId,
) -> Result<bool, PwmManagerError> {
    let Some(handle) = held_pwm.get(&resource).cloned() else {
        return Ok(false);
    };
    manager.release(locks, &handle)?;
    held_pwm.remove(&resource);
    Ok(true)
}

fn pwm_error_response(error: PwmManagerError) -> Response {
    match error {
        PwmManagerError::Locked(holder) => Response::locked_by(&format!("{holder:?}")),
        other => Response::hw_error(&other.to_string()),
    }
}

fn release_owned_bus<I, S, U>(
    locks: &LockTable,
    handles: &PeripheralHandles<I, S, U>,
    held_buses: &mut HashMap<BusId, ResourceLease>,
    bus: BusId,
) -> bool {
    let Some(lease) = held_buses.remove(&bus) else {
        return false;
    };
    debug_assert_eq!(lease.resource(), bus);
    locks.release_with(&lease, || {
        handles.close(bus);
    })
}

fn pull_mode(pull: Pull) -> PullMode {
    match pull {
        Pull::None => PullMode::None,
        Pull::Up => PullMode::Up,
        Pull::Down => PullMode::Down,
    }
}

fn edge_response(events: Vec<EdgeEvent>) -> Response {
    Response::edges(
        events
            .into_iter()
            .map(|event| EdgeEventWire {
                timestamp_ns: event.timestamp_ns,
                rising: event.rising,
            })
            .collect(),
    )
}

fn handle_gpio(
    pin: u32,
    action: &GpioAction,
    gpio: &Mutex<GpioChip>,
    notifications: &NotificationHub,
) -> Response {
    match action {
        GpioAction::SetMode { .. }
        | GpioAction::GetMode
        | GpioAction::SetPull { .. }
        | GpioAction::ReadLevel
        | GpioAction::Read { .. }
        | GpioAction::Write { .. } => {
            let mut chip = gpio.lock().expect("gpio mutex poisoned");
            match action {
                GpioAction::SetMode { mode } => chip.set_mode(pin, *mode).map(|()| Response::ok()),
                GpioAction::GetMode => chip.mode(pin).map(|mode| Response::number(mode as u32)),
                GpioAction::SetPull { pull } => chip
                    .set_pull_mode(pin, pull_mode(*pull))
                    .map(|()| Response::ok()),
                GpioAction::ReadLevel => chip
                    .read(pin)
                    .map(|level| Response::value(level == Level::High)),
                GpioAction::Read { pull } => chip
                    .claim_input(pin, pull_mode(*pull))
                    .and_then(|()| chip.read(pin))
                    .map(|level| Response::value(level == Level::High)),
                GpioAction::Write { value } => {
                    let level = if *value { Level::High } else { Level::Low };
                    notifications.publish_level(
                        (monotonic_now_ns() / 1_000) as u32,
                        chip.read_bank_1(),
                    );
                    chip.claim_output(pin)
                        .and_then(|()| chip.write(pin, level))
                        .map(|()| {
                            notifications.publish_level(
                                (monotonic_now_ns() / 1_000) as u32,
                                chip.read_bank_1(),
                            );
                            Response::value(*value)
                        })
                }
                _ => unreachable!(),
            }
            .unwrap_or_else(|err| Response::hw_error(&err.to_string()))
        }
        GpioAction::WatchEdges {
            pre_pulse_low_ms,
            max_events,
            timeout_ms,
            pull,
        } => handle_watch_edges(
            pin,
            *pre_pulse_low_ms,
            *max_events,
            *timeout_ms,
            *pull,
            gpio,
        ),
        GpioAction::WatchEdgesPolled {
            pre_pulse_low_ms,
            budget_ms,
            idle_timeout_us,
            glitch_filter_us,
            pull,
        } => handle_watch_edges_polled(
            pin,
            *pre_pulse_low_ms,
            *budget_ms,
            *idle_timeout_us,
            *glitch_filter_us,
            *pull,
            gpio,
        ),
    }
}

/// Capture timestamped GPIO edges through the kernel event interface.
fn handle_watch_edges(
    pin: u32,
    pre_pulse_low_ms: Option<u64>,
    max_events: usize,
    timeout_ms: u64,
    pull: Pull,
    gpio: &Mutex<GpioChip>,
) -> Response {
    if let Some(ms) = pre_pulse_low_ms {
        let mut chip = gpio.lock().expect("gpio mutex poisoned");
        let result = chip
            .claim_output(pin)
            .and_then(|()| chip.write(pin, Level::Low));
        drop(chip);
        if let Err(err) = result {
            return Response::hw_error(&err.to_string());
        }
        std::thread::sleep(Duration::from_millis(ms));
    }

    let watcher = EdgeWatcher::open(GPIOCHIP_PATH, pin, pull_mode(pull));
    match watcher.and_then(|mut w| w.wait_events(Duration::from_millis(timeout_ms), max_events)) {
        Ok(events) => edge_response(
            events
                .into_iter()
                .map(|e| EdgeEvent {
                    timestamp_ns: e.timestamp_ns,
                    rising: e.rising,
                })
                .collect(),
        ),
        Err(err) => Response::hw_error(&err.to_string()),
    }
}

fn handle_watch_edges_polled(
    pin: u32,
    pre_pulse_low_ms: Option<u64>,
    budget_ms: u64,
    idle_timeout_us: u64,
    glitch_filter_us: u64,
    pull: Pull,
    gpio: &Mutex<GpioChip>,
) -> Response {
    let mut chip = gpio.lock().expect("gpio mutex poisoned");

    if let Some(ms) = pre_pulse_low_ms {
        let result = chip
            .claim_output(pin)
            .and_then(|()| chip.write(pin, Level::Low));
        if let Err(err) = result {
            return Response::hw_error(&err.to_string());
        }
        drop(chip);
        std::thread::sleep(Duration::from_millis(ms));
        chip = gpio.lock().expect("gpio mutex poisoned");
    }

    if let Err(err) = chip.claim_input(pin, pull_mode(pull)) {
        return Response::hw_error(&err.to_string());
    }

    let deadline = Instant::now() + Duration::from_millis(budget_ms);
    let idle_timeout = Duration::from_micros(idle_timeout_us);
    let glitch_filter = Duration::from_micros(glitch_filter_us);
    let mut idle_deadline = Instant::now() + idle_timeout;
    let mut events: Vec<EdgeEvent> = Vec::new();
    let mut edge_filter = PolledEdgeFilter::new(glitch_filter);

    loop {
        let now = Instant::now();
        if now >= deadline || now >= idle_deadline {
            break;
        }
        let level = match chip.read(pin) {
            Ok(level) => level,
            Err(err) => return Response::hw_error(&err.to_string()),
        };
        if let Some(event) = edge_filter.observe(level, now, monotonic_now_ns()) {
            events.push(event);
            idle_deadline = Instant::now() + idle_timeout;
        }
    }

    edge_response(events)
}

struct PolledEdgeFilter {
    minimum_stable: Duration,
    accepted: Option<Level>,
    candidate: Option<(Level, Instant, u64)>,
}

impl PolledEdgeFilter {
    fn new(minimum_stable: Duration) -> Self {
        Self {
            minimum_stable,
            accepted: None,
            candidate: None,
        }
    }

    fn observe(&mut self, level: Level, now: Instant, timestamp_ns: u64) -> Option<EdgeEvent> {
        let Some(accepted) = self.accepted else {
            self.accepted = Some(level);
            return None;
        };
        if level == accepted {
            self.candidate = None;
            return None;
        }
        if self.minimum_stable.is_zero() {
            self.accepted = Some(level);
            return Some(EdgeEvent {
                timestamp_ns,
                rising: level == Level::High,
            });
        }

        match self.candidate {
            Some((candidate, since, edge_timestamp_ns)) if candidate == level => {
                if now.duration_since(since) >= self.minimum_stable {
                    self.accepted = Some(level);
                    self.candidate = None;
                    Some(EdgeEvent {
                        timestamp_ns: edge_timestamp_ns,
                        rising: level == Level::High,
                    })
                } else {
                    None
                }
            }
            _ => {
                self.candidate = Some((level, now, timestamp_ns));
                None
            }
        }
    }
}

fn handle_i2c(bus_num: u8, addr: u8, action: &I2cAction, i2c: &Mutex<I2cBuses>) -> Response {
    let mut buses = i2c.lock().expect("i2c mutex poisoned");
    let bus = match buses.entry(bus_num) {
        Entry::Occupied(entry) => entry.into_mut(),
        Entry::Vacant(entry) => match I2cBus::open(bus_num) {
            Ok(opened) => entry.insert(opened),
            Err(err) => return Response::hw_error(&err.to_string()),
        },
    };

    match action {
        I2cAction::Read { length } => {
            let mut buf = vec![0u8; *length];
            match bus.read(addr, &mut buf) {
                Ok(()) => Response::bytes(buf),
                Err(err) => Response::hw_error(&err.to_string()),
            }
        }
        I2cAction::Write { data } => match bus.write(addr, data) {
            Ok(()) => Response::ok(),
            Err(err) => Response::hw_error(&err.to_string()),
        },
        I2cAction::WriteRead { data, length } => {
            let mut buf = vec![0u8; *length];
            match bus.write_read(addr, data, &mut buf) {
                Ok(()) => Response::bytes(buf),
                Err(err) => Response::hw_error(&err.to_string()),
            }
        }
    }
}

fn handle_spi(
    bus_num: u8,
    chip_select: u8,
    action: &SpiAction,
    spi: &Mutex<SpiDevices>,
) -> Response {
    let mut devices = spi.lock().expect("spi mutex poisoned");
    let device = match devices.entry((bus_num, chip_select)) {
        Entry::Occupied(entry) => entry.into_mut(),
        Entry::Vacant(entry) => match SpiDevice::open(bus_num, chip_select) {
            Ok(opened) => entry.insert(opened),
            Err(err) => return Response::hw_error(&err.to_string()),
        },
    };

    match action {
        SpiAction::Transfer { data } => {
            let mut rx = vec![0u8; data.len()];
            match device.transfer(data, &mut rx) {
                Ok(()) => Response::bytes(rx),
                Err(err) => Response::hw_error(&err.to_string()),
            }
        }
    }
}

fn handle_uart(port: u8, baud_rate: u32, action: &UartAction, uart: &Mutex<UartPorts>) -> Response {
    let mut ports = uart.lock().expect("uart mutex poisoned");
    let device_path = format!("/dev/ttyS{port}");
    let opened = match ports.entry(port) {
        Entry::Occupied(entry) => entry.into_mut(),
        Entry::Vacant(entry) => match UartPort::open(&device_path, baud_rate) {
            Ok(opened) => entry.insert(opened),
            Err(err) => return Response::hw_error(&err.to_string()),
        },
    };

    match action {
        UartAction::Read { length } => {
            let mut buf = vec![0u8; *length];
            match opened.read(&mut buf) {
                Ok(n) => Response::bytes(buf[..n].to_vec()),
                Err(err) => Response::hw_error(&err.to_string()),
            }
        }
        UartAction::Write { data } => match opened.write(data) {
            Ok(_) => Response::ok(),
            Err(err) => Response::hw_error(&err.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener as StdUnixListener;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    struct DropProbe(Arc<AtomicUsize>);

    impl Drop for DropProbe {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn client(pid: u32, session_id: u64) -> ClientId {
        ClientId::Local {
            uid: 1000,
            pid,
            session_id,
        }
    }

    fn temporary_socket_path(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "pi4gpio-{label}-{}-{unique}.sock",
            std::process::id()
        ))
    }

    #[test]
    fn raspberry_pi_revision_is_parsed_as_hexadecimal() {
        let cpuinfo = "Processor\t: ARMv7 Processor rev 3\nRevision\t: a03111\n";
        assert_eq!(parse_hardware_revision(cpuinfo), Some(0x00a0_3111));
        assert_eq!(
            parse_hardware_revision("Revision: 0x100000e\n"),
            Some(0x0100_000e)
        );
        assert_eq!(parse_hardware_revision("vendor_id: GenuineIntel\n"), None);
        assert_eq!(parse_hardware_revision("Revision: invalid\n"), None);
    }

    #[test]
    fn second_daemon_cannot_unlink_active_socket() {
        let path = temporary_socket_path("active");
        let listener = StdUnixListener::bind(&path).expect("bind active socket");

        let err = remove_stale_socket(&path).expect_err("active socket must be preserved");
        assert_eq!(err.kind(), io::ErrorKind::AddrInUse);
        assert!(path.exists());

        drop(listener);
        std::fs::remove_file(path).expect("remove test socket");
    }

    #[test]
    fn stale_socket_is_removed_before_bind() {
        let path = temporary_socket_path("stale");
        let listener = StdUnixListener::bind(&path).expect("bind stale socket");
        drop(listener);

        remove_stale_socket(&path).expect("remove stale socket");
        assert!(!path.exists());
    }

    #[test]
    fn non_socket_path_is_never_replaced() {
        let path = temporary_socket_path("regular");
        std::fs::write(&path, b"keep").expect("write regular file");

        let err = remove_stale_socket(&path).expect_err("regular path must be preserved");
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&path).expect("read regular file"), b"keep");

        std::fs::remove_file(path).expect("remove regular file");
    }

    #[test]
    fn explicit_release_drops_handle_before_next_owner_acquires() {
        let locks = LockTable::new();
        let handles: PeripheralHandles<DropProbe, DropProbe, DropProbe> =
            PeripheralHandles::default();
        let drops = Arc::new(AtomicUsize::new(0));
        let owner = client(10, 1);
        let next = client(20, 2);
        let bus = BusId::I2c(1);
        let lease = locks.try_acquire(bus, owner).unwrap();
        let mut held = HashMap::from([(bus, lease)]);

        handles
            .i2c
            .lock()
            .unwrap()
            .insert(1, DropProbe(Arc::clone(&drops)));
        assert!(release_owned_bus(&locks, &handles, &mut held, bus));

        assert_eq!(drops.load(Ordering::SeqCst), 1);
        assert!(held.is_empty());
        assert!(handles.i2c.lock().unwrap().is_empty());
        assert!(locks.try_acquire(bus, next).is_ok());
    }

    #[test]
    fn disconnect_cleanup_drops_all_cached_bus_handles() {
        let locks = LockTable::new();
        let handles: PeripheralHandles<DropProbe, DropProbe, DropProbe> =
            PeripheralHandles::default();
        let drops = Arc::new(AtomicUsize::new(0));
        let owner = client(10, 1);
        let buses = [BusId::I2c(1), BusId::Spi(0, 0), BusId::Uart(0)];
        let mut held = HashMap::new();

        handles
            .i2c
            .lock()
            .unwrap()
            .insert(1, DropProbe(Arc::clone(&drops)));
        handles
            .spi
            .lock()
            .unwrap()
            .insert((0, 0), DropProbe(Arc::clone(&drops)));
        handles
            .uart
            .lock()
            .unwrap()
            .insert(0, DropProbe(Arc::clone(&drops)));
        for bus in buses {
            let lease = locks.try_acquire(bus, owner.clone()).unwrap();
            held.insert(bus, lease);
        }

        for bus in buses {
            assert!(release_owned_bus(&locks, &handles, &mut held, bus));
        }

        assert_eq!(drops.load(Ordering::SeqCst), 3);
        assert!(held.is_empty());
        assert!(handles.i2c.lock().unwrap().is_empty());
        assert!(handles.spi.lock().unwrap().is_empty());
        assert!(handles.uart.lock().unwrap().is_empty());
    }

    #[test]
    fn stale_lease_cannot_drop_current_owners_cached_handle() {
        let locks = LockTable::new();
        let handles: PeripheralHandles<DropProbe, DropProbe, DropProbe> =
            PeripheralHandles::default();
        let drops = Arc::new(AtomicUsize::new(0));
        let owner = client(10, 1);
        let contender = client(20, 2);
        let bus = BusId::Uart(0);
        let stale = locks.try_acquire(bus, owner.clone()).unwrap();
        assert!(locks.release_with(&stale, || {}));
        let current = locks.try_acquire(bus, contender.clone()).unwrap();
        let mut stale_held = HashMap::from([(bus, stale)]);

        handles
            .uart
            .lock()
            .unwrap()
            .insert(0, DropProbe(Arc::clone(&drops)));
        assert!(!release_owned_bus(&locks, &handles, &mut stale_held, bus,));

        assert_eq!(drops.load(Ordering::SeqCst), 0);
        assert!(handles.uart.lock().unwrap().contains_key(&0));
        assert_eq!(locks.try_acquire(bus, owner), Err(contender));
        assert!(locks.release_with(&current, || {}));
    }

    #[test]
    fn polled_edge_filter_rejects_short_glitch_and_preserves_edge_timestamp() {
        let start = Instant::now();
        let mut filter = PolledEdgeFilter::new(Duration::from_micros(10));

        assert!(filter.observe(Level::Low, start, 100).is_none());
        assert!(filter
            .observe(Level::High, start + Duration::from_micros(1), 200)
            .is_none());
        assert!(filter
            .observe(Level::Low, start + Duration::from_micros(5), 300)
            .is_none());

        assert!(filter
            .observe(Level::High, start + Duration::from_micros(20), 400)
            .is_none());
        let edge = filter
            .observe(Level::High, start + Duration::from_micros(31), 500)
            .expect("stable edge");
        assert_eq!(edge.timestamp_ns, 400);
        assert!(edge.rising);
    }
}
