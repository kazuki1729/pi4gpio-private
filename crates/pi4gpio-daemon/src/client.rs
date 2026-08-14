//! Local client identity.
//!
//! Each connection uses `SO_PEERCRED` (UID/PID) plus a daemon-local session
//! number. The session number prevents cleanup from an older connection from
//! releasing resources acquired after the same process reconnects.

use std::io;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::net::UnixStream;

static NEXT_SESSION_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ClientId {
    Local { uid: u32, pid: u32, session_id: u64 },
    LoopbackTcp { peer: SocketAddr, session_id: u64 },
}

impl ClientId {
    pub fn from_unix_stream(stream: &UnixStream) -> io::Result<Self> {
        let cred = stream.peer_cred()?;
        Ok(ClientId::Local {
            uid: cred.uid(),
            pid: cred.pid().unwrap_or(0) as u32,
            session_id: NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed),
        })
    }

    pub fn from_loopback_peer(peer: SocketAddr) -> io::Result<Self> {
        if !peer.ip().is_loopback() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "pigpiod compatibility clients must use loopback",
            ));
        }
        Ok(ClientId::LoopbackTcp {
            peer,
            session_id: NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatibility_identity_rejects_non_loopback_peers() {
        let remote: SocketAddr = "192.0.2.10:12345".parse().unwrap();
        assert_eq!(
            ClientId::from_loopback_peer(remote).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn compatibility_identity_accepts_ipv4_and_ipv6_loopback() {
        assert!(ClientId::from_loopback_peer("127.0.0.1:12345".parse().unwrap()).is_ok());
        assert!(ClientId::from_loopback_peer("[::1]:12345".parse().unwrap()).is_ok());
    }
}
