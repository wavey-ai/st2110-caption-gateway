use crate::config::Config;

pub fn transform(payload: &[u8], config: &Config) -> Vec<u8> {
    let encoding = config.audio_encoding.to_uppercase();
    let selected = config.selected_channels();

    match encoding.as_str() {
        "L16" | "L16BE" => transform_l16be(
            payload,
            config.channels as usize,
            &selected,
            config.audio_downmix_to_mono,
        ),
        "L24" | "L24BE" => transform_l24be_to_l16le(
            payload,
            config.channels as usize,
            &selected,
            config.audio_downmix_to_mono,
        ),
        _ => payload.to_vec(),
    }
}

fn selected_indices(total_channels: usize, selected: &[usize]) -> Vec<usize> {
    if selected.is_empty() {
        return (0..total_channels).collect();
    }
    selected
        .iter()
        .copied()
        .filter(|c| *c < total_channels)
        .collect()
}

fn transform_l16be(payload: &[u8], channels: usize, selected: &[usize], downmix: bool) -> Vec<u8> {
    if channels == 0 || payload.len() < 2 {
        return Vec::new();
    }

    let channel_indices = selected_indices(channels, selected);
    if channel_indices.is_empty() {
        return Vec::new();
    }

    let bytes_per_frame = channels * 2;
    if bytes_per_frame == 0 {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(payload.len());
    for frame in payload.chunks_exact(bytes_per_frame) {
        if downmix {
            let mut sum: i32 = 0;
            for ch in &channel_indices {
                let off = ch * 2;
                let sample = i16::from_be_bytes([frame[off], frame[off + 1]]) as i32;
                sum += sample;
            }
            let avg = (sum / channel_indices.len() as i32) as i16;
            out.extend_from_slice(&avg.to_le_bytes());
        } else {
            for ch in &channel_indices {
                let off = ch * 2;
                let sample = i16::from_be_bytes([frame[off], frame[off + 1]]);
                out.extend_from_slice(&sample.to_le_bytes());
            }
        }
    }

    out
}

fn read_i24_be(sample: &[u8]) -> i32 {
    let sign = if (sample[0] & 0x80) != 0 { 0xff } else { 0x00 };
    i32::from_be_bytes([sign, sample[0], sample[1], sample[2]])
}

fn transform_l24be_to_l16le(
    payload: &[u8],
    channels: usize,
    selected: &[usize],
    downmix: bool,
) -> Vec<u8> {
    if channels == 0 || payload.len() < 3 {
        return Vec::new();
    }

    let channel_indices = selected_indices(channels, selected);
    if channel_indices.is_empty() {
        return Vec::new();
    }

    let bytes_per_frame = channels * 3;
    let mut out = Vec::with_capacity(payload.len() / 3 * 2);

    for frame in payload.chunks_exact(bytes_per_frame) {
        if downmix {
            let mut sum: i64 = 0;
            for ch in &channel_indices {
                let off = ch * 3;
                let sample24 = read_i24_be(&frame[off..off + 3]);
                sum += sample24 as i64;
            }
            let avg24 = (sum / channel_indices.len() as i64) as i32;
            let sample16 = (avg24 >> 8) as i16;
            out.extend_from_slice(&sample16.to_le_bytes());
        } else {
            for ch in &channel_indices {
                let off = ch * 3;
                let sample24 = read_i24_be(&frame[off..off + 3]);
                let sample16 = (sample24 >> 8) as i16;
                out.extend_from_slice(&sample16.to_le_bytes());
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn base_config() -> Config {
        Config {
            rust_log: "info".to_string(),
            stream_id: "test".to_string(),
            rtp_primary_bind: "0.0.0.0:5004".to_string(),
            rtp_sdp_file: None,
            rtp_payload_type: None,
            rtp_primary_multicast: None,
            rtp_secondary_bind: None,
            rtp_secondary_multicast: None,
            stt_ws_url: "ws://localhost".to_string(),
            stt_token: None,
            stt_reconnect_seconds: 1,
            sample_rate: 48_000,
            channels: 2,
            channel_map: "L,R".to_string(),
            audio_encoding: "L16".to_string(),
            audio_select_channels: "".to_string(),
            audio_downmix_to_mono: false,
            clock_mode: "system".to_string(),
            ptp_offset_file: None,
            caption_send_partials: false,
            caption_max_chars_per_line: 32,
            caption_max_lines: 2,
            caption_tcp_enabled: true,
            caption_out: "127.0.0.1:8023".to_string(),
            anc_rtp_enabled: false,
            anc_rtp_bind: "0.0.0.0:0".to_string(),
            anc_rtp_dest: None,
            anc_rtp_payload_type: 112,
            anc_rtp_ssrc: 0,
            nmos_enabled: false,
            nmos_registry: None,
            nmos_node_host: None,
            nmos_node_port: 8080,
            nmos_label: "n".to_string(),
        }
    }

    #[test]
    fn downmix_l16_to_mono() {
        let mut cfg = base_config();
        cfg.audio_downmix_to_mono = true;
        let payload = [0x00, 0x0a, 0x00, 0x06];
        let out = transform(&payload, &cfg);
        assert_eq!(out, 8i16.to_le_bytes());
    }
}
