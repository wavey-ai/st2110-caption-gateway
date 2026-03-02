use std::time::Duration;

use anyhow::{Context, Result};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::sleep;
use tracing::{info, warn};

use crate::config::Config;
use crate::types::CaptionSegment;

fn format_ctrl_a(segment: &CaptionSegment) -> String {
    let text = segment.text.replace('\n', " ").replace('\r', " ");
    format!(
        "\x01{}|{}|{}|{}|{}\r\n",
        segment.stream_id, segment.sequence, segment.start_ms, segment.end_ms, text
    )
}

pub async fn run(config: Config, mut rx: mpsc::Receiver<CaptionSegment>) -> Result<()> {
    info!(caption_out = %config.caption_out, "caption TCP egress starting");

    let mut stream = connect_with_retry(&config.caption_out).await?;
    while let Some(segment) = rx.recv().await {
        let line = format_ctrl_a(&segment);
        if let Err(err) = stream.write_all(line.as_bytes()).await {
            warn!(error = %err, "caption egress write failed; reconnecting");
            stream = connect_with_retry(&config.caption_out).await?;
            stream
                .write_all(line.as_bytes())
                .await
                .context("caption write failed after reconnect")?;
        }
    }

    Ok(())
}

async fn connect_with_retry(addr: &str) -> Result<TcpStream> {
    loop {
        match TcpStream::connect(addr).await {
            Ok(stream) => {
                info!(caption_out = %addr, "caption TCP egress connected");
                return Ok(stream);
            }
            Err(err) => {
                warn!(caption_out = %addr, error = %err, "caption egress connect failed; retrying");
                sleep(Duration::from_secs(2)).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_a_wire_format() {
        let seg = CaptionSegment {
            stream_id: "main".into(),
            sequence: 7,
            start_ms: 1000,
            end_ms: 2200,
            text: "hello\nworld".into(),
            final_segment: true,
        };
        let wire = format_ctrl_a(&seg);
        assert_eq!(wire, "\x01main|7|1000|2200|hello world\r\n");
    }
}
