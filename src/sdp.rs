use anyhow::{Context, Result};

#[derive(Debug, Clone, Default)]
pub struct SdpAudio {
    pub multicast: Option<String>,
    pub port: Option<u16>,
    pub payload_type: Option<u8>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u16>,
    pub encoding: Option<String>,
}

pub fn parse_audio_sdp(contents: &str) -> SdpAudio {
    let mut out = SdpAudio::default();

    for line in contents.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("c=IN IP4 ") {
            let addr = rest.split('/').next().unwrap_or(rest).trim();
            if !addr.is_empty() {
                out.multicast = Some(addr.to_string());
            }
        }

        if let Some(rest) = line.strip_prefix("m=audio ") {
            let mut parts = rest.split_whitespace();
            if let Some(port) = parts.next().and_then(|v| v.parse::<u16>().ok()) {
                out.port = Some(port);
            }
            let pt = parts.nth(1).and_then(|v| v.parse::<u8>().ok());
            if pt.is_some() {
                out.payload_type = pt;
            }
        }

        if let Some(rest) = line.strip_prefix("a=rtpmap:") {
            let mut parts = rest.split_whitespace();
            let pt = parts.next().and_then(|v| v.parse::<u8>().ok());
            let map = parts.next().unwrap_or_default();
            let mut m = map.split('/');
            let enc = m.next().unwrap_or_default();
            let sr = m.next().and_then(|v| v.parse::<u32>().ok());
            let ch = m.next().and_then(|v| v.parse::<u16>().ok()).or(Some(1));

            if let Some(v) = pt {
                out.payload_type = Some(v);
            }
            if !enc.is_empty() {
                out.encoding = Some(enc.to_string());
            }
            if let Some(v) = sr {
                out.sample_rate = Some(v);
            }
            if let Some(v) = ch {
                out.channels = Some(v);
            }
        }
    }

    out
}

pub fn parse_audio_sdp_file(path: &str) -> Result<SdpAudio> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read SDP file at {path}"))?;
    Ok(parse_audio_sdp(&content))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_audio_fields() {
        let sdp = "v=0\n
a=rtpmap:97 L24/48000/2\n
m=audio 5004 RTP/AVP 97\n
c=IN IP4 239.10.10.10/32\n";
        let parsed = parse_audio_sdp(sdp);
        assert_eq!(parsed.port, Some(5004));
        assert_eq!(parsed.payload_type, Some(97));
        assert_eq!(parsed.sample_rate, Some(48000));
        assert_eq!(parsed.channels, Some(2));
        assert_eq!(parsed.encoding.as_deref(), Some("L24"));
        assert_eq!(parsed.multicast.as_deref(), Some("239.10.10.10"));
    }
}
