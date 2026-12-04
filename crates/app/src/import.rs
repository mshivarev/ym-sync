//! Local audio files brought into this device's downloads.
//!
//! An imported file becomes an ordinary offline track: it lands in the same cache
//! as a download from Yandex, with the same sidecar, so the room plays it, the
//! other peers can fetch it over the local network, and it survives a restart.
//! Nothing here touches the internet, and no account is needed.
//!
//! What it cannot do is open what the Yandex Music app itself downloaded: that
//! app keeps its offline tracks encrypted with keys tied to the account and the
//! device, so those files are not audio anybody else can read.

use std::path::Path;

use anyhow::{Context, Result, bail};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{
    CODEC_TYPE_AAC, CODEC_TYPE_MP3, CODEC_TYPE_NULL, CODEC_TYPE_OPUS, DecoderOptions,
};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, StandardTagKey, Value};
use symphonia::core::probe::Hint;
use tracing::debug;
use ymsync_proto::TrackRef;

use crate::cache::{Cache, digest_of, valid_id};

/// Formats worth offering in a file picker. Everything the bundled decoders can
/// read; the cache stores the bytes as they are.
pub const AUDIO_EXTENSIONS: &[&str] = &["mp3", "flac", "m4a", "mp4", "aac", "ogg", "oga", "wav"];

/// The outcome of importing one file.
#[derive(Debug, Clone)]
pub struct Imported {
    pub track: TrackRef,
    pub bytes: u64,
    /// The same file was already in the downloads, so nothing was written.
    pub already_there: bool,
}

/// Imports a file from disk: what the desktop's file picker hands over, or a
/// file dropped on the window. A video gives up its sound track.
pub fn from_path(cache: &Cache, path: impl AsRef<Path>) -> Result<Imported> {
    let path = path.as_ref();
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = extension(&name);
    // An .mp4 is as often music as it is a film; only a picture track makes it
    // a video.
    if VIDEO_EXTENSIONS.contains(&ext.as_str()) && (ext != "mp4" || has_video(path)) {
        let extracted = extract_audio(path)?;
        let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem);
        return store(
            cache,
            &format!("{stem}.{}", extracted.extension),
            extracted.data,
            Some(extracted.duration_ms).filter(|ms| *ms > 0),
        );
    }
    let data = std::fs::read(path)
        .with_context(|| format!("не удалось прочитать {}", path.display()))?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    from_bytes(cache, &name, data)
}

/// Imports a file a front end has already read.
///
/// Android's picker returns a content URI rather than a path, so the phone reads
/// the bytes itself and this is the way in.
pub fn from_bytes(cache: &Cache, name: &str, data: Vec<u8>) -> Result<Imported> {
    store(cache, name, data, None)
}

/// `duration_ms` overrides what the bytes say: sound taken out of a video has
/// lost the container that knew its length.
fn store(cache: &Cache, name: &str, data: Vec<u8>, duration_ms: Option<u64>) -> Result<Imported> {
    if data.is_empty() {
        bail!("файл «{name}» пуст");
    }

    // The id is the file's own digest, so importing the same file twice — from
    // two folders, or by pressing the button again — is not two copies of it.
    let digest = digest_of(&data);
    let id = format!("local_{}", &digest[..24]);
    debug_assert!(valid_id(&id));

    if let Some(track) = cache.track(&id) {
        return Ok(Imported {
            bytes: data.len() as u64,
            track,
            already_there: true,
        });
    }

    let meta = read_meta(&data, name);
    let track = TrackRef {
        track_id: id,
        album_id: None,
        album: meta.album,
        title: meta.title,
        artist: meta.artist,
        duration_ms: duration_ms.unwrap_or(meta.duration_ms),
        // Covers come from Yandex's CDN, and a local file has no place there.
        // Embedded art would have to be served from this device to be of use to
        // the room, which is more than a picture is worth.
        cover_uri: None,
        added_by: None,
    };

    let bytes = data.len() as u64;
    // Pinned: a file the user went and picked is not something to evict when the
    // cache fills up.
    cache
        .insert(&track, &data, true)
        .with_context(|| format!("не удалось сохранить «{name}»"))?;
    debug!(track = %track, "imported a local file");

    Ok(Imported {
        track,
        bytes,
        already_there: false,
    })
}

/// Video containers whose sound track can be taken out and kept as a track.
pub const VIDEO_EXTENSIONS: &[&str] = &["mp4", "m4v", "mov", "3gp", "mkv", "webm"];

/// Whether a file name looks like something [`from_path`] can bring in.
pub fn importable(name: &str) -> bool {
    let ext = extension(name);
    AUDIO_EXTENSIONS.contains(&ext.as_str()) || VIDEO_EXTENSIONS.contains(&ext.as_str())
}

fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default()
}

/// The sound of a video, ready to be stored as a track.
struct Extracted {
    data: Vec<u8>,
    /// What the bytes now are, for the decoder's hint and the stored name.
    extension: &'static str,
    duration_ms: u64,
}

/// Whether the file carries anything besides sound — a picture track, which the
/// decoders know nothing about and report without a sample rate.
fn has_video(path: &Path) -> bool {
    let Ok((format, _)) = open_container(path) else {
        return false;
    };
    format
        .tracks()
        .iter()
        .any(|track| track.codec_params.sample_rate.is_none() || track.codec_params.codec == CODEC_TYPE_NULL)
}

fn open_container(path: &Path) -> Result<(Box<dyn FormatReader>, String)> {
    let file = std::fs::File::open(path).with_context(|| format!("не удалось открыть {}", path.display()))?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut hint = Hint::new();
    let ext = extension(&name);
    if !ext.is_empty() {
        hint.with_extension(&ext);
    }
    let source = MediaSourceStream::new(Box::new(file), Default::default());
    let probed = symphonia::default::get_probe()
        .format(&hint, source, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|err| anyhow::anyhow!("не удалось разобрать «{name}»: {err}"))?;
    Ok((probed.format, name))
}

/// Takes the sound track out of a video.
///
/// AAC and MP3 are copied as they are, packet by packet — no quality is lost
/// and nothing is re-encoded; AAC gets the small ADTS header per packet that
/// lets it stand without its container. Anything else the decoders can read is
/// decoded to WAV, which is large but plays everywhere.
fn extract_audio(path: &Path) -> Result<Extracted> {
    let (mut format, name) = open_container(path)?;
    let track = format
        .tracks()
        .iter()
        .find(|track| track.codec_params.codec != CODEC_TYPE_NULL && track.codec_params.sample_rate.is_some())
        .cloned()
        .with_context(|| format!("в «{name}» нет звуковой дорожки"))?;
    let params = track.codec_params.clone();
    let rate = params.sample_rate.unwrap_or(44_100);
    let mut duration_ms = params
        .n_frames
        .map_or(0, |frames| frames.saturating_mul(1000) / u64::from(rate.max(1)));

    enum Out {
        Adts { header: AdtsHeader, data: Vec<u8> },
        Copy(Vec<u8>),
        Wav { decoder: Box<dyn symphonia::core::codecs::Decoder>, pcm: Vec<i16>, channels: u16, rate: u32 },
    }

    let mut out = match params.codec {
        CODEC_TYPE_AAC => Out::Adts {
            header: AdtsHeader::new(params.extra_data.as_deref(), rate, params.channels.map(|c| c.count())),
            data: Vec::new(),
        },
        CODEC_TYPE_MP3 => Out::Copy(Vec::new()),
        CODEC_TYPE_OPUS => bail!(
            "звук в «{name}» в формате Opus — его пока не прочитать; сохраните видео в MP4"
        ),
        _ => {
            let decoder = symphonia::default::get_codecs()
                .make(&params, &DecoderOptions::default())
                .map_err(|err| anyhow::anyhow!("звук в «{name}» в формате, который не прочитать: {err}"))?;
            Out::Wav {
                decoder,
                pcm: Vec::new(),
                channels: params.channels.map_or(2, |c| c.count() as u16),
                rate,
            }
        }
    };

    let mut last_ts = 0u64;
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(err)) if err.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymphoniaError::ResetRequired) => break,
            Err(err) => return Err(anyhow::anyhow!("«{name}» прочитан не до конца: {err}")),
        };
        if packet.track_id() != track.id {
            continue;
        }
        last_ts = last_ts.max(packet.ts() + packet.dur());
        match &mut out {
            Out::Adts { header, data } => {
                data.extend_from_slice(&header.frame(packet.data.len()));
                data.extend_from_slice(&packet.data);
            }
            Out::Copy(data) => data.extend_from_slice(&packet.data),
            Out::Wav { decoder, pcm, .. } => match decoder.decode(&packet) {
                Ok(decoded) => {
                    let mut buffer = SampleBuffer::<i16>::new(decoded.capacity() as u64, *decoded.spec());
                    buffer.copy_interleaved_ref(decoded);
                    pcm.extend_from_slice(buffer.samples());
                }
                // A damaged packet is a click, not a reason to give up the track.
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(err) => return Err(anyhow::anyhow!("не удалось раскодировать звук «{name}»: {err}")),
            },
        }
    }

    if duration_ms == 0
        && let Some(base) = params.time_base
    {
        let time = base.calc_time(last_ts);
        duration_ms = time.seconds * 1000 + (time.frac * 1000.0) as u64;
    }

    let (data, extension) = match out {
        Out::Adts { data, .. } => (data, "aac"),
        Out::Copy(data) => (data, "mp3"),
        Out::Wav { pcm, channels, rate, .. } => (wav(&pcm, channels, rate), "wav"),
    };
    if data.is_empty() {
        bail!("в «{name}» звуковая дорожка пуста");
    }
    Ok(Extracted {
        data,
        extension,
        duration_ms,
    })
}

/// The seven bytes in front of every AAC packet in an ADTS stream.
struct AdtsHeader {
    profile: u8,
    rate_index: u8,
    channels: u8,
}

const ADTS_RATES: [u32; 13] = [
    96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000, 7_350,
];

impl AdtsHeader {
    /// From the container's AudioSpecificConfig when there is one; otherwise
    /// plain AAC-LC at the track's rate.
    fn new(config: Option<&[u8]>, rate: u32, channels: Option<usize>) -> Self {
        let nearest = |rate: u32| {
            ADTS_RATES
                .iter()
                .enumerate()
                .min_by_key(|(_, r)| r.abs_diff(rate))
                .map_or(4, |(i, _)| i as u8)
        };
        let mut header = Self {
            profile: 1,
            rate_index: nearest(rate),
            channels: channels.unwrap_or(2).min(7) as u8,
        };
        if let Some(config) = config.filter(|c| c.len() >= 2) {
            let bits = u32::from(config[0]) << 24
                | u32::from(config[1]) << 16
                | u32::from(*config.get(2).unwrap_or(&0)) << 8
                | u32::from(*config.get(3).unwrap_or(&0));
            let mut object = (bits >> 27) as u8;
            let mut at = 5;
            if object == 31 {
                object = 32 + ((bits >> 21) & 0x3F) as u8;
                at += 6;
            }
            let index = ((bits >> (32 - at - 4)) & 0xF) as u8;
            at += 4;
            if index != 15 {
                header.rate_index = index.min(12);
                let channels = ((bits >> (32 - at - 4)) & 0xF) as u8;
                if channels != 0 {
                    header.channels = channels.min(7);
                }
            }
            // HE-AAC is carried as its AAC-LC core, which every decoder reads.
            header.profile = match object {
                1..=4 => object - 1,
                _ => 1,
            };
        }
        header
    }

    fn frame(&self, payload: usize) -> [u8; 7] {
        let len = (payload + 7) as u32;
        [
            0xFF,
            0xF1,
            (self.profile << 6) | (self.rate_index << 2) | ((self.channels >> 2) & 1),
            ((self.channels & 3) << 6) | ((len >> 11) & 3) as u8,
            ((len >> 3) & 0xFF) as u8,
            (((len & 7) << 5) as u8) | 0x1F,
            0xFC,
        ]
    }
}

/// 16-bit PCM in a RIFF/WAVE container.
fn wav(pcm: &[i16], channels: u16, rate: u32) -> Vec<u8> {
    let data_len = (pcm.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for sample in pcm {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

struct Meta {
    title: String,
    artist: String,
    album: Option<String>,
    duration_ms: u64,
}

/// Tags and length, read from the file itself.
///
/// A file with no tags still has to say something useful, so the name stands in:
/// `Кино - Группа крови.mp3` is a shape people actually have on disk.
fn read_meta(data: &[u8], name: &str) -> Meta {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem).trim();
    let (name_artist, name_title) = match stem.split_once(" - ") {
        Some((artist, title)) if !artist.trim().is_empty() && !title.trim().is_empty() => {
            (Some(artist.trim().to_string()), title.trim().to_string())
        }
        _ => (None, stem.to_string()),
    };

    let probed = probe(data, name);
    Meta {
        title: probed
            .as_ref()
            .and_then(|found| found.title.clone())
            .unwrap_or(if name_title.is_empty() {
                "без названия".to_string()
            } else {
                name_title
            }),
        artist: probed
            .as_ref()
            .and_then(|found| found.artist.clone())
            .or(name_artist)
            .unwrap_or_else(|| "неизвестный исполнитель".to_string()),
        album: probed.as_ref().and_then(|found| found.album.clone()),
        duration_ms: probed.as_ref().map_or(0, |found| found.duration_ms),
    }
}

#[derive(Default)]
struct Probed {
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    duration_ms: u64,
}

/// What the decoders can tell us about the file. `None` when the format is not
/// one of them — the import still goes ahead, named after the file.
fn probe(data: &[u8], name: &str) -> Option<Probed> {
    let mut hint = Hint::new();
    if let Some((_, extension)) = name.rsplit_once('.') {
        hint.with_extension(extension);
    }

    let source = MediaSourceStream::new(Box::new(std::io::Cursor::new(data.to_vec())), Default::default());
    let mut probed = symphonia::default::get_probe()
        .format(
            &hint,
            source,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .ok()?;

    let mut found = Probed::default();

    // Length comes from the stream itself rather than from a tag: a tag can say
    // anything, and the room keeps time by this number.
    if let Some(track) = probed.format.default_track() {
        let params = &track.codec_params;
        if let (Some(frames), Some(rate)) = (params.n_frames, params.sample_rate) {
            found.duration_ms = frames.saturating_mul(1000) / u64::from(rate.max(1));
        }
    }

    // Tags sit either in the container or ahead of it, depending on the format.
    let mut metadata = probed.metadata.get();
    let revision = metadata
        .as_mut()
        .and_then(|list| list.current().cloned())
        .or_else(|| probed.format.metadata().current().cloned());

    if let Some(revision) = revision {
        for tag in revision.tags() {
            let text = match &tag.value {
                Value::String(text) => text.trim().to_string(),
                other => other.to_string().trim().to_string(),
            };
            if text.is_empty() {
                continue;
            }
            match tag.std_key {
                Some(StandardTagKey::TrackTitle) => found.title.get_or_insert(text),
                Some(StandardTagKey::Artist) | Some(StandardTagKey::AlbumArtist) => {
                    found.artist.get_or_insert(text)
                }
                Some(StandardTagKey::Album) => found.album.get_or_insert(text),
                _ => continue,
            };
        }
    }

    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cache of its own per test, in the system temporary directory — the same
    /// shape the cache's own tests use.
    fn cache(name: &str) -> Cache {
        let dir = std::env::temp_dir().join(format!("ymsync-import-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Cache::open(&dir, 0).expect("open the cache")
    }

    #[test]
    fn a_file_with_no_tags_is_named_after_itself() {
        let cache = cache("named");

        let imported = from_bytes(&cache, "Кино - Группа крови.mp3", b"not really audio".to_vec())
            .expect("import");

        assert_eq!(imported.track.artist, "Кино");
        assert_eq!(imported.track.title, "Группа крови");
        assert!(!imported.already_there);
        assert!(imported.track.track_id.starts_with("local_"));
        assert!(valid_id(&imported.track.track_id));
    }

    #[test]
    fn a_name_without_a_dash_is_all_title() {
        let cache = cache("plain");

        let imported = from_bytes(&cache, "track01.mp3", b"bytes".to_vec()).expect("import");

        assert_eq!(imported.track.title, "track01");
        assert_eq!(imported.track.artist, "неизвестный исполнитель");
    }

    #[test]
    fn the_same_file_twice_is_one_track() {
        let cache = cache("twice");

        let first = from_bytes(&cache, "a.mp3", b"same bytes".to_vec()).expect("import");
        // A different name, so only the bytes can be what ties the two together.
        let second = from_bytes(&cache, "b.mp3", b"same bytes".to_vec()).expect("import");

        assert_eq!(first.track.track_id, second.track.track_id);
        assert!(second.already_there);
        assert_eq!(cache.tracks().len(), 1);
    }

    #[test]
    fn an_empty_file_is_refused() {
        let cache = cache("empty");

        assert!(from_bytes(&cache, "empty.mp3", Vec::new()).is_err());
    }

    /// A real MP3 frame, so the probe has something it can actually parse: the
    /// length has to come from the audio rather than from a tag.
    #[test]
    fn a_real_mp3_reports_its_length() {
        let cache = cache("mp3");
        // 26 frames of silence, 32 kbps at 44.1 kHz: 104 bytes each, 26 ms each.
        let mut data = Vec::new();
        for _ in 0..26 {
            let mut frame = vec![0u8; 104];
            frame[0] = 0xFF;
            frame[1] = 0xFB;
            frame[2] = 0x10;
            frame[3] = 0xC4;
            data.append(&mut frame);
        }

        let imported = from_bytes(&cache, "silence.mp3", data).expect("import");

        assert!(
            imported.track.duration_ms > 0,
            "expected a length from the stream, got {}",
            imported.track.duration_ms
        );
    }
}
