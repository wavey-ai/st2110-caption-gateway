use clap::Parser;

#[derive(Debug, Clone, Parser)]
#[command(name = "caption-gateway")]
#[command(about = "ST 2110 edge gateway: RTP ingest -> cloud STT websocket -> caption outputs")]
pub struct Config {
    #[arg(long, env = "RUST_LOG", default_value = "info")]
    pub rust_log: String,

    #[arg(long, env = "GATEWAY_STREAM_ID", default_value = "fox-main")]
    pub stream_id: String,

    #[arg(long, env = "RTP_PRIMARY_BIND", default_value = "0.0.0.0:5004")]
    pub rtp_primary_bind: String,

    #[arg(long, env = "RTP_SDP_FILE")]
    pub rtp_sdp_file: Option<String>,

    #[arg(long, env = "RTP_PAYLOAD_TYPE")]
    pub rtp_payload_type: Option<u8>,

    #[arg(long, env = "RTP_PRIMARY_MULTICAST")]
    pub rtp_primary_multicast: Option<String>,

    #[arg(long, env = "RTP_SECONDARY_BIND")]
    pub rtp_secondary_bind: Option<String>,

    #[arg(long, env = "RTP_SECONDARY_MULTICAST")]
    pub rtp_secondary_multicast: Option<String>,

    #[arg(long, env = "STT_WS_URL")]
    pub stt_ws_url: String,

    #[arg(long, env = "STT_TOKEN")]
    pub stt_token: Option<String>,

    #[arg(long, env = "STT_RECONNECT_SECONDS", default_value_t = 2)]
    pub stt_reconnect_seconds: u64,

    #[arg(long, env = "AUDIO_SAMPLE_RATE", default_value_t = 48_000)]
    pub sample_rate: u32,

    #[arg(long, env = "AUDIO_CHANNELS", default_value_t = 2)]
    pub channels: u16,

    #[arg(long, env = "AUDIO_CHANNEL_MAP", default_value = "L,R")]
    pub channel_map: String,

    #[arg(long, env = "AUDIO_ENCODING", default_value = "L16")]
    pub audio_encoding: String,

    #[arg(long, env = "AUDIO_SELECT_CHANNELS", default_value = "")]
    pub audio_select_channels: String,

    #[arg(long, env = "AUDIO_DOWNMIX_TO_MONO", default_value_t = false)]
    pub audio_downmix_to_mono: bool,

    #[arg(long, env = "CLOCK_MODE", default_value = "system")]
    pub clock_mode: String,

    #[arg(long, env = "PTP_OFFSET_FILE")]
    pub ptp_offset_file: Option<String>,

    #[arg(long, env = "CAPTION_SEND_PARTIALS", default_value_t = false)]
    pub caption_send_partials: bool,

    #[arg(long, env = "CAPTION_MAX_CHARS_PER_LINE", default_value_t = 32)]
    pub caption_max_chars_per_line: usize,

    #[arg(long, env = "CAPTION_MAX_LINES", default_value_t = 2)]
    pub caption_max_lines: usize,

    #[arg(long, env = "CAPTION_TCP_ENABLED", default_value_t = true)]
    pub caption_tcp_enabled: bool,

    #[arg(long, env = "CAPTION_OUT", default_value = "127.0.0.1:8023")]
    pub caption_out: String,

    #[arg(long, env = "ANC_RTP_ENABLED", default_value_t = false)]
    pub anc_rtp_enabled: bool,

    #[arg(long, env = "ANC_RTP_BIND", default_value = "0.0.0.0:0")]
    pub anc_rtp_bind: String,

    #[arg(long, env = "ANC_RTP_DEST")]
    pub anc_rtp_dest: Option<String>,

    #[arg(long, env = "ANC_RTP_PAYLOAD_TYPE", default_value_t = 112)]
    pub anc_rtp_payload_type: u8,

    #[arg(long, env = "ANC_RTP_SSRC", default_value_t = 0x1140_3344)]
    pub anc_rtp_ssrc: u32,

    #[arg(long, env = "NMOS_ENABLED", default_value_t = false)]
    pub nmos_enabled: bool,

    #[arg(long, env = "NMOS_REGISTRY")]
    pub nmos_registry: Option<String>,

    #[arg(long, env = "NMOS_NODE_HOST")]
    pub nmos_node_host: Option<String>,

    #[arg(long, env = "NMOS_NODE_PORT", default_value_t = 8080)]
    pub nmos_node_port: u16,

    #[arg(long, env = "NMOS_LABEL", default_value = "Wavey Caption Gateway")]
    pub nmos_label: String,
}

impl Config {
    pub fn selected_channels(&self) -> Vec<usize> {
        self.audio_select_channels
            .split(',')
            .filter_map(|s| {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    return None;
                }
                trimmed.parse::<usize>().ok()
            })
            .collect()
    }
}
