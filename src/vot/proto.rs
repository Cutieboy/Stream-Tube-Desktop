//! Offline protobuf wire codec and HMAC primitive for VOT.
//! No network access or embedded credentials are present in this module.

use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtoError {
    Truncated,
    VarintOverflow,
    InvalidTag,
    InvalidWireType(u8),
    LengthOverflow,
    InvalidUtf8,
    WrongWireType {
        field: u32,
        expected: u8,
        actual: u8,
    },
}
impl std::fmt::Display for ProtoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated => write!(f, "truncated protobuf message"),
            Self::VarintOverflow => write!(f, "protobuf varint overflow"),
            Self::InvalidTag => write!(f, "invalid protobuf field tag"),
            Self::InvalidWireType(wire) => write!(f, "invalid protobuf wire type {wire}"),
            Self::LengthOverflow => write!(f, "protobuf length overflow"),
            Self::InvalidUtf8 => write!(f, "invalid UTF-8 in protobuf string"),
            Self::WrongWireType {
                field,
                expected,
                actual,
            } => {
                write!(
                    f,
                    "protobuf field {field} has wire type {actual}, expected {expected}"
                )
            }
        }
    }
}
impl std::error::Error for ProtoError {}

type Result<T> = std::result::Result<T, ProtoError>;

fn varint(mut v: u64, out: &mut Vec<u8>) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}
fn key(field: u32, wire: u8, out: &mut Vec<u8>) {
    varint((u64::from(field) << 3) | u64::from(wire), out);
}
fn bytes(field: u32, value: &[u8], out: &mut Vec<u8>) {
    key(field, 2, out);
    varint(value.len() as u64, out);
    out.extend_from_slice(value);
}
fn string(field: u32, value: &str, out: &mut Vec<u8>) {
    if !value.is_empty() {
        bytes(field, value.as_bytes(), out);
    }
}
fn boolean(field: u32, value: bool, out: &mut Vec<u8>) {
    if value {
        key(field, 0, out);
        varint(1, out);
    }
}
fn int32(field: u32, value: i32, out: &mut Vec<u8>) {
    if value != 0 {
        key(field, 0, out);
        varint(value as i64 as u64, out);
    }
}
fn double(field: u32, value: f64, out: &mut Vec<u8>) {
    if value != 0.0 {
        key(field, 1, out);
        out.extend_from_slice(&value.to_le_bytes());
    }
}

struct Reader<'a> {
    b: &'a [u8],
    p: usize,
}
impl<'a> Reader<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self { b, p: 0 }
    }
    fn varint(&mut self) -> Result<u64> {
        let mut v = 0u64;
        for i in 0..10 {
            let x = *self.b.get(self.p).ok_or(ProtoError::Truncated)?;
            self.p += 1;
            if i == 9 && x > 1 {
                return Err(ProtoError::VarintOverflow);
            }
            v |= u64::from(x & 0x7f) << (i * 7);
            if x & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(ProtoError::VarintOverflow)
    }
    fn next(&mut self) -> Result<Option<(u32, u8)>> {
        if self.p == self.b.len() {
            return Ok(None);
        }
        let k = self.varint()?;
        let f = (k >> 3) as u32;
        let w = (k & 7) as u8;
        if f == 0 || k >> 3 > 0x1fff_ffff {
            return Err(ProtoError::InvalidTag);
        }
        if !matches!(w, 0 | 1 | 2 | 5) {
            return Err(ProtoError::InvalidWireType(w));
        }
        Ok(Some((f, w)))
    }
    fn expect(f: u32, got: u8, want: u8) -> Result<()> {
        if got == want {
            Ok(())
        } else {
            Err(ProtoError::WrongWireType {
                field: f,
                expected: want,
                actual: got,
            })
        }
    }
    fn slice(&mut self) -> Result<&'a [u8]> {
        let n = usize::try_from(self.varint()?).map_err(|_| ProtoError::LengthOverflow)?;
        let end = self.p.checked_add(n).ok_or(ProtoError::LengthOverflow)?;
        let s = self.b.get(self.p..end).ok_or(ProtoError::Truncated)?;
        self.p = end;
        Ok(s)
    }
    fn text(&mut self) -> Result<String> {
        String::from_utf8(self.slice()?.to_vec()).map_err(|_| ProtoError::InvalidUtf8)
    }
    fn f64(&mut self) -> Result<f64> {
        let end = self.p.checked_add(8).ok_or(ProtoError::LengthOverflow)?;
        let a: [u8; 8] = self
            .b
            .get(self.p..end)
            .ok_or(ProtoError::Truncated)?
            .try_into()
            .map_err(|_| ProtoError::Truncated)?;
        self.p = end;
        Ok(f64::from_le_bytes(a))
    }
    fn skip(&mut self, w: u8) -> Result<()> {
        match w {
            0 => {
                self.varint()?;
            }
            1 => {
                self.advance(8)?;
            }
            2 => {
                self.slice()?;
            }
            5 => {
                self.advance(4)?;
            }
            x => return Err(ProtoError::InvalidWireType(x)),
        }
        Ok(())
    }
    fn advance(&mut self, n: usize) -> Result<()> {
        self.p = self.p.checked_add(n).ok_or(ProtoError::LengthOverflow)?;
        if self.p > self.b.len() {
            Err(ProtoError::Truncated)
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionRequest {
    pub uuid: String,
    pub module: String,
}
impl SessionRequest {
    pub fn encode(&self) -> Vec<u8> {
        let mut o = vec![];
        string(1, &self.uuid, &mut o);
        string(2, &self.module, &mut o);
        o
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionResponse {
    pub secret_key: String,
    pub expires: i32,
}
pub fn decode_session_response(b: &[u8]) -> Result<SessionResponse> {
    let mut r = Reader::new(b);
    let mut o = SessionResponse::default();
    while let Some((f, w)) = r.next()? {
        match f {
            1 => {
                Reader::expect(f, w, 2)?;
                o.secret_key = r.text()?;
            }
            2 => {
                Reader::expect(f, w, 0)?;
                o.expires = r.varint()? as i32;
            }
            _ => r.skip(w)?,
        }
    }
    Ok(o)
}

#[derive(Clone, Debug, PartialEq)]
pub struct TranslationHelp {
    pub target: String,
    pub target_url: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct TranslationRequest {
    pub url: String,
    pub device_id: Option<String>,
    pub first_request: bool,
    pub duration: f64,
    pub unknown0: bool,
    pub language: String,
    pub force_source_lang: bool,
    pub unknown1: bool,
    pub translation_help: Vec<TranslationHelp>,
    pub was_stream: bool,
    pub response_language: String,
    pub unknown2: bool,
    pub config_version: i32,
    pub bypass_cache: bool,
    pub use_lively_voice: bool,
    pub video_title: String,
}
impl TranslationRequest {
    pub fn encode(&self) -> Vec<u8> {
        let mut o = vec![];
        string(3, &self.url, &mut o);
        if let Some(v) = &self.device_id {
            string(4, v, &mut o);
        }
        boolean(5, self.first_request, &mut o);
        double(6, self.duration, &mut o);
        boolean(7, self.unknown0, &mut o);
        string(8, &self.language, &mut o);
        boolean(9, self.force_source_lang, &mut o);
        boolean(10, self.unknown1, &mut o);
        for h in &self.translation_help {
            let mut n = vec![];
            string(1, &h.target, &mut n);
            string(2, &h.target_url, &mut n);
            bytes(11, &n, &mut o);
        }
        boolean(13, self.was_stream, &mut o);
        string(14, &self.response_language, &mut o);
        boolean(15, self.unknown2, &mut o);
        int32(16, self.config_version, &mut o);
        boolean(17, self.bypass_cache, &mut o);
        boolean(18, self.use_lively_voice, &mut o);
        string(19, &self.video_title, &mut o);
        o
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TranslationResponse {
    pub url: Option<String>,
    pub duration: Option<f64>,
    pub status: i32,
    pub remaining_time: Option<i32>,
    pub unknown0: Option<i32>,
    pub translation_id: String,
    pub language: Option<String>,
    pub message: Option<String>,
    pub is_lively_voice: bool,
    pub allow_to_translate_video: Option<bool>,
    pub should_retry: Option<i32>,
    pub unknown3: Option<i32>,
}
pub fn decode_translation_response(b: &[u8]) -> Result<TranslationResponse> {
    let mut r = Reader::new(b);
    let mut o = TranslationResponse::default();
    while let Some((f, w)) = r.next()? {
        match f {
            1 => {
                Reader::expect(f, w, 2)?;
                o.url = Some(r.text()?);
            }
            2 => {
                Reader::expect(f, w, 1)?;
                o.duration = Some(r.f64()?);
            }
            4 => {
                Reader::expect(f, w, 0)?;
                o.status = r.varint()? as i32;
            }
            5 => {
                Reader::expect(f, w, 0)?;
                o.remaining_time = Some(r.varint()? as i32);
            }
            6 => {
                Reader::expect(f, w, 0)?;
                o.unknown0 = Some(r.varint()? as i32);
            }
            7 => {
                Reader::expect(f, w, 2)?;
                o.translation_id = r.text()?;
            }
            8 => {
                Reader::expect(f, w, 2)?;
                o.language = Some(r.text()?);
            }
            9 => {
                Reader::expect(f, w, 2)?;
                o.message = Some(r.text()?);
            }
            10 => {
                Reader::expect(f, w, 0)?;
                o.is_lively_voice = r.varint()? != 0;
            }
            11 => {
                Reader::expect(f, w, 0)?;
                o.allow_to_translate_video = Some(r.varint()? != 0);
            }
            12 => {
                Reader::expect(f, w, 0)?;
                o.should_retry = Some(r.varint()? as i32);
            }
            13 => {
                Reader::expect(f, w, 0)?;
                o.unknown3 = Some(r.varint()? as i32);
            }
            _ => r.skip(w)?,
        }
    }
    Ok(o)
}

#[derive(Clone, Debug, PartialEq)]
pub struct CacheRequest {
    pub url: String,
    pub duration: f64,
    pub language: String,
    pub response_language: String,
}

impl CacheRequest {
    pub fn encode(&self) -> Vec<u8> {
        let mut o = vec![];
        string(1, &self.url, &mut o);
        // Field 2 is IEEE 754 double (wire type 1).
        if self.duration != 0.0 {
            key(2, 1, &mut o);
            o.extend_from_slice(&self.duration.to_le_bytes());
        }
        string(3, &self.language, &mut o);
        string(4, &self.response_language, &mut o);
        o
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheItem {
    /// Per upstream `FOSWLY/vot.js` `yandex.proto`:
    /// 0 = finished, 2 = waiting, 3 = error.
    pub status: i32,
    pub remaining_time: Option<i32>,
    pub message: Option<String>,
    pub unknown0: Option<i32>,
    pub flags: Vec<i32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheResponse {
    pub default: Option<CacheItem>,
    pub cloning: Option<CacheItem>,
}

fn decode_cache_item(b: &[u8]) -> Result<CacheItem> {
    let mut r = Reader::new(b);
    let mut o = CacheItem::default();
    while let Some((f, w)) = r.next()? {
        match f {
            1 => {
                Reader::expect(f, w, 0)?;
                o.status = r.varint()? as i32;
            }
            2 => {
                Reader::expect(f, w, 0)?;
                o.remaining_time = Some(r.varint()? as i32);
            }
            3 => {
                Reader::expect(f, w, 2)?;
                o.message = Some(r.text()?);
            }
            4 => {
                Reader::expect(f, w, 0)?;
                o.unknown0 = Some(r.varint()? as i32);
            }
            5 => match w {
                0 => o.flags.push(r.varint()? as i32),
                2 => {
                    let slice = r.slice()?;
                    let mut inner = Reader::new(slice);
                    while inner.p < inner.b.len() {
                        o.flags.push(inner.varint()? as i32);
                    }
                }
                other => {
                    return Err(ProtoError::WrongWireType {
                        field: f,
                        expected: 0,
                        actual: other,
                    });
                }
            },
            _ => r.skip(w)?,
        }
    }
    Ok(o)
}

pub fn decode_cache_response(b: &[u8]) -> Result<CacheResponse> {
    let mut r = Reader::new(b);
    let mut o = CacheResponse::default();
    while let Some((f, w)) = r.next()? {
        match f {
            1 => {
                Reader::expect(f, w, 2)?;
                o.default = Some(decode_cache_item(r.slice()?)?);
            }
            2 => {
                Reader::expect(f, w, 2)?;
                o.cloning = Some(decode_cache_item(r.slice()?)?);
            }
            _ => r.skip(w)?,
        }
    }
    Ok(o)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartialAudioBuffer {
    pub chunk_id: i32,
    pub audio_file: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkAudioInfo {
    pub audio_buffer: PartialAudioBuffer,
    pub audio_parts_length: i32,
    pub file_id: String,
    pub version: i32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SingleAudioInfo {
    pub file_id: String,
    pub audio_file: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioRequest {
    pub translation_id: String,
    pub url: String,
    pub partial_audio_info: Option<ChunkAudioInfo>,
    pub audio_info: Option<SingleAudioInfo>,
}
impl AudioRequest {
    pub fn encode(&self) -> Vec<u8> {
        let mut o = vec![];
        string(1, &self.translation_id, &mut o);
        string(2, &self.url, &mut o);
        if let Some(i) = &self.partial_audio_info {
            let mut b = vec![];
            int32(1, i.audio_buffer.chunk_id, &mut b);
            bytes(2, &i.audio_buffer.audio_file, &mut b);
            let mut c = vec![];
            bytes(1, &b, &mut c);
            int32(2, i.audio_parts_length, &mut c);
            string(3, &i.file_id, &mut c);
            int32(4, i.version, &mut c);
            bytes(4, &c, &mut o);
        }
        if let Some(i) = &self.audio_info {
            let mut a = vec![];
            string(1, &i.file_id, &mut a);
            bytes(2, &i.audio_file, &mut a);
            bytes(6, &a, &mut o);
        }
        o
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AudioResponse {
    pub status: i32,
    pub remaining_chunks: Vec<String>,
}
pub fn decode_audio_response(b: &[u8]) -> Result<AudioResponse> {
    let mut r = Reader::new(b);
    let mut o = AudioResponse::default();
    while let Some((f, w)) = r.next()? {
        match f {
            1 => {
                Reader::expect(f, w, 0)?;
                o.status = r.varint()? as i32;
            }
            2 => {
                Reader::expect(f, w, 2)?;
                o.remaining_chunks.push(r.text()?);
            }
            _ => r.skip(w)?,
        }
    }
    Ok(o)
}

/// RFC 2104 HMAC-SHA256; key material is supplied by caller and never stored here.
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    const N: usize = 64;
    let mut k = [0u8; N];
    if key.len() > N {
        let h = Sha256::digest(key);
        k[..h.len()].copy_from_slice(&h);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut i = [0x36u8; N];
    let mut o = [0x5cu8; N];
    for n in 0..N {
        i[n] ^= k[n];
        o[n] ^= k[n];
    }
    let mut inner = Sha256::new();
    inner.update(i);
    inner.update(data);
    let d = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(o);
    outer.update(d);
    outer.finalize().into()
}

/// Session material returned by Yandex's /session/create endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SigningSession {
    pub uuid: String,
    pub secret_key: String,
}

/// Headers for the initial session-creation POST.
pub fn session_create_headers(client_key: &[u8], body: &[u8]) -> Vec<(String, String)> {
    vec![("Vtrans-Signature".into(), hmac_hex(client_key, body))]
}

/// Yandex Vtrans request signatures. The key is injected by the caller so tests
/// can use deterministic fixtures and no credential is stored in this module.
pub fn vtrans_headers(
    client_key: &[u8],
    session: &SigningSession,
    component_version: &str,
    path: &str,
    body: &[u8],
) -> Vec<(String, String)> {
    let token = format!("{}:{}:{}", session.uuid, path, component_version);
    let token_signature = hmac_hex(client_key, token.as_bytes());
    vec![
        ("Vtrans-Signature".into(), hmac_hex(client_key, body)),
        ("Sec-Vtrans-Sk".into(), session.secret_key.clone()),
        (
            "Sec-Vtrans-Token".into(),
            format!("{token_signature}:{token}"),
        ),
    ]
}

fn hmac_hex(key: &[u8], data: &[u8]) -> String {
    let digest = hmac_sha256(key, data);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn yandex_vtrans_headers_match_hmac_and_token_format() {
        let body = [0x0a, 0x01, b'x'];
        let session = SigningSession {
            uuid: "ABCDEF0123456789ABCDEF0123456789".into(),
            secret_key: "session-fixture".into(),
        };
        let headers = vtrans_headers(
            b"unit-test-key",
            &session,
            "26.11.1.1124",
            "/video-translation/audio",
            &body,
        );
        assert_eq!(
            headers,
            vec![
                (
                    "Vtrans-Signature".into(),
                    "f34ff15caf00ee753410ad04032da5fd084a2e705a2efc360b123145b48c57dd".into()
                ),
                ("Sec-Vtrans-Sk".into(), "session-fixture".into()),
                (
                    "Sec-Vtrans-Token".into(),
                    "e6e7f4c48d9ca13ab22de4c714e45e6d0221672dd1304fd393ae6d30a8a5b84d:ABCDEF0123456789ABCDEF0123456789:/video-translation/audio:26.11.1.1124".into()
                )
            ]
        );
    }

    #[test]
    fn session_request_matches_schema_wire_bytes() {
        let b = SessionRequest {
            uuid: "A".into(),
            module: "video-translation".into(),
        }
        .encode();
        assert_eq!(
            b,
            [
                0x0a, 0x01, b'A', 0x12, 0x11, b'v', b'i', b'd', b'e', b'o', b'-', b't', b'r', b'a',
                b'n', b's', b'l', b'a', b't', b'i', b'o', b'n'
            ]
        );
    }
    #[test]
    fn session_response_decodes_and_skips_unknown() {
        assert_eq!(
            decode_session_response(&[0x0a, 1, b'k', 0x10, 0x3c, 0x18, 1]).unwrap(),
            SessionResponse {
                secret_key: "k".into(),
                expires: 60
            }
        );
    }
    #[test]
    fn translation_request_emits_expected_field_numbers_and_wire_types() {
        let q = TranslationRequest {
            url: "u".into(),
            device_id: Some("d".into()),
            first_request: true,
            duration: 1.5,
            unknown0: true,
            language: "auto".into(),
            force_source_lang: true,
            unknown1: false,
            translation_help: vec![TranslationHelp {
                target: "video_file_url".into(),
                target_url: "https://example.invalid".into(),
            }],
            was_stream: false,
            response_language: "ru".into(),
            unknown2: true,
            config_version: 2,
            bypass_cache: false,
            use_lively_voice: true,
            video_title: "title".into(),
        };
        let b = q.encode();
        let mut r = Reader::new(&b);
        let mut got = vec![];
        while let Some(x) = r.next().unwrap() {
            got.push(x);
            if x.0 == 18 {
                assert_eq!(r.varint().unwrap(), 1, "Live Voices flag must be true");
            } else {
                r.skip(x.1).unwrap();
            }
        }
        assert_eq!(
            got,
            vec![
                (3, 2),
                (4, 2),
                (5, 0),
                (6, 1),
                (7, 0),
                (8, 2),
                (9, 0),
                (11, 2),
                (14, 2),
                (15, 0),
                (16, 0),
                (18, 0),
                (19, 2)
            ]
        );
    }
    #[test]
    fn translation_response_decodes_double_and_optional_fields() {
        let mut b = vec![0x0a, 8];
        b.extend_from_slice(b"https://");
        b.push(0x11);
        b.extend_from_slice(&42.25f64.to_le_bytes());
        b.extend_from_slice(&[0x20, 5, 0x28, 10, 0x3a, 2, b'i', b'd', 0x50, 0x01]);
        let x = decode_translation_response(&b).unwrap();
        assert_eq!(x.url.as_deref(), Some("https://"));
        assert_eq!(x.duration, Some(42.25));
        assert_eq!(x.status, 5);
        assert_eq!(x.remaining_time, Some(10));
        assert_eq!(x.translation_id, "id");
        assert!(x.is_lively_voice);
    }
    #[test]
    fn audio_upload_encodes_nested_chunk_envelope() {
        let q = AudioRequest {
            translation_id: "t".into(),
            url: "u".into(),
            partial_audio_info: Some(ChunkAudioInfo {
                audio_buffer: PartialAudioBuffer {
                    chunk_id: 2,
                    audio_file: vec![1, 2, 3],
                },
                audio_parts_length: 4,
                file_id: "f".into(),
                version: 1,
            }),
            audio_info: None,
        };
        let b = q.encode();
        assert_eq!(
            b,
            [
                0x0a, 0x01, b't', 0x12, 0x01, b'u', 0x22, 0x10, 0x0a, 0x07, 0x08, 0x02, 0x12, 0x03,
                1, 2, 3, 0x10, 0x04, 0x1a, 0x01, b'f', 0x20, 0x01
            ]
        );
        let mut r = Reader::new(&b);
        let mut f = vec![];
        while let Some(x) = r.next().unwrap() {
            f.push(x);
            r.skip(x.1).unwrap();
        }
        assert_eq!(f, vec![(1, 2), (2, 2), (4, 2)]);
    }
    #[test]
    fn audio_response_decodes_repeated_chunks() {
        assert_eq!(
            decode_audio_response(&[8, 2, 18, 1, b'1', 18, 1, b'3']).unwrap(),
            AudioResponse {
                status: 2,
                remaining_chunks: vec!["1".into(), "3".into()]
            }
        );
    }
    #[test]
    fn hmac_matches_rfc4231_case_one() {
        let h = hmac_sha256(&[0x0b; 20], b"Hi There");
        let s: String = h.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            s,
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
    }
    #[test]
    fn malformed_protobuf_is_rejected() {
        assert_eq!(
            decode_session_response(&[0x0a, 5, b'x']),
            Err(ProtoError::Truncated)
        );
        assert_eq!(decode_session_response(&[0]), Err(ProtoError::InvalidTag));
        assert_eq!(
            decode_session_response(&[0x0a, 1, 0xff]),
            Err(ProtoError::InvalidUtf8)
        );
    }

    #[test]
    fn cache_request_emits_expected_field_numbers_and_wire_types() {
        let req = CacheRequest {
            url: "https://youtu.be/test".into(),
            duration: 120.5,
            language: "en".into(),
            response_language: "ru".into(),
        };
        let bytes = req.encode();
        let mut r = Reader::new(&bytes);
        let mut fields = vec![];
        while let Some((f, w)) = r.next().unwrap() {
            fields.push((f, w));
            if f == 2 {
                assert_eq!(r.f64().unwrap(), 120.5);
            } else {
                r.skip(w).unwrap();
            }
        }
        assert_eq!(fields, vec![(1, 2), (2, 1), (3, 2), (4, 2)]);
    }

    #[test]
    fn cache_response_decodes_default_and_cloning_items_and_rejects_malformed() {
        // default = { status: 0 (finished), flags: [1] }
        let mut default_item = vec![0x08, 0x00, 0x28, 0x01];
        // cloning = { status: 2 (waiting), remaining_time: 15, message: "wait" }
        let mut cloning_item = vec![0x08, 0x02, 0x10, 0x0f, 0x1a, 0x04];
        cloning_item.extend_from_slice(b"wait");

        let mut payload = vec![0x0a, default_item.len() as u8];
        payload.append(&mut default_item);
        payload.extend_from_slice(&[0x12, cloning_item.len() as u8]);
        payload.append(&mut cloning_item);

        let decoded = decode_cache_response(&payload).unwrap();
        assert_eq!(
            decoded.default,
            Some(CacheItem {
                status: 0,
                remaining_time: None,
                message: None,
                unknown0: None,
                flags: vec![1],
            })
        );
        assert_eq!(
            decoded.cloning,
            Some(CacheItem {
                status: 2,
                remaining_time: Some(15),
                message: Some("wait".into()),
                unknown0: None,
                flags: vec![],
            })
        );
        assert_eq!(decode_cache_response(&[]).unwrap(), CacheResponse::default());
        assert_eq!(decode_cache_response(&[0x0a, 5, 0x08]), Err(ProtoError::Truncated));
    }
}
