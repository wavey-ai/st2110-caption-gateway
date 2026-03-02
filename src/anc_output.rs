use std::net::SocketAddr;

use anyhow::{Context, Result};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::info;

use crate::config::Config;
use crate::types::CaptionSegment;

pub async fn run(config: Config, mut rx: mpsc::Receiver<CaptionSegment>) -> Result<()> {
    let dest: SocketAddr = config
        .anc_rtp_dest
        .as_deref()
        .context("ANC RTP output enabled but ANC_RTP_DEST not set")?
        .parse()
        .context("invalid ANC_RTP_DEST")?;

    let bind: SocketAddr = config
        .anc_rtp_bind
        .parse()
        .with_context(|| format!("invalid ANC_RTP_BIND: {}", config.anc_rtp_bind))?;

    let socket = UdpSocket::bind(bind)
        .await
        .with_context(|| format!("failed to bind ANC RTP socket on {bind}"))?;

    info!(bind = %bind, dest = %dest, "ANC RTP egress started");

    let mut seq: u16 = 0;
    while let Some(segment) = rx.recv().await {
        let payload = build_st291_caption_payload(&segment);
        let timestamp = (segment.start_ms.saturating_mul(90)) as u32;
        let packet = build_rtp_packet(
            config.anc_rtp_payload_type,
            seq,
            timestamp,
            config.anc_rtp_ssrc,
            &payload,
        );
        socket.send_to(&packet, dest).await?;
        seq = seq.wrapping_add(1);
    }

    Ok(())
}

fn build_rtp_packet(
    payload_type: u8,
    sequence: u16,
    timestamp: u32,
    ssrc: u32,
    payload: &[u8],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + payload.len());
    out.push(0x80); // v2
    out.push(payload_type & 0x7f);
    out.extend_from_slice(&sequence.to_be_bytes());
    out.extend_from_slice(&timestamp.to_be_bytes());
    out.extend_from_slice(&ssrc.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

fn build_st291_caption_payload(segment: &CaptionSegment) -> Vec<u8> {
    let mut text = segment
        .text
        .replace('\n', " ")
        .replace('\r', " ")
        .into_bytes();
    text.truncate(200);

    // Minimal ST 291 style user data packet for caption text carriage in lab settings.
    // DID/SDID values should be adjusted to match downstream decoder expectations.
    let did = 0x61u8;
    let sdid = 0x01u8;
    let dc = text.len() as u8;

    let mut out = Vec::with_capacity(4 + text.len());
    out.push(did);
    out.push(sdid);
    out.push(dc);
    out.extend_from_slice(&text);

    let checksum = out.iter().fold(0u8, |acc, b| acc.wrapping_add(*b));
    out.push(checksum.wrapping_neg());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::CaptionSegment;

    #[test]
    fn builds_rtp_packet() {
        let pkt = build_rtp_packet(112, 10, 1234, 0x1122_3344, &[1, 2, 3]);
        assert_eq!(pkt.len(), 15);
        assert_eq!(pkt[0], 0x80);
        assert_eq!(pkt[1], 112);
    }

    #[test]
    fn builds_st291_payload() {
        let seg = CaptionSegment {
            stream_id: "main".to_string(),
            sequence: 1,
            start_ms: 100,
            end_ms: 200,
            text: "hello".to_string(),
            final_segment: true,
        };
        let payload = build_st291_caption_payload(&seg);
        assert!(payload.len() >= 4);
        assert_eq!(payload[0], 0x61);
        assert_eq!(payload[1], 0x01);
    }
}
