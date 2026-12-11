//! Ogg Vorbis, written here: neither SoundCraft nor FilmCraft writes it. An engine decodes the source to a WAV, and
//! `vorbis_rs` (the Xiph libvorbis encoder with the aoTuV tunings, BSD-3-Clause, built from source with the crate)
//! turns the WAV into Vorbis. The same packets, taken back out of their Ogg pages, are the sound of a WebM
//! ([`crate::webm`]).

use std::fs::File;
use std::io::{BufWriter, Write};
use std::num::{NonZeroU8, NonZeroU32};
use std::path::Path;

use vorbis_rs::{VorbisBitrateManagementStrategy, VorbisEncoderBuilder};

/// libvorbis' quality scale runs from -0.1 to 1.0; 0.5 is about 160 kbit/s for stereo at 44.1 kHz, which listening
/// tests put past transparency for most music.
pub const QUALITY: f32 = 0.5;

/// Frames handed to the encoder at a time: the libvorbis documentation calls 1024 a reasonable size.
const BLOCK: usize = 1024;

/// Encodes a WAV (integer or float PCM, any channel count up to 255) as Ogg Vorbis into `sink`.
pub fn encode_wav<W: Write>(wav: &Path, sink: W, quality: f32) -> Result<W, String> {
    let mut reader = hound::WavReader::open(wav).map_err(|e| format!("the decoded sound cannot be read: {e}"))?;
    let spec = reader.spec();
    let channels = NonZeroU8::new(u8::try_from(spec.channels).map_err(|_| "too many sound channels for Vorbis".to_owned())?).ok_or("the sound has no channels")?;
    let rate = NonZeroU32::new(spec.sample_rate).ok_or("the sound has no sample rate")?;
    let mut encoder = VorbisEncoderBuilder::new(rate, channels, sink)
        .map_err(|e| e.to_string())?
        .bitrate_management_strategy(VorbisBitrateManagementStrategy::QualityVbr { target_quality: quality })
        .build()
        .map_err(|e| e.to_string())?;
    let n = usize::from(channels.get());
    let mut planes: Vec<Vec<f32>> = vec![Vec::with_capacity(BLOCK); n];
    let push = |encoder: &mut vorbis_rs::VorbisEncoder<W>, planes: &mut Vec<Vec<f32>>| -> Result<(), String> {
        if !planes[0].is_empty() {
            encoder.encode_audio_block(&*planes).map_err(|e| e.to_string())?;
            planes.iter_mut().for_each(Vec::clear);
        }
        Ok(())
    };
    let mut i = 0usize;
    let mut take = |v: f32, encoder: &mut vorbis_rs::VorbisEncoder<W>, planes: &mut Vec<Vec<f32>>| -> Result<(), String> {
        planes[i % n].push(v);
        i += 1;
        if i % n == 0 && planes[0].len() == BLOCK {
            push(encoder, planes)?;
        }
        Ok(())
    };
    match spec.sample_format {
        hound::SampleFormat::Float => {
            for s in reader.samples::<f32>() {
                take(s.map_err(|e| e.to_string())?, &mut encoder, &mut planes)?;
            }
        }
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f32;
            for s in reader.samples::<i32>() {
                take(s.map_err(|e| e.to_string())? as f32 * scale, &mut encoder, &mut planes)?;
            }
        }
    }
    push(&mut encoder, &mut planes)?;
    encoder.finish().map_err(|e| e.to_string())
}

/// Encodes a WAV as an `.ogg` file at `out`.
pub fn wav_to_ogg(wav: &Path, out: &Path, quality: f32) -> Result<(), String> {
    let file = File::create(out).map_err(|e| format!("{}: {e}", out.display()))?;
    encode_wav(wav, BufWriter::new(file), quality)?.flush().map_err(|e| e.to_string())
}

/// A Vorbis stream taken out of its Ogg pages: the three header packets, and the audio packets each with the sample
/// position (granule) of its page's end and the sample rate.
pub struct Packets {
    pub headers: Vec<Vec<u8>>,
    /// (packet, granule position of the page the packet ends on)
    pub audio: Vec<(Vec<u8>, i64)>,
    pub rate: u32,
    pub channels: u8,
}

/// Splits one logical Ogg stream into its packets (RFC 3533: a page is `OggS`, a 27-byte header, a segment table; a
/// packet ends at a lacing value below 255).
pub fn packets(ogg: &[u8]) -> Result<Packets, String> {
    let mut at = 0usize;
    let mut current = Vec::new();
    let mut all: Vec<(Vec<u8>, i64)> = Vec::new();
    while at + 27 <= ogg.len() {
        if &ogg[at..at + 4] != b"OggS" {
            return Err("damaged Ogg page".to_owned());
        }
        let granule = i64::from_le_bytes(ogg[at + 6..at + 14].try_into().expect("8 bytes"));
        let segments = usize::from(ogg[at + 26]);
        let table = ogg.get(at + 27..at + 27 + segments).ok_or("short Ogg page")?;
        let mut body = at + 27 + segments;
        for &lace in table {
            let lace = usize::from(lace);
            current.extend_from_slice(ogg.get(body..body + lace).ok_or("short Ogg page")?);
            body += lace;
            if lace < 255 {
                all.push((std::mem::take(&mut current), granule));
            }
        }
        at = body;
    }
    if all.len() < 3 {
        return Err("the Vorbis stream has no headers".to_owned());
    }
    let audio = all.split_off(3);
    let id = &all[0].0;
    if id.len() < 16 || &id[1..7] != b"vorbis" {
        return Err("not a Vorbis stream".to_owned());
    }
    let channels = id[11];
    let rate = u32::from_le_bytes(id[12..16].try_into().expect("4 bytes"));
    Ok(Packets { headers: all.into_iter().map(|(p, _)| p).collect(), audio, rate, channels })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1 s 440 Hz stereo tone as a 16-bit WAV, written with hound.
    pub(crate) fn tone_wav(path: &Path, seconds: f32) {
        let spec = hound::WavSpec { channels: 2, sample_rate: 44_100, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for n in 0..(44_100.0 * seconds) as u32 {
            let v = ((n as f32 * 440.0 * std::f32::consts::TAU / 44_100.0).sin() * 8000.0) as i16;
            w.write_sample(v).unwrap();
            w.write_sample(v).unwrap();
        }
        w.finalize().unwrap();
    }

    #[test]
    fn a_wav_becomes_ogg_vorbis_that_holds_all_of_it() {
        let dir = std::env::temp_dir().join(format!("vf_vorbis_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        tone_wav(&wav, 1.5);
        let ogg = encode_wav(&wav, Vec::new(), QUALITY).unwrap();
        assert!(ogg.starts_with(b"OggS"));
        let p = packets(&ogg).unwrap();
        assert_eq!((p.rate, p.channels, p.headers.len()), (44_100, 2, 3));
        assert_eq!(&p.headers[1][1..7], b"vorbis");
        // the last page ends at the last sample
        assert_eq!(p.audio.last().unwrap().1, 66_150);
        // and libvorbis decodes it back to the same length
        let mut dec = vorbis_rs::VorbisDecoder::new(std::io::Cursor::new(ogg)).unwrap();
        let mut frames = 0;
        while let Some(block) = dec.decode_audio_block().unwrap() {
            frames += block.samples()[0].len();
        }
        assert_eq!(frames, 66_150);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
