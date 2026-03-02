use anyhow::{Context, Result};
use reqwest::Client;
use serde_json::json;
use tokio::time::{sleep, Duration};
use tracing::{info, warn};
use uuid::Uuid;

use crate::config::Config;

pub async fn run(config: Config) -> Result<()> {
    let registry = config
        .nmos_registry
        .clone()
        .context("NMOS_ENABLED requires NMOS_REGISTRY")?
        .trim_end_matches('/')
        .to_string();
    let host = config
        .nmos_node_host
        .clone()
        .context("NMOS_ENABLED requires NMOS_NODE_HOST")?;

    let node_id = Uuid::new_v4().to_string();
    let device_id = Uuid::new_v4().to_string();
    let source_id = Uuid::new_v4().to_string();
    let flow_id = Uuid::new_v4().to_string();
    let sender_id = Uuid::new_v4().to_string();
    let receiver_id = Uuid::new_v4().to_string();

    let client = Client::builder().build()?;

    register_resource(
        &client,
        &registry,
        "node",
        json!({
            "id": node_id,
            "version": "1:0",
            "label": config.nmos_label,
            "description": "Wavey caption gateway node",
            "href": format!("http://{}:{}", host, config.nmos_node_port),
            "api": {"versions": ["v1.3"], "endpoints": [{"host": host, "port": config.nmos_node_port, "protocol": "http"}]},
            "caps": {},
            "services": [],
            "clocks": [{"name": "clk0", "ref_type": "internal"}],
            "interfaces": [{"name": "eth0", "chassis_id": null, "port_id": "eth0"}],
        }),
    )
    .await?;

    register_resource(
        &client,
        &registry,
        "device",
        json!({
            "id": device_id,
            "version": "1:0",
            "label": "Caption Gateway Device",
            "type": "urn:x-nmos:device:generic",
            "node_id": node_id,
            "senders": [sender_id],
            "receivers": [receiver_id],
            "controls": [],
        }),
    )
    .await?;

    register_resource(
        &client,
        &registry,
        "source",
        json!({
            "id": source_id,
            "version": "1:0",
            "label": "Gateway Audio Source",
            "description": "RTP audio ingress",
            "format": "urn:x-nmos:format:audio",
            "caps": {},
            "tags": {},
            "device_id": device_id,
            "clock_name": "clk0",
            "channels": [{"label": "L"}, {"label": "R"}],
        }),
    )
    .await?;

    register_resource(
        &client,
        &registry,
        "flow",
        json!({
            "id": flow_id,
            "version": "1:0",
            "label": "Caption ANC Flow",
            "description": "Caption ANC RTP flow",
            "format": "urn:x-nmos:format:data",
            "source_id": source_id,
            "device_id": device_id,
            "media_type": "video/smpte291",
            "parents": [],
        }),
    )
    .await?;

    register_resource(
        &client,
        &registry,
        "sender",
        json!({
            "id": sender_id,
            "version": "1:0",
            "label": "Caption Sender",
            "description": "Gateway caption RTP sender",
            "flow_id": flow_id,
            "transport": "urn:x-nmos:transport:rtp.mcast",
            "device_id": device_id,
            "manifest_href": null,
            "interface_bindings": ["eth0"],
            "subscription": {"receiver_id": null, "active": false},
        }),
    )
    .await?;

    register_resource(
        &client,
        &registry,
        "receiver",
        json!({
            "id": receiver_id,
            "version": "1:0",
            "label": "Audio Receiver",
            "description": "Gateway RTP audio receiver",
            "format": "urn:x-nmos:format:audio",
            "caps": {"media_types": ["audio/L24", "audio/L16"]},
            "transport": "urn:x-nmos:transport:rtp.mcast",
            "device_id": device_id,
            "interface_bindings": ["eth0"],
            "subscription": {"sender_id": null, "active": false},
        }),
    )
    .await?;

    info!(registry = %registry, node_id = %node_id, "NMOS resources registered");

    loop {
        let health_url = format!(
            "{}/x-nmos/registration/v1.3/health/nodes/{}",
            registry, node_id
        );

        let result = client
            .post(&health_url)
            .send()
            .await
            .and_then(|r| r.error_for_status());

        if let Err(err) = result {
            warn!(error = %err, "NMOS health heartbeat failed");
        }
        sleep(Duration::from_secs(5)).await;
    }
}

async fn register_resource(
    client: &Client,
    registry: &str,
    kind: &str,
    data: serde_json::Value,
) -> Result<()> {
    let url = format!("{}/x-nmos/registration/v1.3/resource", registry);
    client
        .post(&url)
        .json(&json!({ "type": kind, "data": data }))
        .send()
        .await
        .with_context(|| format!("failed NMOS register POST for {kind}"))?
        .error_for_status()
        .with_context(|| format!("NMOS registry rejected {kind} resource"))?;
    Ok(())
}
