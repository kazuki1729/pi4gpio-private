//! Typed resource ownership for multiplexing daemon clients.
//!
//! A lease is issued only by the lock table and contains a generation ID.
//! Cleanup therefore cannot release a newer owner's resource by presenting an
//! old client/resource pair.

use crate::client::ClientId;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BusId {
    Gpio(u32),
    I2c(u8),
    Pwm { chip: u32, channel: u32 },
    Spi(u8, u8),
    Uart(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceLease {
    resource: BusId,
    owner: ClientId,
    generation: u64,
}

impl ResourceLease {
    pub fn resource(&self) -> BusId {
        self.resource
    }
}

pub struct LockTable {
    holders: Mutex<HashMap<BusId, ResourceLease>>,
    next_generation: AtomicU64,
}

impl Default for LockTable {
    fn default() -> Self {
        Self {
            holders: Mutex::new(HashMap::new()),
            next_generation: AtomicU64::new(1),
        }
    }
}

impl LockTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn try_acquire(
        &self,
        resource: BusId,
        client: ClientId,
    ) -> Result<ResourceLease, ClientId> {
        let mut holders = self.holders.lock().expect("lock table poisoned");
        match holders.get(&resource) {
            Some(existing) if existing.owner != client => Err(existing.owner.clone()),
            Some(existing) => Ok(existing.clone()),
            None => {
                let lease = ResourceLease {
                    resource,
                    owner: client,
                    generation: self.next_generation.fetch_add(1, Ordering::Relaxed),
                };
                holders.insert(resource, lease.clone());
                Ok(lease)
            }
        }
    }

    pub fn release_with<F>(&self, lease: &ResourceLease, before_unlock: F) -> bool
    where
        F: FnOnce(),
    {
        self.release_with_result(lease, || {
            before_unlock();
            Ok::<(), std::convert::Infallible>(())
        })
        .expect("infallible cleanup cannot fail")
    }

    pub fn with_current_lease<R, F>(&self, lease: &ResourceLease, action: F) -> Option<R>
    where
        F: FnOnce() -> R,
    {
        let holders = self.holders.lock().expect("lock table poisoned");
        (holders.get(&lease.resource) == Some(lease)).then(action)
    }

    pub fn release_with_result<E, F>(
        &self,
        lease: &ResourceLease,
        before_unlock: F,
    ) -> Result<bool, E>
    where
        F: FnOnce() -> Result<(), E>,
    {
        let mut holders = self.holders.lock().expect("lock table poisoned");
        if holders.get(&lease.resource) == Some(lease) {
            before_unlock()?;
            holders.remove(&lease.resource);
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(pid: u32) -> ClientId {
        ClientId::Local {
            uid: 1000,
            pid,
            session_id: pid as u64,
        }
    }

    fn session(pid: u32, session_id: u64) -> ClientId {
        ClientId::Local {
            uid: 1000,
            pid,
            session_id,
        }
    }

    #[test]
    fn same_client_reacquires_the_same_lease() {
        let locks = LockTable::new();
        let owner = client(10);
        let resource = BusId::Uart(0);

        let first = locks.try_acquire(resource, owner.clone()).unwrap();
        let second = locks.try_acquire(resource, owner).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn another_client_cannot_take_a_held_resource() {
        let locks = LockTable::new();
        let owner = client(10);
        let contender = client(20);
        let resource = BusId::I2c(1);

        assert!(locks.try_acquire(resource, owner.clone()).is_ok());
        assert_eq!(locks.try_acquire(resource, contender), Err(owner));
    }

    #[test]
    fn reconnect_from_same_process_is_a_distinct_owner() {
        let locks = LockTable::new();
        let old_session = session(10, 1);
        let new_session = session(10, 2);
        let resource = BusId::Uart(0);

        let lease = locks.try_acquire(resource, old_session.clone()).unwrap();
        assert_eq!(locks.try_acquire(resource, new_session), Err(old_session));
        assert!(locks.release_with(&lease, || {}));
    }

    #[test]
    fn stale_lease_cannot_release_a_new_generation() {
        let locks = LockTable::new();
        let first_owner = client(10);
        let next_owner = client(20);
        let resource = BusId::Gpio(17);
        let stale = locks.try_acquire(resource, first_owner).unwrap();
        assert!(locks.release_with(&stale, || {}));

        let current = locks.try_acquire(resource, next_owner).unwrap();
        let mut cleanup_ran = false;
        assert!(!locks.release_with(&stale, || cleanup_ran = true));
        assert!(!cleanup_ran);
        assert!(locks.release_with(&current, || {}));
    }

    #[test]
    fn release_runs_cleanup_before_unlock() {
        let locks = LockTable::new();
        let resource = BusId::I2c(1);
        let lease = locks.try_acquire(resource, client(10)).unwrap();
        let mut cleanup_ran = false;

        assert!(locks.release_with(&lease, || cleanup_ran = true));
        assert!(cleanup_ran);
        assert!(locks.try_acquire(resource, client(20)).is_ok());
    }

    #[test]
    fn failed_cleanup_keeps_the_current_lease_locked() {
        let locks = LockTable::new();
        let owner = client(10);
        let contender = client(20);
        let resource = BusId::Pwm {
            chip: 0,
            channel: 0,
        };
        let lease = locks.try_acquire(resource, owner.clone()).unwrap();

        let result = locks.release_with_result(&lease, || Err::<(), _>("disable failed"));

        assert_eq!(result, Err("disable failed"));
        assert_eq!(locks.try_acquire(resource, contender), Err(owner));
        assert!(locks.release_with(&lease, || {}));
    }

    #[test]
    fn stale_lease_cannot_run_a_guarded_action() {
        let locks = LockTable::new();
        let resource = BusId::Pwm {
            chip: 0,
            channel: 1,
        };
        let stale = locks.try_acquire(resource, client(10)).unwrap();
        assert!(locks.release_with(&stale, || {}));
        let current = locks.try_acquire(resource, client(20)).unwrap();

        assert_eq!(locks.with_current_lease(&stale, || 1), None);
        assert_eq!(locks.with_current_lease(&current, || 2), Some(2));
    }
}
