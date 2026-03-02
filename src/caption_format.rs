use crate::config::Config;

pub fn normalize_for_output(input: &str, config: &Config) -> String {
    let collapsed = input
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string();

    if collapsed.is_empty() {
        return collapsed;
    }

    let width = config.caption_max_chars_per_line.max(1);
    let max_lines = config.caption_max_lines.max(1);

    let mut lines = Vec::new();
    let mut current = String::new();

    for word in collapsed.split(' ') {
        let next_len = if current.is_empty() {
            word.len()
        } else {
            current.len() + 1 + word.len()
        };

        if next_len <= width {
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        } else {
            if !current.is_empty() {
                lines.push(current);
                current = String::new();
                if lines.len() == max_lines {
                    break;
                }
            }
            if word.len() > width {
                lines.push(word.chars().take(width).collect());
                if lines.len() == max_lines {
                    break;
                }
            } else {
                current.push_str(word);
            }
        }
    }

    if lines.len() < max_lines && !current.is_empty() {
        lines.push(current);
    }

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn cfg() -> Config {
        Config {
            rust_log: "info".to_string(),
            stream_id: "s".to_string(),
            rtp_primary_bind: "0.0.0.0:5004".to_string(),
            rtp_sdp_file: None,
            rtp_payload_type: None,
            rtp_primary_multicast: None,
            rtp_secondary_bind: None,
            rtp_secondary_multicast: None,
            stt_ws_url: "ws://localhost".to_string(),
            stt_token: None,
            stt_reconnect_seconds: 1,
            sample_rate: 48000,
            channels: 2,
            channel_map: "L,R".to_string(),
            audio_encoding: "L16".to_string(),
            audio_select_channels: "".to_string(),
            audio_downmix_to_mono: false,
            clock_mode: "system".to_string(),
            ptp_offset_file: None,
            caption_send_partials: false,
            caption_max_chars_per_line: 10,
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
    fn wraps_text() {
        let out = normalize_for_output("hello world from fox", &cfg());
        assert_eq!(out, "hello\nworld from");
    }
}
