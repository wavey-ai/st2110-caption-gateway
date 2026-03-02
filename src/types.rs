use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RtpPath {
    Primary,
    Secondary,
}

#[derive(Debug, Clone)]
pub struct AudioChunk {
    pub sequence: u16,
    pub rtp_timestamp: u32,
    pub capture_time_ms: u64,
    pub payload: Vec<u8>,
    pub path: RtpPath,
    pub discontinuity: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptionSegment {
    pub stream_id: String,
    pub sequence: u64,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    pub final_segment: bool,
}
