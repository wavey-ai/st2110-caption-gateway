use std::collections::{HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::net::{Ipv4Addr, SocketAddr};
use std::str::FromStr;

use anyhow::{Context, Result};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};

use crate::audio_format;
use crate::clock::SharedClock;
use crate::config::Config;
use crate::rtp::parse_rtp;
use crate::types::{AudioChunk, RtpPath};

#[derive(Clone)]
struct IncomingPacket {
    bytes: Vec<u8>,
    source: SocketAddr,
    path: RtpPath,
}

#[derive(Clone, Copy, Eq)]
struct PacketKey {
    sequence: u16,
    timestamp: u32,
}

impl PartialEq for PacketKey {
    fn eq(&self, other: &Self) -> bool {
        self.sequence == other.sequence && self.timestamp == other.timestamp
    }
}

impl Hash for PacketKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.sequence.hash(state);
        self.timestamp.hash(state);
    }
}

pub async fn run(config: Config, clock: SharedClock, tx: mpsc::Sender<AudioChunk>) -> Result<()> {
    let (raw_tx, mut raw_rx) = mpsc::channel::<IncomingPacket>(1024);

    let primary = create_socket(
        &config.rtp_primary_bind,
        config.rtp_primary_multicast.as_deref(),
        RtpPath::Primary,
        raw_tx.clone(),
    )
    .await?;

    let mut _secondary = None;
    if let Some(bind) = config.rtp_secondary_bind.as_deref() {
        _secondary = Some(
            create_socket(
                bind,
                config.rtp_secondary_multicast.as_deref(),
                RtpPath::Secondary,
                raw_tx.clone(),
            )
            .await?,
        );
    }

    info!("RTP ingest pipeline started");

    let mut seen = HashSet::<PacketKey>::new();
    let mut ring = VecDeque::<PacketKey>::new();
    let mut last_path = RtpPath::Primary;

    while let Some(incoming) = raw_rx.recv().await {
        match parse_rtp(&incoming.bytes) {
            Ok(parsed) => {
                if let Some(expected_pt) = config.rtp_payload_type {
                    if parsed.payload_type != expected_pt {
                        continue;
                    }
                }

                let key = PacketKey {
                    sequence: parsed.sequence,
                    timestamp: parsed.timestamp,
                };

                // 2022-7 behavior: accept first arrival and drop duplicate from secondary path.
                if seen.contains(&key) {
                    continue;
                }
                seen.insert(key);
                ring.push_back(key);
                if ring.len() > 4096 {
                    if let Some(evicted) = ring.pop_front() {
                        seen.remove(&evicted);
                    }
                }

                let switched = incoming.path != last_path;
                if switched {
                    info!(from = ?last_path, to = ?incoming.path, "RTP path switch detected");
                    last_path = incoming.path;
                }

                debug!(
                    path = ?incoming.path,
                    %incoming.source,
                    payload_type = parsed.payload_type,
                    sequence = parsed.sequence,
                    rtp_timestamp = parsed.timestamp,
                    payload_bytes = parsed.payload.len(),
                    "ingested RTP audio packet"
                );

                let normalized_audio = audio_format::transform(parsed.payload, &config);
                if normalized_audio.is_empty() {
                    continue;
                }

                let chunk = AudioChunk {
                    sequence: parsed.sequence,
                    rtp_timestamp: parsed.timestamp,
                    capture_time_ms: clock.now_ms(),
                    payload: normalized_audio,
                    path: incoming.path,
                    discontinuity: switched,
                };

                if tx.send(chunk).await.is_err() {
                    warn!("audio pipeline closed; stopping ingest");
                    break;
                }
            }
            Err(err) => {
                warn!(%incoming.source, packet_bytes = incoming.bytes.len(), error = %err, "dropped non-RTP/invalid packet");
            }
        }
    }

    drop(primary);
    Ok(())
}

async fn create_socket(
    bind_addr: &str,
    multicast: Option<&str>,
    path: RtpPath,
    tx: mpsc::Sender<IncomingPacket>,
) -> Result<tokio::task::JoinHandle<()>> {
    let bind: SocketAddr = bind_addr
        .parse()
        .with_context(|| format!("invalid RTP bind address: {bind_addr}"))?;

    let socket = UdpSocket::bind(bind)
        .await
        .with_context(|| format!("failed to bind RTP socket on {bind}"))?;

    if let Some(multicast_addr) = multicast {
        let group = Ipv4Addr::from_str(multicast_addr)
            .with_context(|| format!("invalid RTP multicast address: {multicast_addr}"))?;
        socket
            .join_multicast_v4(group, Ipv4Addr::UNSPECIFIED)
            .with_context(|| format!("failed to join multicast group {group}"))?;
        info!(?path, bind = %bind, group = %group, "joined RTP multicast group");
    } else {
        info!(?path, bind = %bind, "RTP unicast socket ready");
    }

    let handle = tokio::spawn(async move {
        let mut buf = vec![0u8; 4096];
        loop {
            match socket.recv_from(&mut buf).await {
                Ok((n, src)) => {
                    let msg = IncomingPacket {
                        bytes: buf[..n].to_vec(),
                        source: src,
                        path,
                    };
                    if tx.send(msg).await.is_err() {
                        break;
                    }
                }
                Err(err) => {
                    warn!(?path, error = %err, "RTP socket receive failed");
                    break;
                }
            }
        }
    });

    Ok(handle)
}
