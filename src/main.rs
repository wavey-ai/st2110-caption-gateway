mod anc_output;
mod audio_format;
mod audio_ingest;
mod caption_format;
mod caption_output;
mod clock;
mod config;
mod nmos;
mod rtp;
mod sdp;
mod stt;
mod types;

use anyhow::Result;
use clap::Parser;
use tokio::sync::mpsc;
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;

use crate::clock::build_clock;
use crate::config::Config;
use crate::types::CaptionSegment;

#[tokio::main]
async fn main() -> Result<()> {
    let mut config = Config::parse();

    if let Some(path) = config.rtp_sdp_file.clone() {
        let parsed = sdp::parse_audio_sdp_file(&path)?;
        if let Some(multicast) = parsed.multicast {
            config.rtp_primary_multicast = Some(multicast);
        }
        if let Some(port) = parsed.port {
            config.rtp_primary_bind = format!("0.0.0.0:{port}");
        }
        if let Some(pt) = parsed.payload_type {
            config.rtp_payload_type = Some(pt);
        }
        if let Some(sr) = parsed.sample_rate {
            config.sample_rate = sr;
        }
        if let Some(ch) = parsed.channels {
            config.channels = ch;
        }
        if let Some(enc) = parsed.encoding {
            config.audio_encoding = enc;
        }
        info!(sdp_file = %path, "applied RTP audio settings from SDP");
    }

    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::new(config.rust_log.clone()))
        .json()
        .init();

    info!(stream_id = %config.stream_id, "starting caption gateway");

    let (clock, clock_task) = build_clock(&config)?;

    let (audio_tx, audio_rx) = mpsc::channel(1024);
    let (caption_tx, caption_rx) = mpsc::channel(1024);

    let ingest_cfg = config.clone();
    let stt_cfg = config.clone();

    let ingest_task =
        tokio::spawn(async move { audio_ingest::run(ingest_cfg, clock, audio_tx).await });
    let stt_task = tokio::spawn(async move { stt::run(stt_cfg, audio_rx, caption_tx).await });

    let (tcp_tx, tcp_task) = if config.caption_tcp_enabled {
        let (tx, rx) = mpsc::channel::<CaptionSegment>(1024);
        let out_cfg = config.clone();
        let task = tokio::spawn(async move { caption_output::run(out_cfg, rx).await });
        (Some(tx), Some(task))
    } else {
        (None, None)
    };

    let (anc_tx, anc_task) = if config.anc_rtp_enabled {
        let (tx, rx) = mpsc::channel::<CaptionSegment>(1024);
        let out_cfg = config.clone();
        let task = tokio::spawn(async move { anc_output::run(out_cfg, rx).await });
        (Some(tx), Some(task))
    } else {
        (None, None)
    };

    let mut fanout_rx = caption_rx;
    let fanout_task = tokio::spawn(async move {
        while let Some(segment) = fanout_rx.recv().await {
            if let Some(tx) = &tcp_tx {
                let _ = tx.send(segment.clone()).await;
            }
            if let Some(tx) = &anc_tx {
                let _ = tx.send(segment.clone()).await;
            }
        }
    });

    let nmos_task = if config.nmos_enabled {
        let nmos_cfg = config.clone();
        Some(tokio::spawn(async move { nmos::run(nmos_cfg).await }))
    } else {
        None
    };

    tokio::select! {
        _ = tokio::signal::ctrl_c() => {
            info!("shutdown signal received");
        }
        res = ingest_task => {
            if let Err(err) = res? {
                error!(error = %err, "RTP ingest task exited with error");
            }
        }
        res = stt_task => {
            if let Err(err) = res? {
                error!(error = %err, "STT task exited with error");
            }
        }
        res = fanout_task => {
            if let Err(err) = res {
                error!(error = %err, "caption fanout task exited");
            }
        }
    }

    if let Some(task) = tcp_task {
        task.abort();
    }
    if let Some(task) = anc_task {
        task.abort();
    }
    if let Some(task) = nmos_task {
        task.abort();
    }
    if let Some(task) = clock_task {
        task.abort();
    }

    warn!("caption gateway stopped");
    Ok(())
}
