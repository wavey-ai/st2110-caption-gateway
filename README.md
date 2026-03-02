# caption-gateway

Rust on-prem edge gateway for broadcast caption integration:

- RTP audio ingest (`2110-30` transport shape)
- SDP-driven ingest configuration (`m=audio`, `c=IN IP4`, `a=rtpmap`)
- optional dual-path ingest with duplicate suppression (`2022-7` style)
- PCM conditioning for STT (`L16`/`L24`, channel select, optional downmix)
- outbound WebSocket streaming to cloud STT
- automatic STT reconnect with discontinuity signaling
- timed caption egress over TCP/Telnet `CTRL+A`
- optional ANC-over-RTP caption egress (`2110-40` compatible transport path)
- optional NMOS IS-04 registration + heartbeat
- optional clock discipline from external PTP offset feed

## Architecture

1. Primary/secondary RTP audio sockets ingest packets.
2. Gateway deduplicates by `(sequence, timestamp)` and marks path switches.
3. Audio is streamed to cloud STT over secure WebSocket.
4. STT caption segments are fanned out to one or both outputs:
- TCP `CTRL+A` for existing downstream packetizers
- ANC RTP egress for direct caption flow injection

## Run

```bash
cd /Users/jamieb/wavey.ai/caption-gateway
cargo run -- \
  --stt-ws-url wss://stt.example.com/v1/stream \
  --stt-token "$STT_TOKEN" \
  --stream-id primary-audio \
  --rtp-sdp-file /etc/caption-gateway/audio.sdp \
  --rtp-secondary-bind 0.0.0.0:5006 \
  --rtp-secondary-multicast 239.10.10.11 \
  --audio-downmix-to-mono true \
  --audio-select-channels 0,1 \
  --caption-out 10.20.30.40:8023 \
  --anc-rtp-enabled true \
  --anc-rtp-dest 239.20.20.20:6000
```

All flags support env vars (see `src/config.rs`).

## Feature controls

- `CAPTION_TCP_ENABLED=true|false`
- `ANC_RTP_ENABLED=true|false`
- `NMOS_ENABLED=true|false`
- `CLOCK_MODE=system|offset-file`
- `PTP_OFFSET_FILE=/path/to/offset_ms.txt`
- `RTP_SDP_FILE=/path/to/audio.sdp`
- `AUDIO_ENCODING=L16|L24`
- `AUDIO_SELECT_CHANNELS=0,1`
- `AUDIO_DOWNMIX_TO_MONO=true|false`
- `STT_RECONNECT_SECONDS=2`
- `CAPTION_MAX_CHARS_PER_LINE=32`
- `CAPTION_MAX_LINES=2`

## Message contracts

Outbound WebSocket events:

- `start`: stream metadata (`stream_id`, `sample_rate`, `channels`, `channel_map`)
- `audio`: base64 audio + RTP sequence/timestamp + gateway capture time
- `discontinuity`: emitted on RTP path switch/failover

Inbound STT fields consumed:

- `text`
- `start_ms`, `end_ms`
- `sequence` (optional, gateway autogenerates if absent)
- `is_final` or `type = "final"`

TCP caption egress wire format:

- `\x01{stream_id}|{sequence}|{start_ms}|{end_ms}|{text}\r\n`

ANC RTP egress payload:

- RTP header + ST 291-style payload block containing caption text data.
- DID/SDID defaults are set for lab interoperability and should be tuned per downstream decoder.

## NMOS behavior

When enabled, the gateway registers Node/Device/Source/Flow/Sender/Receiver resources at the configured registry and sends periodic health heartbeats.
