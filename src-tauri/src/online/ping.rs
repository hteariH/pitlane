//! Assetto Corsa UDP server ping with bounded concurrency.
//!
//! Protocol (reference: MS-PL `gro-ove/actools` `KunosApiProvider`):
//! send `200i32.to_le_bytes()` (`[200, 0, 0, 0]`) to `(ip, udp_port)`; a valid
//! AC server replies with 3 bytes `[200, lo, hi]` where `i16::from_le_bytes([lo, hi]) > 0`
//! is its HTTP port (`cport`).

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::net::{UdpSocket, lookup_host};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

pub const MAX_PING_IN_FLIGHT: usize = 64;
pub const PING_TIMEOUT: Duration = Duration::from_millis(1500);
const PING_REQUEST: [u8; 4] = 200_i32.to_le_bytes();

/// Pings one AC server over UDP, returning the round-trip time in milliseconds.
pub async fn ping_one(ip: &str, udp_port: u16, timeout: Duration) -> Option<u32> {
    if udp_port == 0 || ip.trim().is_empty() {
        return None;
    }
    let addr = resolve_v4(ip, udp_port, timeout).await?;
    let socket = UdpSocket::bind("0.0.0.0:0").await.ok()?;
    let started = Instant::now();
    tokio::time::timeout(timeout, socket.send_to(&PING_REQUEST, addr))
        .await
        .ok()?
        .ok()?;
    let mut buf = [0_u8; 16];
    let (n, from) = tokio::time::timeout(timeout, socket.recv_from(&mut buf))
        .await
        .ok()?
        .ok()?;
    if from.ip() != addr.ip() || n < 3 || buf[0] != 200 {
        return None;
    }
    let cport = u16::from_le_bytes([buf[1], buf[2]]);
    if cport == 0 {
        return None;
    }
    Some(started.elapsed().as_millis().clamp(1, u32::MAX as u128) as u32)
}

async fn resolve_v4(ip: &str, port: u16, timeout: Duration) -> Option<SocketAddr> {
    if let Ok(v4) = ip.parse::<std::net::Ipv4Addr>() {
        return Some(SocketAddr::from((v4, port)));
    }
    let addrs = tokio::time::timeout(timeout, lookup_host((ip, port)))
        .await
        .ok()?
        .ok()?;
    addrs.into_iter().find(SocketAddr::is_ipv4)
}

#[derive(Debug, Clone)]
pub struct PingTarget {
    pub id: String,
    pub ip: String,
    pub udp_port: u16,
}

/// Pings all targets with at most `max_in_flight` concurrent sockets, invoking `on_each`
/// as each ping finishes, and aborting remaining work if `cancelled` becomes true.
pub async fn ping_batch<C, F>(
    targets: Vec<PingTarget>,
    max_in_flight: usize,
    timeout: Duration,
    cancelled: C,
    on_each: F,
) where
    C: Fn() -> bool + Send + Sync + 'static,
    F: Fn(String, Option<u32>) + Send + Sync + 'static,
{
    let sem = Arc::new(Semaphore::new(max_in_flight.max(1)));
    let cancelled = Arc::new(cancelled);
    let on_each = Arc::new(on_each);
    let mut set = JoinSet::new();
    for target in targets {
        if cancelled() {
            break;
        }
        let sem = sem.clone();
        let cancelled = cancelled.clone();
        let on_each = on_each.clone();
        set.spawn(async move {
            let Ok(_permit) = sem.acquire_owned().await else {
                return;
            };
            if cancelled() {
                return;
            }
            let ms = ping_one(&target.ip, target.udp_port, timeout).await;
            if !cancelled() {
                on_each(target.id, ms);
            }
        });
    }
    while set.join_next().await.is_some() {
        if cancelled() {
            set.abort_all();
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    async fn mock_ac_udp(reply: Option<[u8; 3]>) -> (u16, tokio::task::JoinHandle<()>) {
        let sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let port = sock.local_addr().unwrap().port();
        let handle = tokio::spawn(async move {
            let mut buf = [0_u8; 16];
            if let Ok((n, from)) = sock.recv_from(&mut buf).await
                && n == 4
                && buf[..4] == PING_REQUEST
                && let Some(r) = reply
            {
                let _ = sock.send_to(&r, from).await;
            }
        });
        (port, handle)
    }

    #[tokio::test]
    async fn ping_succeeds_for_valid_ac_reply_including_high_ports_and_rejects_bad_or_silent() {
        let cport = 50_000_u16.to_le_bytes();
        let (ok_port, h1) = mock_ac_udp(Some([200, cport[0], cport[1]])).await;
        let ms = ping_one("127.0.0.1", ok_port, Duration::from_millis(500)).await;
        assert!(ms.is_some(), "expected a valid ping result for port 50000");
        h1.await.unwrap();

        let (bad_port, h2) = mock_ac_udp(Some([99, 1, 2])).await;
        assert_eq!(
            ping_one("127.0.0.1", bad_port, Duration::from_millis(200)).await,
            None
        );
        h2.await.unwrap();

        let (silent_port, h3) = mock_ac_udp(None).await;
        assert_eq!(
            ping_one("127.0.0.1", silent_port, Duration::from_millis(120)).await,
            None
        );
        h3.abort();
    }

    #[tokio::test]
    async fn batch_pings_with_bounded_concurrency() {
        let cport = 8081_u16.to_le_bytes();
        let mut targets = Vec::new();
        let mut handles = Vec::new();
        for i in 0..6 {
            let (port, h) = mock_ac_udp(Some([200, cport[0], cport[1]])).await;
            handles.push(h);
            targets.push(PingTarget {
                id: format!("127.0.0.1:{}", 8081 + i),
                ip: "127.0.0.1".into(),
                udp_port: port,
            });
        }
        let results = Arc::new(Mutex::new(Vec::new()));
        let results_cb = results.clone();
        ping_batch(
            targets,
            2,
            Duration::from_millis(500),
            || false,
            move |id, ms| {
                results_cb.lock().unwrap().push((id, ms));
            },
        )
        .await;
        for h in handles {
            let _ = h.await;
        }
        let got = results.lock().unwrap();
        assert_eq!(got.len(), 6);
        assert!(got.iter().all(|(_, ms)| ms.is_some()));
    }
}
