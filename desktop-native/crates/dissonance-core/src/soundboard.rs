//! Soundboard playback (see the web's `frontend/src/lib/soundboard.ts`).
//!
//! A play is a LiveKit data packet on [`TOPIC`] carrying the sound's URL;
//! every client fetches and plays the file itself. Nothing is mixed into
//! anyone's microphone, so each listener's own volume and deafen apply.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use parking_lot::Mutex;

use crate::audio::{Resampler, RATE};

pub const TOPIC: &str = "dissonance-soundboard";

/// How often this app plays a sound to the call at most, whatever asks for it (a click on
/// the soundboard, the wheel, a sound's key).
pub const COOLDOWN: std::time::Duration = std::time::Duration::from_millis(1500);

/// Sounds are at most 10 s; a little slack for encoder padding.
const MAX_SAMPLES: usize = RATE as usize * 11;
/// Longest sound the soundboard takes, in seconds (the backend's rule).
pub const MAX_SOUND_SECONDS: f32 = 10.0;
/// Shortest stretch the trimmer allows.
pub const MIN_SOUND_SECONDS: f32 = 0.3;
/// How much of a source file the trimmer decodes (the part to keep is chosen from it).
pub const MAX_SOURCE_SECONDS: usize = 180;
/// Decoded sounds kept in memory (≈1 MB each at 10 s).
const CACHE_MAX: usize = 16;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundEvent {
    pub url: String,
    #[serde(default)]
    pub sound_id: Option<String>,
    /// 0..1, set by whoever added the sound.
    #[serde(default = "full")]
    pub volume: f32,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub emoji: Option<String>,
}

fn full() -> f32 {
    1.0
}

/// Parses a soundboard packet. Only files under our own `/uploads/` are
/// accepted: a crafted packet must not make clients fetch arbitrary URLs.
/// Whether LiveKit lets the sender publish a microphone (`participant.permission()`, as the
/// server set it). The server takes it away from whoever lacks "speak" or was muted by a
/// moderator (`Dissonance.LiveKit.update_permissions`), and everyone in the call sees it: a
/// sound is only heard from someone who may speak. Their app checks before sending, but a
/// sound is a data message anyone in the call can send. `permission` is its `can_publish`
/// and `can_publish_sources`; unknown permissions don't stop it.
pub fn may_speak(permission: Option<(bool, &[i32])>) -> bool {
    // livekit.TrackSource.MICROPHONE in LiveKit's protocol (`livekit::proto` doesn't export it).
    const MICROPHONE: i32 = 2;
    let Some((can_publish, sources)) = permission else { return true };
    // An empty list means everything to LiveKit.
    can_publish && (sources.is_empty() || sources.contains(&MICROPHONE))
}

pub fn parse(payload: &[u8]) -> Option<SoundEvent> {
    let mut ev: SoundEvent = serde_json::from_slice(payload).ok()?;
    let file = ev.url.strip_prefix("/uploads/")?;
    let safe = !file.is_empty() && file.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !safe || file.starts_with('.') {
        return None;
    }
    ev.volume = if ev.volume.is_finite() { ev.volume.clamp(0.0, 1.0) } else { 1.0 };
    Some(ev)
}

static CACHE: LazyLock<Mutex<HashMap<String, Arc<Vec<i16>>>>> = LazyLock::new(Default::default);

/// Downloads (or reuses) and decodes the sound at `base` + `url` to 48 kHz mono.
pub async fn load(base: &str, url: &str) -> anyhow::Result<Arc<Vec<i16>>> {
    if let Some(hit) = CACHE.lock().get(url) {
        return Ok(hit.clone());
    }
    let full_url = format!("{}{url}", base.trim_end_matches('/'));
    let resp = reqwest::get(&full_url).await?.error_for_status()?;
    let bytes = resp.bytes().await?.to_vec();
    let samples = Arc::new(tokio::task::spawn_blocking(move || decode_up_to(bytes, MAX_SAMPLES)).await??);
    let mut cache = CACHE.lock();
    if cache.len() >= CACHE_MAX {
        cache.clear();
    }
    cache.insert(url.to_string(), samples.clone());
    Ok(samples)
}

/// Decodes MP3 / OGG Vorbis / WAV into 48 kHz mono i16, at most ~11 s.
pub fn decode(bytes: Vec<u8>) -> anyhow::Result<Vec<i16>> {
    decode_up_to(bytes, MAX_SAMPLES)
}

/// [`decode`] with a different cap (the trimmer reads longer files).
pub fn decode_up_to(bytes: Vec<u8>, max_samples: usize) -> anyhow::Result<Vec<i16>> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
    use symphonia::core::errors::Error;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let probed = symphonia::default::get_probe().format(&Hint::new(), mss, &FormatOptions::default(), &MetadataOptions::default())?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| anyhow::anyhow!("no audio track"))?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default())?;

    let mut resampler: Option<Resampler> = None;
    let mut mono = Vec::new();
    let mut out = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Error::ResetRequired) => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let buf = match decoder.decode(&packet) {
            Ok(b) => b,
            Err(Error::DecodeError(_)) => continue, // skip a damaged frame
            Err(e) => return Err(e.into()),
        };
        let spec = *buf.spec();
        let channels = spec.channels.count().max(1);
        let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
        sb.copy_interleaved_ref(buf);
        mono.clear();
        mono.extend(sb.samples().chunks(channels).map(|f| f.iter().sum::<f32>() / channels as f32));
        resampler.get_or_insert_with(|| Resampler::new(spec.rate, RATE)).process(&mono, &mut out);
        if out.len() >= max_samples {
            out.truncate(max_samples);
            break;
        }
    }
    if out.is_empty() {
        anyhow::bail!("no audio decoded");
    }
    Ok(out.into_iter().map(crate::audio::to_i16).collect())
}

/// 48 kHz mono 16-bit WAV, what the trimmer uploads (like the web's).
pub fn encode_wav(samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + samples.len() * 2);
    v.extend(b"RIFF");
    v.extend((36 + data_len).to_le_bytes());
    v.extend(b"WAVEfmt ");
    v.extend(16u32.to_le_bytes()); // fmt chunk size
    v.extend(1u16.to_le_bytes()); // PCM
    v.extend(1u16.to_le_bytes()); // mono
    v.extend(RATE.to_le_bytes());
    v.extend((RATE * 2).to_le_bytes()); // byte rate
    v.extend(2u16.to_le_bytes()); // block align
    v.extend(16u16.to_le_bytes()); // bits per sample
    v.extend(b"data");
    v.extend(data_len.to_le_bytes());
    for s in samples {
        v.extend(s.to_le_bytes());
    }
    v
}

/// Loudest sample in each of `bars` equal slices, 0..1 (the waveform).
pub fn peaks(samples: &[i16], bars: usize) -> Vec<f32> {
    if samples.is_empty() || bars == 0 {
        return Vec::new();
    }
    let size = samples.len().div_ceil(bars).max(1);
    samples.chunks(size).map(|c| c.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0) as f32 / i16::MAX as f32).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_sound_is_heard_only_from_someone_who_may_speak() {
        // TrackSource: 1 camera, 2 microphone, 3 screen share, 4 its audio.
        assert!(super::may_speak(Some((true, &[2, 1]))));
        assert!(super::may_speak(Some((true, &[]))));
        assert!(!super::may_speak(Some((true, &[1, 3, 4]))));
        assert!(!super::may_speak(Some((false, &[2]))));
        assert!(super::may_speak(None));
    }

    use super::*;

    /// A 16-bit PCM WAV file.
    fn wav(rate: u32, channels: u16, frames: &[i16]) -> Vec<u8> {
        let data_len = (frames.len() * 2) as u32;
        let mut v = Vec::new();
        v.extend(b"RIFF");
        v.extend((36 + data_len).to_le_bytes());
        v.extend(b"WAVEfmt ");
        v.extend(16u32.to_le_bytes());
        v.extend(1u16.to_le_bytes());
        v.extend(channels.to_le_bytes());
        v.extend(rate.to_le_bytes());
        v.extend((rate * channels as u32 * 2).to_le_bytes());
        v.extend((channels * 2).to_le_bytes());
        v.extend(16u16.to_le_bytes());
        v.extend(b"data");
        v.extend(data_len.to_le_bytes());
        for s in frames {
            v.extend(s.to_le_bytes());
        }
        v
    }

    #[test]
    fn decodes_stereo_44k_wav_to_48k_mono() {
        // 0.5 s of stereo at 44.1 kHz: left loud, right silent → mono at half.
        let frames: Vec<i16> = (0..22_050).flat_map(|_| [10_000i16, 0]).collect();
        let out = decode(wav(44_100, 2, &frames)).unwrap();
        assert!((out.len() as i64 - 24_000).abs() < 50, "{}", out.len());
        let mid = out[out.len() / 2];
        assert!((mid - 5_000).abs() < 50, "downmixed to mono: {mid}");
    }

    #[test]
    fn long_sounds_are_capped() {
        let frames = vec![1_000i16; RATE as usize * 20];
        assert_eq!(decode(wav(RATE, 1, &frames)).unwrap().len(), MAX_SAMPLES);
    }

    #[test]
    fn encoded_wav_decodes_back_unchanged() {
        let samples: Vec<i16> = (0..RATE as i32 / 2).map(|i| ((i * 37) % 20_000 - 10_000) as i16).collect();
        let back = decode(encode_wav(&samples)).unwrap();
        assert_eq!(back.len(), samples.len(), "48 kHz mono needs no resampling");
        // i16 → f32 (÷32768) → i16 (×32767) can move a sample by one step.
        let worst = back.iter().zip(&samples).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
        assert!(worst <= 1, "samples moved by {worst}");
    }

    #[test]
    fn peaks_track_the_loud_parts() {
        let mut s = vec![0i16; 1000];
        s[750] = i16::MAX;
        let p = peaks(&s, 4);
        assert_eq!(p.len(), 4);
        assert_eq!(p[3], 1.0);
        assert!(p[..3].iter().all(|&x| x == 0.0));
        assert!(peaks(&[], 10).is_empty());
    }

    #[test]
    fn longer_sources_decode_for_the_trimmer() {
        let frames = vec![1_000i16; RATE as usize * 20];
        assert_eq!(decode_up_to(wav(RATE, 1, &frames), RATE as usize * 60).unwrap().len(), RATE as usize * 20);
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(decode(b"definitely not audio".to_vec()).is_err());
    }

    #[test]
    fn parses_web_packets() {
        let ev = parse(br#"{"soundId":"s1","url":"/uploads/abc-1.mp3","volume":0.5,"name":"Uau","emoji":null}"#).unwrap();
        assert_eq!(ev.url, "/uploads/abc-1.mp3");
        assert_eq!(ev.sound_id.as_deref(), Some("s1"));
        assert_eq!(ev.volume, 0.5);
        // Missing volume = full; out-of-range is clamped.
        assert_eq!(parse(br#"{"url":"/uploads/a.wav"}"#).unwrap().volume, 1.0);
        assert_eq!(parse(br#"{"url":"/uploads/a.wav","volume":7}"#).unwrap().volume, 1.0);
    }

    #[test]
    fn refuses_urls_outside_uploads() {
        for url in [
            "https://evil.example/x.mp3",
            "/uploads/../secret",
            "/uploads/sub/dir.mp3",
            "/uploads/",
            "/uploads/..",
            "/api/me",
            "//evil.example/uploads/x.mp3",
        ] {
            let packet = format!(r#"{{"url":"{url}"}}"#);
            assert!(parse(packet.as_bytes()).is_none(), "{url} must be refused");
        }
        assert!(parse(b"{not json").is_none());
    }
}
