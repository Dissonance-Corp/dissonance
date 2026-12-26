//! The Cast channel's wire format (CASTV2): each message is a `CastMessage`
//! protobuf behind a 4-byte big-endian length.
//!
//! ```text
//! message CastMessage {
//!   required ProtocolVersion protocol_version = 1;  // CASTV2_1_0 = 0
//!   required string source_id = 2;
//!   required string destination_id = 3;
//!   required string namespace = 4;
//!   required PayloadType payload_type = 5;          // STRING = 0, BINARY = 1
//!   optional string payload_utf8 = 6;
//!   optional bytes payload_binary = 7;
//! }
//! ```
//!
//! (`cast_channel.proto` in Chromium's openscreen.) Seven fields: encoded by
//! hand rather than with a protobuf build step. Only string payloads are sent;
//! binary ones (device authentication) are read and skipped.

/// The receiver drops anything larger (Cast's own limit).
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastMessage {
    pub source: String,
    pub destination: String,
    pub namespace: String,
    /// `None` for a binary payload (never sent by us; ignored when received).
    pub payload: Option<String>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ProtoError {
    #[error("cast message too large ({0} bytes)")]
    TooLarge(usize),
    #[error("malformed cast message")]
    Malformed,
}

impl CastMessage {
    pub fn new(source: &str, destination: &str, namespace: &str, payload: String) -> Self {
        Self { source: source.into(), destination: destination.into(), namespace: namespace.into(), payload: Some(payload) }
    }

    /// The message with its length prefix, ready for the socket.
    pub fn to_frame(&self) -> Result<Vec<u8>, ProtoError> {
        let mut body = Vec::with_capacity(64 + self.payload.as_ref().map_or(0, String::len));
        put_varint_field(&mut body, 1, 0);
        put_bytes_field(&mut body, 2, self.source.as_bytes());
        put_bytes_field(&mut body, 3, self.destination.as_bytes());
        put_bytes_field(&mut body, 4, self.namespace.as_bytes());
        put_varint_field(&mut body, 5, 0);
        put_bytes_field(&mut body, 6, self.payload.as_deref().unwrap_or("").as_bytes());
        if body.len() > MAX_MESSAGE_BYTES {
            return Err(ProtoError::TooLarge(body.len()));
        }
        let mut frame = Vec::with_capacity(4 + body.len());
        frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
        frame.extend_from_slice(&body);
        Ok(frame)
    }

    /// Decodes one message body (without its length prefix).
    pub fn decode(mut buf: &[u8]) -> Result<Self, ProtoError> {
        let mut msg = CastMessage { source: String::new(), destination: String::new(), namespace: String::new(), payload: None };
        let mut binary = false;
        while !buf.is_empty() {
            let key = get_varint(&mut buf)?;
            let (field, wire) = (key >> 3, key & 7);
            match wire {
                0 => {
                    let value = get_varint(&mut buf)?;
                    if field == 5 {
                        binary = value == 1;
                    }
                }
                2 => {
                    let len = usize::try_from(get_varint(&mut buf)?).map_err(|_| ProtoError::Malformed)?;
                    if len > buf.len() {
                        return Err(ProtoError::Malformed);
                    }
                    let (bytes, rest) = buf.split_at(len);
                    buf = rest;
                    let text = || String::from_utf8(bytes.to_vec()).map_err(|_| ProtoError::Malformed);
                    match field {
                        2 => msg.source = text()?,
                        3 => msg.destination = text()?,
                        4 => msg.namespace = text()?,
                        6 => msg.payload = Some(text()?),
                        _ => {}
                    }
                }
                1 => buf = buf.get(8..).ok_or(ProtoError::Malformed)?,
                5 => buf = buf.get(4..).ok_or(ProtoError::Malformed)?,
                _ => return Err(ProtoError::Malformed),
            }
        }
        if binary {
            msg.payload = None;
        }
        Ok(msg)
    }
}

/// The body length a frame header announces; refuses oversized ones before
/// anything is read into memory.
pub fn frame_len(header: [u8; 4]) -> Result<usize, ProtoError> {
    let len = u32::from_be_bytes(header) as usize;
    if len > MAX_MESSAGE_BYTES {
        return Err(ProtoError::TooLarge(len));
    }
    Ok(len)
}

fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn put_varint_field(out: &mut Vec<u8>, field: u64, value: u64) {
    put_varint(out, field << 3);
    put_varint(out, value);
}

fn put_bytes_field(out: &mut Vec<u8>, field: u64, bytes: &[u8]) {
    put_varint(out, (field << 3) | 2);
    put_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn get_varint(buf: &mut &[u8]) -> Result<u64, ProtoError> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = buf.split_first().ok_or(ProtoError::Malformed)?;
        *buf = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(ProtoError::Malformed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The PING every sender sends, byte by byte as the protobuf spec lays it out.
    const PING_FRAME: &[u8] = &[
        0, 0, 0, 84, // length
        0x08, 0x00, // protocol_version = CASTV2_1_0
        0x12, 8, b's', b'e', b'n', b'd', b'e', b'r', b'-', b'0', // source_id
        0x1a, 10, b'r', b'e', b'c', b'e', b'i', b'v', b'e', b'r', b'-', b'0', // destination_id
        0x22, 39, // namespace
        b'u', b'r', b'n', b':', b'x', b'-', b'c', b'a', b's', b't', b':', b'c', b'o', b'm', b'.', b'g', b'o', b'o', b'g', b'l',
        b'e', b'.', b'c', b'a', b's', b't', b'.', b't', b'p', b'.', b'h', b'e', b'a', b'r', b't', b'b', b'e', b'a', b't',
        0x28, 0x00, // payload_type = STRING
        0x32, 15, b'{', b'"', b't', b'y', b'p', b'e', b'"', b':', b'"', b'P', b'I', b'N', b'G', b'"', b'}', // payload_utf8
    ];

    fn ping() -> CastMessage {
        CastMessage::new("sender-0", "receiver-0", "urn:x-cast:com.google.cast.tp.heartbeat", r#"{"type":"PING"}"#.into())
    }

    #[test]
    fn encodes_exactly_like_the_protobuf_reference() {
        assert_eq!(ping().to_frame().unwrap(), PING_FRAME);
    }

    #[test]
    fn decodes_what_it_encodes() {
        let frame = ping().to_frame().unwrap();
        let len = frame_len(frame[..4].try_into().unwrap()).unwrap();
        assert_eq!(len, frame.len() - 4);
        assert_eq!(CastMessage::decode(&frame[4..]).unwrap(), ping());
    }

    #[test]
    fn long_payloads_use_multi_byte_lengths() {
        let msg = CastMessage::new("a", "b", "c", "x".repeat(300));
        let frame = msg.to_frame().unwrap();
        assert_eq!(CastMessage::decode(&frame[4..]).unwrap(), msg);
    }

    #[test]
    fn binary_payloads_and_unknown_fields_are_skipped() {
        let mut body = Vec::new();
        put_varint_field(&mut body, 1, 0);
        put_bytes_field(&mut body, 2, b"receiver-0");
        put_bytes_field(&mut body, 3, b"sender-0");
        put_bytes_field(&mut body, 4, b"urn:x-cast:com.google.cast.tp.deviceauth");
        put_varint_field(&mut body, 5, 1);
        put_bytes_field(&mut body, 7, &[0xff, 0x00, 0x10]);
        put_varint_field(&mut body, 42, 7); // a field from a newer protocol
        let msg = CastMessage::decode(&body).unwrap();
        assert_eq!(msg.namespace, "urn:x-cast:com.google.cast.tp.deviceauth");
        assert_eq!(msg.payload, None);
    }

    #[test]
    fn refuses_oversized_and_truncated_messages() {
        assert_eq!(frame_len(70_000u32.to_be_bytes()), Err(ProtoError::TooLarge(70_000)));
        assert!(CastMessage::new("a", "b", "c", "x".repeat(MAX_MESSAGE_BYTES)).to_frame().is_err());
        assert_eq!(CastMessage::decode(&PING_FRAME[4..PING_FRAME.len() - 3]), Err(ProtoError::Malformed));
        assert_eq!(CastMessage::decode(&[0x12, 0x80]), Err(ProtoError::Malformed));
    }
}
