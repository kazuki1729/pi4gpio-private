//! Lease-bound hardware PWM handles for daemon-internal dispatch.
//!
//! The native wire protocol does not expose these types yet. Keeping ownership
//! and cleanup behind this boundary lets frontends share one fail-closed PWM
//! resource model once capability negotiation is extended.

use crate::client::ClientId;
use crate::lock::{BusId, LockTable, ResourceLease};
use pi4gpio_hw::pwm::{PwmBackend, PwmError, PwmRoute, PwmState};
use std::collections::HashMap;
use std::sync::Mutex;
use thiserror::Error;

const PWM_CHIP: u32 = 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PwmHandle {
    lease: ResourceLease,
    route: PwmRoute,
}

impl PwmHandle {
    pub fn resource(&self) -> BusId {
        self.lease.resource()
    }

    pub fn route(&self) -> PwmRoute {
        self.route
    }
}

#[derive(Debug, Error)]
pub enum PwmManagerError {
    #[error(transparent)]
    Hardware(#[from] PwmError),
    #[error("PWM resource is locked by {0:?}")]
    Locked(ClientId),
    #[error("PWM handle no longer owns its resource")]
    StaleHandle,
    #[error(
        "PWM chip {chip} channel {channel} is already routed to GPIO {active_gpio}, not GPIO {requested_gpio}"
    )]
    RouteConflict {
        chip: u32,
        channel: u32,
        active_gpio: u32,
        requested_gpio: u32,
    },
    #[error("PWM handle route is missing from daemon state")]
    MissingRoute,
}

struct ManagerState<B> {
    backend: B,
    routes: HashMap<BusId, PwmRoute>,
}

pub struct PwmManager<B> {
    state: Mutex<ManagerState<B>>,
}

impl<B> PwmManager<B> {
    pub fn new(backend: B) -> Self {
        Self {
            state: Mutex::new(ManagerState {
                backend,
                routes: HashMap::new(),
            }),
        }
    }
}

impl<B: PwmBackend> PwmManager<B> {
    pub fn acquire(
        &self,
        locks: &LockTable,
        gpio: u32,
        client: ClientId,
    ) -> Result<PwmHandle, PwmManagerError> {
        let route = PwmRoute::for_pi4_gpio(gpio)?;
        let resource = BusId::Pwm {
            chip: PWM_CHIP,
            channel: route.channel,
        };
        let lease = locks
            .try_acquire(resource, client)
            .map_err(PwmManagerError::Locked)?;
        let mut state = self.state.lock().expect("PWM manager mutex poisoned");

        if let Some(active) = state.routes.get(&resource) {
            if *active != route {
                return Err(PwmManagerError::RouteConflict {
                    chip: PWM_CHIP,
                    channel: route.channel,
                    active_gpio: active.gpio,
                    requested_gpio: route.gpio,
                });
            }
        } else {
            state.routes.insert(resource, route);
        }

        Ok(PwmHandle { lease, route })
    }

    pub fn apply(
        &self,
        locks: &LockTable,
        handle: &PwmHandle,
        pwm_state: PwmState,
    ) -> Result<(), PwmManagerError> {
        locks
            .with_current_lease(&handle.lease, || {
                let mut state = self.state.lock().expect("PWM manager mutex poisoned");
                ensure_route(&state.routes, handle)?;
                state.backend.apply(handle.route, pwm_state)?;
                Ok(())
            })
            .ok_or(PwmManagerError::StaleHandle)?
    }

    pub fn release(
        &self,
        locks: &LockTable,
        handle: &PwmHandle,
    ) -> Result<(), PwmManagerError> {
        let released = locks.release_with_result(&handle.lease, || {
            let mut state = self.state.lock().expect("PWM manager mutex poisoned");
            ensure_route(&state.routes, handle)?;
            state.backend.disable(handle.route)?;
            state.routes.remove(&handle.resource());
            Ok::<(), PwmManagerError>(())
        })?;
        if released {
            Ok(())
        } else {
            Err(PwmManagerError::StaleHandle)
        }
    }
}

fn ensure_route(
    routes: &HashMap<BusId, PwmRoute>,
    handle: &PwmHandle,
) -> Result<(), PwmManagerError> {
    match routes.get(&handle.resource()) {
        Some(active) if *active == handle.route => Ok(()),
        Some(active) => Err(PwmManagerError::RouteConflict {
            chip: PWM_CHIP,
            channel: handle.route.channel,
            active_gpio: active.gpio,
            requested_gpio: handle.route.gpio,
        }),
        None => Err(PwmManagerError::MissingRoute),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pi4gpio_hw::pwm::{FakePwmBackend, PwmConfig, PwmPolarity};

    fn client(pid: u32) -> ClientId {
        ClientId::Local {
            uid: 1000,
            pid,
            session_id: pid as u64,
        }
    }

    fn enabled_state() -> PwmState {
        PwmState {
            config: PwmConfig::from_frequency_duty_ppm(1_000, 250_000, PwmPolarity::Normal)
                .unwrap(),
            enabled: true,
        }
    }

    #[test]
    fn aliases_contend_for_the_same_physical_channel() {
        let locks = LockTable::new();
        let manager = PwmManager::new(FakePwmBackend::default());
        let owner = client(10);
        let contender = client(20);

        let handle = manager.acquire(&locks, 12, owner.clone()).unwrap();
        let error = manager.acquire(&locks, 18, contender).unwrap_err();

        assert!(matches!(error, PwmManagerError::Locked(holder) if holder == owner));
        assert_eq!(
            handle.resource(),
            BusId::Pwm {
                chip: 0,
                channel: 0
            }
        );
    }

    #[test]
    fn one_owner_cannot_rebind_a_held_channel_to_an_alias_gpio() {
        let locks = LockTable::new();
        let manager = PwmManager::new(FakePwmBackend::default());
        let owner = client(10);
        let handle = manager.acquire(&locks, 12, owner.clone()).unwrap();

        let error = manager.acquire(&locks, 18, owner).unwrap_err();

        assert!(matches!(
            error,
            PwmManagerError::RouteConflict {
                active_gpio: 12,
                requested_gpio: 18,
                ..
            }
        ));
        manager.release(&locks, &handle).unwrap();
    }

    #[test]
    fn apply_and_release_drive_fake_backend_to_safe_state() {
        let locks = LockTable::new();
        let manager = PwmManager::new(FakePwmBackend::default());
        let handle = manager.acquire(&locks, 12, client(10)).unwrap();

        manager.apply(&locks, &handle, enabled_state()).unwrap();
        assert_eq!(
            manager
                .state
                .lock()
                .unwrap()
                .backend
                .state(handle.route()),
            Some(enabled_state())
        );

        manager.release(&locks, &handle).unwrap();
        assert_eq!(
            manager
                .state
                .lock()
                .unwrap()
                .backend
                .state(handle.route())
                .unwrap()
                .enabled,
            false
        );
        assert!(manager.state.lock().unwrap().routes.is_empty());
        assert!(locks
            .try_acquire(handle.resource(), client(20))
            .is_ok());
    }

    #[test]
    fn stale_handle_cannot_mutate_a_new_owners_channel() {
        let locks = LockTable::new();
        let manager = PwmManager::new(FakePwmBackend::default());
        let stale = manager.acquire(&locks, 12, client(10)).unwrap();
        manager.release(&locks, &stale).unwrap();
        let current = manager.acquire(&locks, 12, client(20)).unwrap();

        let error = manager.apply(&locks, &stale, enabled_state()).unwrap_err();

        assert!(matches!(error, PwmManagerError::StaleHandle));
        manager.release(&locks, &current).unwrap();
    }

    struct DisableFailureBackend {
        inner: FakePwmBackend,
    }

    impl PwmBackend for DisableFailureBackend {
        fn apply(&mut self, route: PwmRoute, state: PwmState) -> Result<(), PwmError> {
            self.inner.apply(route, state)
        }

        fn disable(&mut self, _route: PwmRoute) -> Result<(), PwmError> {
            Err(PwmError::InvalidFrequency(0))
        }
    }

    #[test]
    fn disable_failure_keeps_resource_locked_for_retry() {
        let locks = LockTable::new();
        let manager = PwmManager::new(DisableFailureBackend {
            inner: FakePwmBackend::default(),
        });
        let owner = client(10);
        let handle = manager.acquire(&locks, 12, owner.clone()).unwrap();
        manager.apply(&locks, &handle, enabled_state()).unwrap();

        let error = manager.release(&locks, &handle).unwrap_err();

        assert!(matches!(error, PwmManagerError::Hardware(_)));
        assert_eq!(
            locks.try_acquire(handle.resource(), client(20)),
            Err(owner)
        );
        assert_eq!(
            manager.state.lock().unwrap().routes.get(&handle.resource()),
            Some(&handle.route())
        );
    }
}
