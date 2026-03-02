use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use http::Request;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio::time::sleep;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tracing::{debug, info, warn};

use crate::caption_format;
use crate::config::Config;
use crate::types::{AudioChunk, CaptionSegment, RtpPath};

static SEGMENT_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Serialize)]
#[serde(tag = "type")]
enum OutboundEvent {
    #[serde(rename = "start")]
    Start {
        stream_id: String,
        sample_rate: u32,
        channels: u16,
        channel_map: String,
    },
    #[serde(rename = "audio")]
    Audio {
        stream_id: String,
        sequence: u16,
        rtp_timestamp: u32,
        capture_time_ms: u64,
        audio_b64: String,
    },
    #[serde(rename = "discontinuity")]
    Discontinuity {
        stream_id: String,
        reason: String,
        at_ms: u64,
    },
}

#[derive(Debug, Deserialize)]
struct InboundCaptionEvent {
    #[serde(default)]
    stream_id: Option<String>,
    #[serde(default)]
    sequence: Option<u64>,
    #[serde(default)]
    start_ms: Option<u64>,
    #[serde(default)]
    end_ms: Option<u64>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default, rename = "is_final")]
    is_final: Option<bool>,
    #[serde(default, rename = "type")]
    kind: Option<String>,
}

pub async fn run(
    config: Config,
    mut audio_rx: mpsc::Receiver<AudioChunk>,
    caption_tx: mpsc::Sender<CaptionSegment>,
) -> Result<()> {
    let mut active_path = RtpPath::Primary;
    let mut buffered = Vec::<AudioChunk>::new();

    loop {
        let ws_request = build_ws_request(&config)?;
        let connect = connect_async(ws_request)
            .await
            .with_context(|| format!("failed to connect STT websocket: {}", config.stt_ws_url));

        let (ws, _) = match connect {
            Ok(v) => v,
            Err(err) => {
                warn!(error = %err, retry_seconds = config.stt_reconnect_seconds, "STT connect failed; retrying");
                sleep(Duration::from_secs(config.stt_reconnect_seconds)).await;
                continue;
            }
        };

        info!(stt_ws_url = %config.stt_ws_url, "connected to STT websocket");
        let (mut ws_write, mut ws_read) = ws.split();

        let start = OutboundEvent::Start {
            stream_id: config.stream_id.clone(),
            sample_rate: config.sample_rate,
            channels: config.channels,
            channel_map: config.channel_map.clone(),
        };
        let payload = serde_json::to_string(&start)?;
        ws_write.send(Message::Text(payload.into())).await?;

        if !buffered.is_empty() {
            for chunk in buffered.drain(..) {
                let msg = OutboundEvent::Audio {
                    stream_id: config.stream_id.clone(),
                    sequence: chunk.sequence,
                    rtp_timestamp: chunk.rtp_timestamp,
                    capture_time_ms: chunk.capture_time_ms,
                    audio_b64: base64::engine::general_purpose::STANDARD.encode(chunk.payload),
                };
                let payload = serde_json::to_string(&msg)?;
                ws_write.send(Message::Text(payload.into())).await?;
            }
        }

        loop {
            tokio::select! {
                maybe_audio = audio_rx.recv() => {
                    match maybe_audio {
                        Some(chunk) => {
                            if chunk.discontinuity || chunk.path != active_path {
                                active_path = chunk.path;
                                let msg = OutboundEvent::Discontinuity {
                                    stream_id: config.stream_id.clone(),
                                    reason: format!("path-switch:{:?}", active_path),
                                    at_ms: chunk.capture_time_ms,
                                };
                                let payload = serde_json::to_string(&msg)?;
                                if let Err(err) = ws_write.send(Message::Text(payload.into())).await {
                                    warn!(error = %err, "failed to send discontinuity event to STT");
                                    buffered.push(chunk);
                                    break;
                                }
                            }

                            let msg = OutboundEvent::Audio {
                                stream_id: config.stream_id.clone(),
                                sequence: chunk.sequence,
                                rtp_timestamp: chunk.rtp_timestamp,
                                capture_time_ms: chunk.capture_time_ms,
                                audio_b64: base64::engine::general_purpose::STANDARD.encode(chunk.payload),
                            };
                            let payload = serde_json::to_string(&msg)?;
                            if let Err(err) = ws_write.send(Message::Text(payload.into())).await {
                                warn!(error = %err, "failed to send audio event to STT");
                                break;
                            }
                        }
                        None => {
                            info!("audio channel closed; shutting down STT client");
                            return Ok(());
                        }
                    }
                }
                ws_message = ws_read.next() => {
                    match ws_message {
                        Some(Ok(Message::Text(txt))) => {
                            if let Some(segment) = decode_caption(&config, &txt, &caption_tx).await? {
                                debug!(sequence = segment.sequence, final_segment = segment.final_segment, "caption forwarded to output");
                            }
                        }
                        Some(Ok(Message::Binary(_))) => {}
                        Some(Ok(Message::Ping(p))) => {
                            ws_write.send(Message::Pong(p)).await?;
                        }
                        Some(Ok(Message::Close(frame))) => {
                            warn!(?frame, "STT websocket closed by remote");
                            break;
                        }
                        Some(Ok(_)) => {}
                        Some(Err(err)) => {
                            warn!(error = %err, "STT websocket stream error");
                            break;
                        }
                        None => {
                            warn!("STT websocket ended");
                            break;
                        }
                    }
                }
            }
        }

        sleep(Duration::from_secs(config.stt_reconnect_seconds)).await;
        continue;
    }
}

fn build_ws_request(config: &Config) -> Result<Request<()>> {
    let mut builder = Request::builder().uri(&config.stt_ws_url);
    if let Some(token) = &config.stt_token {
        builder = builder.header("Authorization", format!("Bearer {token}"));
    }
    builder
        .body(())
        .map_err(|e| anyhow!(e))
        .context("failed to build STT websocket request")
}

async fn decode_caption(
    config: &Config,
    txt: &str,
    caption_tx: &mpsc::Sender<CaptionSegment>,
) -> Result<Option<CaptionSegment>> {
    let event: InboundCaptionEvent = match serde_json::from_str(txt) {
        Ok(v) => v,
        Err(_) => {
            debug!(raw = txt, "non-JSON STT message ignored");
            return Ok(None);
        }
    };

    let text = match event.text {
        Some(t) if !t.trim().is_empty() => t,
        _ => return Ok(None),
    };

    let final_segment = event
        .is_final
        .unwrap_or_else(|| event.kind.as_deref() == Some("final"));

    if !final_segment && !config.caption_send_partials {
        return Ok(None);
    }

    let segment = CaptionSegment {
        stream_id: event.stream_id.unwrap_or_else(|| config.stream_id.clone()),
        sequence: event
            .sequence
            .unwrap_or_else(|| SEGMENT_COUNTER.fetch_add(1, Ordering::Relaxed)),
        start_ms: event.start_ms.unwrap_or_default(),
        end_ms: event.end_ms.unwrap_or_default(),
        text: caption_format::normalize_for_output(&text, config),
        final_segment,
    };

    caption_tx
        .send(segment.clone())
        .await
        .context("caption output channel closed")?;

    Ok(Some(segment))
}
