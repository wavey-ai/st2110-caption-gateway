use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use tokio::time::{sleep, Duration};
use tracing::{info, warn};

use crate::config::Config;

pub trait GatewayClock: Send + Sync {
    fn now_ms(&self) -> u64;
}

pub type SharedClock = Arc<dyn GatewayClock>;

pub struct SystemClock;

impl GatewayClock for SystemClock {
    fn now_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }
}

pub struct OffsetClock {
    offset_ms: Arc<AtomicI64>,
}

impl GatewayClock for OffsetClock {
    fn now_ms(&self) -> u64 {
        let base = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;
        let adjusted = base + self.offset_ms.load(Ordering::Relaxed);
        adjusted.max(0) as u64
    }
}

pub fn build_clock(config: &Config) -> Result<(SharedClock, Option<tokio::task::JoinHandle<()>>)> {
    let mode = config.clock_mode.to_lowercase();
    if mode == "system" {
        return Ok((Arc::new(SystemClock), None));
    }

    let offset_file = config
        .ptp_offset_file
        .clone()
        .context("CLOCK_MODE requires PTP_OFFSET_FILE")?;

    let offset = Arc::new(AtomicI64::new(0));
    let offset_reader = offset.clone();
    let log_offset_file = offset_file.clone();
    let handle = tokio::spawn(async move {
        loop {
            match tokio::fs::read_to_string(&offset_file).await {
                Ok(content) => {
                    if let Ok(v) = content.trim().parse::<i64>() {
                        offset_reader.store(v, Ordering::Relaxed);
                    } else {
                        warn!(path = %offset_file, "failed to parse PTP offset file as i64 ms");
                    }
                }
                Err(err) => {
                    warn!(path = %offset_file, error = %err, "failed reading PTP offset file");
                }
            }
            sleep(Duration::from_secs(1)).await;
        }
    });

    info!(path = %log_offset_file, "clock discipline enabled from PTP offset file");
    Ok((Arc::new(OffsetClock { offset_ms: offset }), Some(handle)))
}
