//! Connection-bound pigpiod notification transport state.
//!
//! This module owns in-band handles and report framing. A hardware event
//! source is intentionally not attached yet; callers may publish sampled
//! levels once the timing backend has been selected and verified.

use std::sync::Mutex;
use thiserror::Error;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

pub const MAX_NOTIFICATION_HANDLES: usize = 32;
pub const NOTIFICATION_REPORT_BYTES: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotificationReport {
    pub seqno: u16,
    pub flags: u16,
    pub tick: u32,
    pub level: u32,
}

impl NotificationReport {
    pub fn encode(self) -> [u8; NOTIFICATION_REPORT_BYTES] {
        let mut bytes = [0_u8; NOTIFICATION_REPORT_BYTES];
        bytes[0..2].copy_from_slice(&self.seqno.to_le_bytes());
        bytes[2..4].copy_from_slice(&self.flags.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.tick.to_le_bytes());
        bytes[8..12].copy_from_slice(&self.level.to_le_bytes());
        bytes
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum NotificationError {
    #[error("no notification handle is available")]
    NoHandle,
    #[error("notification handle {0} is not open")]
    BadHandle(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NotificationState {
    Open,
    Running,
    Paused,
}

struct NotificationSlot {
    state: NotificationState,
    bits: u32,
    seqno: u16,
    sender: UnboundedSender<NotificationReport>,
}

struct NotificationStateTable {
    slots: Vec<Option<NotificationSlot>>,
    last_level: Option<u32>,
}

pub struct NotificationHub {
    inner: Mutex<NotificationStateTable>,
}

impl Default for NotificationHub {
    fn default() -> Self {
        Self {
            inner: Mutex::new(NotificationStateTable {
                slots: (0..MAX_NOTIFICATION_HANDLES).map(|_| None).collect(),
                last_level: None,
            }),
        }
    }
}

impl NotificationHub {
    pub fn open_in_band(
        &self,
    ) -> Result<(u32, UnboundedReceiver<NotificationReport>), NotificationError> {
        let mut inner = self.inner.lock().expect("notification mutex poisoned");
        let handle = inner
            .slots
            .iter()
            .position(Option::is_none)
            .ok_or(NotificationError::NoHandle)?;
        let (sender, receiver) = mpsc::unbounded_channel();
        inner.slots[handle] = Some(NotificationSlot {
            state: NotificationState::Open,
            bits: 0,
            seqno: 0,
            sender,
        });
        Ok((handle as u32, receiver))
    }

    pub fn begin(&self, handle: u32, bits: u32) -> Result<(), NotificationError> {
        let mut inner = self.inner.lock().expect("notification mutex poisoned");
        let slot = slot_mut(&mut inner, handle)?;
        slot.bits = bits;
        slot.state = NotificationState::Running;
        Ok(())
    }

    pub fn pause(&self, handle: u32) -> Result<(), NotificationError> {
        let mut inner = self.inner.lock().expect("notification mutex poisoned");
        let slot = slot_mut(&mut inner, handle)?;
        slot.bits = 0;
        slot.state = NotificationState::Paused;
        Ok(())
    }

    pub fn close(&self, handle: u32) -> Result<(), NotificationError> {
        let mut inner = self.inner.lock().expect("notification mutex poisoned");
        let index = handle as usize;
        if index >= inner.slots.len() || inner.slots[index].is_none() {
            return Err(NotificationError::BadHandle(handle));
        }
        inner.slots[index] = None;
        Ok(())
    }

    pub fn publish_level(&self, tick: u32, level: u32) {
        let mut inner = self.inner.lock().expect("notification mutex poisoned");
        let changed = inner.last_level.map(|last| last ^ level).unwrap_or(0);
        inner.last_level = Some(level);
        if changed == 0 {
            return;
        }

        for slot in &mut inner.slots {
            let Some(open) = slot else {
                continue;
            };
            if open.state != NotificationState::Running || changed & open.bits == 0 {
                continue;
            }
            let report = NotificationReport {
                seqno: open.seqno,
                flags: 0,
                tick,
                level,
            };
            open.seqno = open.seqno.wrapping_add(1);
            if open.sender.send(report).is_err() {
                *slot = None;
            }
        }
    }
}

fn slot_mut(
    inner: &mut NotificationStateTable,
    handle: u32,
) -> Result<&mut NotificationSlot, NotificationError> {
    inner
        .slots
        .get_mut(handle as usize)
        .and_then(Option::as_mut)
        .ok_or(NotificationError::BadHandle(handle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_encoding_matches_pigpio_little_endian_layout() {
        let encoded = NotificationReport {
            seqno: 0x1234,
            flags: 0x5678,
            tick: 0x90ab_cdef,
            level: 0x1357_9bdf,
        }
        .encode();
        assert_eq!(
            encoded,
            [0x34, 0x12, 0x78, 0x56, 0xef, 0xcd, 0xab, 0x90, 0xdf, 0x9b, 0x57, 0x13]
        );
    }

    #[test]
    fn handle_lifecycle_and_report_filtering_are_deterministic() {
        let hub = NotificationHub::default();
        let (handle, mut receiver) = hub.open_in_band().unwrap();
        hub.publish_level(10, 0);
        hub.begin(handle, 1 << 4).unwrap();
        hub.publish_level(20, 1 << 3);
        assert!(receiver.try_recv().is_err());
        hub.publish_level(30, (1 << 3) | (1 << 4));
        assert_eq!(
            receiver.try_recv().unwrap(),
            NotificationReport {
                seqno: 0,
                flags: 0,
                tick: 30,
                level: (1 << 3) | (1 << 4),
            }
        );
        hub.pause(handle).unwrap();
        hub.publish_level(40, 1 << 3);
        assert!(receiver.try_recv().is_err());
        hub.close(handle).unwrap();
        assert_eq!(
            hub.begin(handle, 1),
            Err(NotificationError::BadHandle(handle))
        );
    }

    #[test]
    fn the_thirty_third_handle_is_rejected_and_closed_handles_are_reused() {
        let hub = NotificationHub::default();
        let mut handles = Vec::new();
        for _ in 0..MAX_NOTIFICATION_HANDLES {
            handles.push(hub.open_in_band().unwrap().0);
        }
        assert!(matches!(
            hub.open_in_band(),
            Err(NotificationError::NoHandle)
        ));
        hub.close(handles[7]).unwrap();
        assert_eq!(hub.open_in_band().unwrap().0, handles[7]);
    }
}
