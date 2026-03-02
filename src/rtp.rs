use thiserror::Error;

#[derive(Debug, Error)]
pub enum RtpParseError {
    #[error("packet too short")]
    TooShort,
    #[error("unsupported RTP version: {0}")]
    UnsupportedVersion(u8),
    #[error("invalid RTP extension")]
    InvalidExtension,
}

#[derive(Debug, Clone, Copy)]
pub struct RtpView<'a> {
    pub payload_type: u8,
    pub sequence: u16,
    pub timestamp: u32,
    pub payload: &'a [u8],
}

pub fn parse_rtp(packet: &[u8]) -> Result<RtpView<'_>, RtpParseError> {
    if packet.len() < 12 {
        return Err(RtpParseError::TooShort);
    }

    let version = packet[0] >> 6;
    if version != 2 {
        return Err(RtpParseError::UnsupportedVersion(version));
    }

    let cc = (packet[0] & 0x0f) as usize;
    let has_extension = (packet[0] & 0x10) != 0;

    let mut offset = 12 + cc * 4;
    if packet.len() < offset {
        return Err(RtpParseError::TooShort);
    }

    if has_extension {
        if packet.len() < offset + 4 {
            return Err(RtpParseError::InvalidExtension);
        }
        let ext_len_words = u16::from_be_bytes([packet[offset + 2], packet[offset + 3]]) as usize;
        offset += 4 + ext_len_words * 4;
        if packet.len() < offset {
            return Err(RtpParseError::InvalidExtension);
        }
    }

    let payload_type = packet[1] & 0x7f;
    let marker = (packet[1] & 0x80) != 0;
    let sequence = u16::from_be_bytes([packet[2], packet[3]]);
    let timestamp = u32::from_be_bytes([packet[4], packet[5], packet[6], packet[7]]);

    let mut payload = &packet[offset..];
    if (packet[0] & 0x20) != 0 {
        if payload.is_empty() {
            return Err(RtpParseError::TooShort);
        }
        let padding = *payload.last().unwrap_or(&0) as usize;
        if padding > payload.len() {
            return Err(RtpParseError::TooShort);
        }
        payload = &payload[..payload.len() - padding];
    }

    if marker && payload.is_empty() {
        return Err(RtpParseError::TooShort);
    }

    Ok(RtpView {
        payload_type,
        sequence,
        timestamp,
        payload,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_packet() {
        let mut packet = vec![0u8; 12];
        packet[0] = 0x80;
        packet[1] = 96;
        packet[2] = 0x12;
        packet[3] = 0x34;
        packet[4] = 0x00;
        packet[5] = 0x00;
        packet[6] = 0x00;
        packet[7] = 0x10;
        packet.extend_from_slice(&[1, 2, 3, 4]);

        let view = parse_rtp(&packet).expect("packet should parse");
        assert_eq!(view.payload_type, 96);
        assert_eq!(view.sequence, 0x1234);
        assert_eq!(view.timestamp, 0x10);
        assert_eq!(view.payload, &[1, 2, 3, 4]);
    }
}
