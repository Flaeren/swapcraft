//! WebM from a video, written here: FilmCraft reads nearly every video but writes no WebM. It hands over the pictures
//! (a few seconds at a time, as BMP frames in a scratch folder, so a long video never needs its whole picture data on
//! disk) and the sound (a WAV); rav1e (AV1, BSD-2-Clause, pure Rust) encodes the pictures, [`crate::vorbis`] the
//! sound, and [`Muxer`] writes the Matroska/WebM container with a seek index.
//!
//! AV1 plays in every current Chrome, Edge, Firefox and VLC; Safari needs a Mac or iPhone with an AV1 decoder (2023
//! and later). Vorbis is WebM's original sound codec and plays wherever WebM does.

use std::fs::{self, File};
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use rav1e::prelude::*;
use serde_json::{Map, Value, json};

use crate::job;

// ---- EBML ---------------------------------------------------------------------------------------------------------

/// The size of an element in EBML's variable-length form, in as few bytes as it fits.
fn vint(n: u64) -> Vec<u8> {
    let mut len = 1;
    while len < 8 && n >= (1u64 << (7 * len)) - 1 {
        len += 1;
    }
    sized_vint(n, len)
}

/// `n` as a `len`-byte EBML size (used where a size is written now and filled in later).
fn sized_vint(n: u64, len: usize) -> Vec<u8> {
    let marked = n | (1u64 << (7 * len));
    marked.to_be_bytes()[8 - len..].to_vec()
}

fn id_bytes(id: u32) -> Vec<u8> {
    let b = id.to_be_bytes();
    let skip = b.iter().position(|&x| x != 0).unwrap_or(3);
    b[skip..].to_vec()
}

fn el(id: u32, data: &[u8]) -> Vec<u8> {
    let mut out = id_bytes(id);
    out.extend(vint(data.len() as u64));
    out.extend_from_slice(data);
    out
}

fn uint(id: u32, v: u64) -> Vec<u8> {
    let b = v.to_be_bytes();
    let skip = b.iter().position(|&x| x != 0).unwrap_or(7);
    el(id, &b[skip..])
}

fn float(id: u32, v: f64) -> Vec<u8> {
    el(id, &v.to_be_bytes())
}

fn text(id: u32, s: &str) -> Vec<u8> {
    el(id, s.as_bytes())
}

fn master(id: u32, children: &[Vec<u8>]) -> Vec<u8> {
    el(id, &children.concat())
}

const EBML: u32 = 0x1A45_DFA3;
const SEGMENT: u32 = 0x1853_8067;
const SEEK_HEAD: u32 = 0x114D_9B74;
const SEEK: u32 = 0x4DBB;
const SEEK_ID: u32 = 0x53AB;
const SEEK_POSITION: u32 = 0x53AC;
const INFO: u32 = 0x1549_A966;
const TRACKS: u32 = 0x1654_AE6B;
const CLUSTER: u32 = 0x1F43_B675;
const CUES: u32 = 0x1C53_BB6B;

/// One coded frame of a track, with its time in milliseconds.
pub struct Frame {
    pub track: u8,
    pub ms: u64,
    pub key: bool,
    pub data: Vec<u8>,
}

/// What the muxer needs to know of each track.
pub enum Track {
    /// AV1: `codec_private` is the `av1C` record and the sequence header OBU.
    Av1 { width: u32, height: u32, codec_private: Vec<u8>, frame_ns: u64 },
    /// Vorbis: the three header packets.
    Vorbis { rate: u32, channels: u8, headers: Vec<Vec<u8>> },
}

/// The three Vorbis headers laced as Matroska's `A_VORBIS` codec private data wants them (Xiph lacing).
fn xiph_lace(headers: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![(headers.len() - 1) as u8];
    for h in &headers[..headers.len() - 1] {
        let mut n = h.len();
        while n >= 255 {
            out.push(255);
            n -= 255;
        }
        out.push(n as u8);
    }
    for h in headers {
        out.extend_from_slice(h);
    }
    out
}

fn track_entry(number: u8, track: &Track) -> Vec<u8> {
    let common = |kind: u64, codec: &str| vec![uint(0xD7, u64::from(number)), uint(0x73C5, u64::from(number)), uint(0x83, kind), uint(0x9C, 0), text(0x86, codec)];
    match track {
        Track::Av1 { width, height, codec_private, frame_ns } => {
            let mut c = common(1, "V_AV1");
            c.push(el(0x63A2, codec_private));
            c.push(uint(0x23_E383, *frame_ns));
            // BT.709 matrix, primaries and transfer, limited range: what the pictures were converted with
            let colour = master(0x55B0, &[uint(0x55B1, 1), uint(0x55B9, 1), uint(0x55BA, 1), uint(0x55BB, 1)]);
            c.push(master(0xE0, &[uint(0xB0, u64::from(*width)), uint(0xBA, u64::from(*height)), colour]));
            master(0xAE, &c)
        }
        Track::Vorbis { rate, channels, headers } => {
            let mut c = common(2, "A_VORBIS");
            c.push(el(0x63A2, &xiph_lace(headers)));
            c.push(master(0xE1, &[float(0xB5, f64::from(*rate)), uint(0x9F, u64::from(*channels))]));
            master(0xAE, &c)
        }
    }
}

/// Writes a WebM file: header and tracks first, then clusters as frames come, then the seek index; the sizes and
/// positions not known at the start are filled in by [`Muxer::finish`].
pub struct Muxer {
    out: BufWriter<File>,
    /// File offset of the Segment's data: positions in the seek head and cues count from here.
    segment_data: u64,
    segment_size_at: u64,
    cues_position_at: u64,
    duration_at: u64,
    cluster: Vec<u8>,
    cluster_ms: Option<u64>,
    cues: Vec<(u64, u64)>,
    last_ms: u64,
}

impl Muxer {
    pub fn create(path: &Path, tracks: &[Track]) -> Result<Self, String> {
        let file = File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut out = BufWriter::new(file);
        let io = |e: std::io::Error| e.to_string();
        let header = master(
            EBML,
            &[uint(0x4286, 1), uint(0x42F7, 1), uint(0x42F2, 4), uint(0x42F3, 8), text(0x4282, "webm"), uint(0x4287, 4), uint(0x4285, 2)],
        );
        out.write_all(&header).map_err(io)?;
        out.write_all(&id_bytes(SEGMENT)).map_err(io)?;
        let segment_size_at = header.len() as u64 + 4;
        out.write_all(&sized_vint(0, 8)).map_err(io)?;
        let segment_data = segment_size_at + 8;

        // seek head: Info, Tracks and Cues, each position an 8-byte number so Cues can be filled in at the end
        let info_body = [uint(0x2A_D7B1, 1_000_000), text(0x4D80, "SwapCraft"), text(0x5741, "SwapCraft"), float(0x4489, 0.0)].concat();
        let info = el(INFO, &info_body);
        let tracks_el = master(TRACKS, &tracks.iter().enumerate().map(|(i, t)| track_entry(i as u8 + 1, t)).collect::<Vec<_>>());
        let seek = |id: u32, pos: u64| master(SEEK, &[el(SEEK_ID, &id_bytes(id)), el(SEEK_POSITION, &pos.to_be_bytes())]);
        let probe_len = master(SEEK_HEAD, &[seek(INFO, 0), seek(TRACKS, 0), seek(CUES, 0)]).len() as u64;
        let info_pos = probe_len;
        let tracks_pos = info_pos + info.len() as u64;
        let seek_head = master(SEEK_HEAD, &[seek(INFO, info_pos), seek(TRACKS, tracks_pos), seek(CUES, 0)]);
        // the Cues position is the last 8 bytes of the seek head
        let cues_position_at = segment_data + seek_head.len() as u64 - 8;
        out.write_all(&seek_head).map_err(io)?;
        let duration_at = segment_data + info_pos + info.len() as u64 - 8;
        out.write_all(&info).map_err(io)?;
        out.write_all(&tracks_el).map_err(io)?;
        Ok(Self { out, segment_data, segment_size_at, cues_position_at, duration_at, cluster: Vec::new(), cluster_ms: None, cues: Vec::new(), last_ms: 0 })
    }

    fn position(&mut self) -> Result<u64, String> {
        self.out.stream_position().map_err(|e| e.to_string())
    }

    fn flush_cluster(&mut self) -> Result<(), String> {
        let Some(ms) = self.cluster_ms.take() else { return Ok(()) };
        let mut body = uint(0xE7, ms);
        body.append(&mut self.cluster);
        let bytes = el(CLUSTER, &body);
        self.out.write_all(&bytes).map_err(|e| e.to_string())
    }

    /// Adds a frame. Frames come in time order; a key frame of track 1 (the pictures) starts a cluster, so every cluster
    /// can be decoded from its start, and a cluster never spans more than 30 s (block times are 16-bit offsets).
    pub fn add(&mut self, frame: Frame) -> Result<(), String> {
        let video_key = frame.track == 1 && frame.key;
        let start_new = match self.cluster_ms {
            None => true,
            Some(start) => video_key || frame.ms.saturating_sub(start) > 30_000,
        };
        if start_new {
            self.flush_cluster()?;
            let at = self.position()? - self.segment_data;
            if video_key {
                self.cues.push((frame.ms, at));
            }
            self.cluster_ms = Some(frame.ms);
        }
        let start = self.cluster_ms.expect("a cluster is open");
        let offset = i16::try_from(frame.ms.saturating_sub(start)).unwrap_or(i16::MAX);
        let mut block = vec![0x80 | frame.track];
        block.extend_from_slice(&offset.to_be_bytes());
        block.push(if frame.key { 0x80 } else { 0 });
        block.extend_from_slice(&frame.data);
        self.cluster.extend(el(0xA3, &block));
        self.last_ms = self.last_ms.max(frame.ms);
        Ok(())
    }

    /// Writes the last cluster and the cues, then the sizes and positions left open; `duration_ms` is the length.
    pub fn finish(mut self, duration_ms: f64) -> Result<(), String> {
        self.flush_cluster()?;
        let cues_pos = self.position()? - self.segment_data;
        let points: Vec<Vec<u8>> =
            self.cues.iter().map(|&(ms, at)| master(0xBB, &[uint(0xB3, ms), master(0xB7, &[uint(0xF7, 1), uint(0xF1, at)])])).collect();
        if !points.is_empty() {
            self.out.write_all(&master(CUES, &points)).map_err(|e| e.to_string())?;
        }
        let end = self.position()?;
        let io = |e: std::io::Error| e.to_string();
        let mut patch = |at: u64, bytes: &[u8]| -> Result<(), String> {
            self.out.seek(SeekFrom::Start(at)).map_err(io)?;
            self.out.write_all(bytes).map_err(io)
        };
        patch(self.segment_size_at, &sized_vint(end - self.segment_data, 8))?;
        // without cues the seek entry points at the first cluster's place, harmless for players
        patch(self.cues_position_at, &(if points.is_empty() { 0 } else { cues_pos }).to_be_bytes())?;
        patch(self.duration_at, &duration_ms.max(self.last_ms as f64).to_be_bytes())?;
        self.out.flush().map_err(io)
    }
}

// ---- AV1 ----------------------------------------------------------------------------------------------------------

/// The OBUs of an AV1 temporal unit as (type, whole OBU bytes). rav1e writes every OBU with its size field.
fn obus(data: &[u8]) -> Vec<(u8, &[u8])> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let start = at;
        let header = data[at];
        let kind = (header >> 3) & 0x0F;
        at += 1 + usize::from(header & 0x04 != 0);
        let size = if header & 0x02 != 0 {
            let (mut v, mut shift) = (0usize, 0);
            while at < data.len() {
                let b = data[at];
                at += 1;
                v |= usize::from(b & 0x7F) << shift;
                shift += 7;
                if b & 0x80 == 0 {
                    break;
                }
            }
            v
        } else {
            data.len() - at
        };
        at = (at + size).min(data.len());
        out.push((kind, &data[start..at]));
    }
    out
}

const OBU_SEQUENCE_HEADER: u8 = 1;
const OBU_TEMPORAL_DELIMITER: u8 = 2;

/// A temporal unit as Matroska stores it: without its temporal delimiter.
fn strip_delimiters(data: &[u8]) -> Vec<u8> {
    obus(data).into_iter().filter(|(k, _)| *k != OBU_TEMPORAL_DELIMITER).flat_map(|(_, b)| b.to_vec()).collect()
}

/// A picture as 8-bit 4:2:0 YUV planes (BT.709, limited range).
struct Yuv {
    width: usize,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

/// Reads an uncompressed BMP (24 or 32 bits a pixel, either row order) into RGB rows, top row first.
fn read_bmp(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    let bad = || "FilmCraft wrote a picture that cannot be read".to_owned();
    if bytes.len() < 54 || &bytes[..2] != b"BM" {
        return Err(bad());
    }
    let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().expect("4 bytes"));
    let offset = u32_at(10) as usize;
    let width = i32::from_le_bytes(bytes[18..22].try_into().expect("4 bytes"));
    let height = i32::from_le_bytes(bytes[22..26].try_into().expect("4 bytes"));
    let bpp = u16::from_le_bytes([bytes[28], bytes[29]]);
    let compression = u32_at(30);
    if width <= 0 || height == 0 || !matches!(bpp, 24 | 32) || !matches!(compression, 0 | 3) {
        return Err(bad());
    }
    let (w, h) = (width as usize, height.unsigned_abs() as usize);
    let px = usize::from(bpp / 8);
    let stride = (w * px).div_ceil(4) * 4;
    if bytes.len() < offset + stride * h {
        return Err(bad());
    }
    let mut rgb = Vec::with_capacity(w * h * 3);
    for row in 0..h {
        let src_row = if height > 0 { h - 1 - row } else { row };
        let line = &bytes[offset + src_row * stride..][..w * px];
        for p in line.chunks_exact(px) {
            rgb.extend_from_slice(&[p[2], p[1], p[0]]);
        }
    }
    Ok((w, h, rgb))
}

fn to_yuv(w: usize, h: usize, rgb: &[u8]) -> Yuv {
    const KR: f32 = 0.2126;
    const KB: f32 = 0.0722;
    const KG: f32 = 1.0 - KR - KB;
    let luma = |r: f32, g: f32, b: f32| KR * r + KG * g + KB * b;
    let mut y = Vec::with_capacity(w * h);
    for p in rgb.chunks_exact(3) {
        let l = luma(f32::from(p[0]), f32::from(p[1]), f32::from(p[2]));
        y.push((16.0 + l * 219.0 / 255.0).round().clamp(0.0, 255.0) as u8);
    }
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let (mut u, mut v) = (Vec::with_capacity(cw * ch), Vec::with_capacity(cw * ch));
    for cy in 0..ch {
        for cx in 0..cw {
            let (mut r, mut g, mut b, mut n) = (0f32, 0f32, 0f32, 0f32);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (x, yy) = (2 * cx + dx, 2 * cy + dy);
                if x < w && yy < h {
                    let i = (yy * w + x) * 3;
                    r += f32::from(rgb[i]);
                    g += f32::from(rgb[i + 1]);
                    b += f32::from(rgb[i + 2]);
                    n += 1.0;
                }
            }
            let (r, g, b) = (r / n, g / n, b / n);
            let l = luma(r, g, b);
            u.push((128.0 + (b - l) / (2.0 * (1.0 - KB)) * 224.0 / 255.0).round().clamp(0.0, 255.0) as u8);
            v.push((128.0 + (r - l) / (2.0 * (1.0 - KR)) * 224.0 / 255.0).round().clamp(0.0, 255.0) as u8);
        }
    }
    Yuv { width: w, y, u, v }
}

/// rav1e's speed preset: 10 is its fastest; AV1 in pure Rust is slow, and this keeps a minute of HD video within
/// minutes on a laptop. Quality is rav1e's default quantizer (100 of 255).
const SPEED: u8 = 10;

/// The AV1 encoder, opened on the first picture (its size is only known then).
struct Av1 {
    ctx: Context<u8>,
    fps: (u64, u64),
}

impl Av1 {
    fn new(width: usize, height: usize, fps: (u64, u64)) -> Result<Self, String> {
        let mut enc = EncoderConfig::with_speed_preset(SPEED);
        enc.width = width;
        enc.height = height;
        enc.time_base = Rational::new(fps.1, fps.0);
        enc.bit_depth = 8;
        enc.chroma_sampling = ChromaSampling::Cs420;
        enc.pixel_range = PixelRange::Limited;
        enc.color_description = Some(ColorDescription {
            color_primaries: ColorPrimaries::BT709,
            transfer_characteristics: TransferCharacteristics::BT709,
            matrix_coefficients: MatrixCoefficients::BT709,
        });
        // a key frame at least every 5 s, so a player can jump anywhere quickly
        enc.max_key_frame_interval = (5 * fps.0).div_ceil(fps.1).max(1);
        enc.min_key_frame_interval = 1;
        let cfg = Config::new().with_encoder_config(enc).with_threads(0);
        let ctx = cfg.new_context().map_err(|e| format!("the AV1 encoder refused this picture size ({width}x{height}): {e}"))?;
        Ok(Self { ctx, fps })
    }

    fn send(&mut self, pic: Option<&Yuv>) -> Result<(), String> {
        match pic {
            Some(p) => {
                let mut f = self.ctx.new_frame();
                f.planes[0].copy_from_raw_u8(&p.y, p.width, 1);
                f.planes[1].copy_from_raw_u8(&p.u, p.width.div_ceil(2), 1);
                f.planes[2].copy_from_raw_u8(&p.v, p.width.div_ceil(2), 1);
                self.ctx.send_frame(f).map_err(|e| format!("AV1 encoder: {e}"))
            }
            None => {
                self.ctx.flush();
                Ok(())
            }
        }
    }

    /// The packets ready now: (frame number, key frame, data). `done` is set once the flushed encoder is empty.
    fn take(&mut self, done: &mut bool) -> Result<Vec<(u64, bool, Vec<u8>)>, String> {
        let mut out = Vec::new();
        loop {
            match self.ctx.receive_packet() {
                Ok(p) => out.push((p.input_frameno, p.frame_type == FrameType::KEY, p.data)),
                Err(EncoderStatus::Encoded) => continue,
                Err(EncoderStatus::NeedMoreData) => break,
                Err(EncoderStatus::LimitReached) => {
                    *done = true;
                    break;
                }
                Err(e) => return Err(format!("AV1 encoder: {e}")),
            }
        }
        Ok(out)
    }

    fn ms(&self, frame: u64) -> u64 {
        frame * 1000 * self.fps.1 / self.fps.0
    }
}

// ---- the conversion -----------------------------------------------------------------------------------------------

/// A FilmCraft export can take long on a long chunk only if something hung.
const CHUNK_LIMIT: Duration = Duration::from_secs(1800);

/// About this much picture data is on disk at once (one chunk of BMP frames).
const CHUNK_BYTES: u64 = 256 << 20;

fn stopped() -> bool {
    job::cancel_flag().is_some_and(|f| f.load(std::sync::atomic::Ordering::Relaxed))
}

/// Runs a FilmCraft script on `src`: import, sequence, then `export` (the `file.exportMedia` parameters).
fn film_export(cli: &Path, src: &Path, tmp: &Path, mut export: Map<String, Value>, target: &Path) -> Result<Value, String> {
    export.insert("path".into(), json!(target.to_string_lossy()));
    export.insert("wait".into(), json!(true));
    let lines = [
        json!({ "id": "file.import", "params": { "paths": [src.to_string_lossy()] } }),
        json!({ "id": "file.newSequence", "params": { "name": "swapcraft", "fromItem": 1 } }),
        json!({ "id": "file.exportMedia", "params": Value::Object(export) }),
    ];
    let script = tmp.join("webm.jsonl");
    fs::write(&script, lines.iter().map(Value::to_string).collect::<Vec<_>>().join("\n") + "\n").map_err(|e| e.to_string())?;
    let mut cmd = Command::new(cli);
    cmd.arg("run").arg(&script);
    job::run_command_for(&mut cmd, tmp, CHUNK_LIMIT)?;
    let said = fs::read_to_string(tmp.join("stdout.txt")).unwrap_or_default();
    let last = said.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).last().unwrap_or(Value::Null);
    if last["ok"] == false {
        return Err(last["error"].as_str().unwrap_or("FilmCraft could not export the pictures").to_owned());
    }
    Ok(last["result"].clone())
}

/// The audio packets with their times in ms: within a page the packets are spread evenly between the end of the page
/// before and the end of their own (Vorbis packets vary in length; Matroska readers time Vorbis from the stream).
fn audio_frames(p: &crate::vorbis::Packets) -> Vec<Frame> {
    let mut out = Vec::with_capacity(p.audio.len());
    let mut i = 0;
    let mut page_start = 0i64;
    while i < p.audio.len() {
        let g = p.audio[i].1;
        let n = p.audio[i..].iter().take_while(|(_, pg)| *pg == g).count();
        for k in 0..n {
            let at = page_start + (g.max(page_start) - page_start) * k as i64 / n as i64;
            out.push(Frame { track: 2, ms: (at.max(0) as u64) * 1000 / u64::from(p.rate), key: true, data: p.audio[i + k].0.clone() });
        }
        page_start = g.max(page_start);
        i += n;
    }
    out
}

/// Converts `src` to WebM into `out_dir`. `params` are the video app's export settings: `scale` (a fraction of the
/// picture size) and `audio=false` are honoured.
pub fn from_video(cli: &Path, src: &Path, probed: Option<&Value>, params: &Map<String, Value>, tmp: &Path, out_dir: &Path, stem: &str) -> Result<PathBuf, String> {
    let video = probed.and_then(|p| p.get("video")).filter(|v| v.is_object()).ok_or("This file has no pictures to make a WebM video of.")?;
    let num = video["frame_rate"]["num"].as_u64().filter(|n| *n > 0).unwrap_or(25);
    let den = video["frame_rate"]["den"].as_u64().filter(|n| *n > 0).unwrap_or(1);
    let seconds = probed.and_then(|p| p["duration"].as_f64()).map_or(0.0, |t| t / 254_016_000_000.0);
    if seconds <= 0.0 {
        return Err("FilmCraft cannot tell how long this video is.".to_owned());
    }
    let scale = params.get("scale").and_then(Value::as_f64).unwrap_or(1.0).clamp(0.05, 1.0);
    let want_audio = params.get("audio") != Some(&json!(false)) && probed.and_then(|p| p["audio_streams"].as_array()).is_some_and(|a| !a.is_empty());

    // the sound first: it is small, and its packets are interleaved with the pictures as they come
    let audio = if want_audio {
        let wav = tmp.join("sound.wav");
        let mut export = Map::new();
        export.insert("format".into(), json!("wav"));
        film_export(cli, src, tmp, export, &wav)?;
        let ogg = crate::vorbis::encode_wav(&wav, Vec::new(), crate::vorbis::QUALITY)?;
        let _ = fs::remove_file(&wav);
        Some(crate::vorbis::packets(&ogg)?)
    } else {
        None
    };
    if stopped() {
        return Err(job::CANCELLED.to_owned());
    }

    let w = video["width"].as_f64().unwrap_or(1920.0) * scale;
    let h = video["height"].as_f64().unwrap_or(1080.0) * scale;
    let frame_bytes = (w * h * 3.0).max(1.0) as u64;
    let per_chunk = (CHUNK_BYTES / frame_bytes).clamp(8, 240);
    let total_frames = (seconds * num as f64 / den as f64).ceil() as u64;

    let target = tmp.join("out.webm");
    let mut mux: Option<Muxer> = None;
    let mut enc: Option<Av1> = None;
    let mut pending: Vec<(u64, bool, Vec<u8>)> = Vec::new();
    let mut audio_left: std::collections::VecDeque<Frame> = audio.as_ref().map(audio_frames).unwrap_or_default().into();
    let frames_dir = tmp.join("frames");
    let mut sent = 0u64;
    let mut done = false;

    // writes the encoded pictures (and the sound up to each one) once the muxer exists
    let drain = |mux: &mut Muxer, enc: &Av1, packets: Vec<(u64, bool, Vec<u8>)>, audio_left: &mut std::collections::VecDeque<Frame>| -> Result<(), String> {
        for (n, key, data) in packets {
            let ms = enc.ms(n);
            while audio_left.front().is_some_and(|a| a.ms < ms) {
                mux.add(audio_left.pop_front().expect("front"))?;
            }
            mux.add(Frame { track: 1, ms, key, data: strip_delimiters(&data) })?;
        }
        Ok(())
    };

    let mut chunk = 0u64;
    while sent < total_frames && !done {
        if stopped() {
            return Err(job::CANCELLED.to_owned());
        }
        let first = chunk * per_chunk;
        let _ = fs::remove_dir_all(&frames_dir);
        fs::create_dir_all(&frames_dir).map_err(|e| e.to_string())?;
        let mut export = Map::new();
        export.insert("format".into(), json!("bmp"));
        export.insert("audio".into(), json!(false));
        export.insert("scale".into(), json!(scale));
        export.insert("range".into(), json!("custom"));
        // FilmCraft exports the frames a range overlaps: from frame k to frame k+N exactly is N frames (checked on
        // its demo at 23.976 fps), so chunks cut on frame boundaries share none
        let at = |f: u64| f as f64 * den as f64 / num as f64;
        export.insert("startSeconds".into(), json!(at(first)));
        export.insert("endSeconds".into(), json!(at(first + per_chunk).min(seconds)));
        let result = film_export(cli, src, tmp, export, &frames_dir.join("f.bmp"))?;
        let mut files: Vec<PathBuf> = fs::read_dir(&frames_dir).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "bmp")).collect();
        files.sort();
        // a rounding at the edge must not repeat a frame in the next chunk
        files.truncate(per_chunk as usize);
        if files.is_empty() {
            if result["result"]["frames"].as_u64() == Some(0) || sent > 0 {
                break;
            }
            return Err("FilmCraft exported no pictures of this video.".to_owned());
        }
        for f in &files {
            if stopped() {
                return Err(job::CANCELLED.to_owned());
            }
            let (fw, fh, rgb) = read_bmp(&fs::read(f).map_err(|e| e.to_string())?)?;
            let _ = fs::remove_file(f);
            let pic = to_yuv(fw, fh, &rgb);
            if enc.is_none() {
                enc = Some(Av1::new(fw, fh, (num, den))?);
            }
            let e = enc.as_mut().expect("encoder");
            e.send(Some(&pic))?;
            sent += 1;
            pending.extend(e.take(&mut done)?);
            // the muxer needs the sequence header, which comes with the first packet
            if mux.is_none()
                && let Some((_, _, first_packet)) = pending.first()
            {
                let e = enc.as_ref().expect("encoder");
                let mut private = e.ctx.container_sequence_header();
                if let Some((_, seq)) = obus(first_packet).into_iter().find(|(k, _)| *k == OBU_SEQUENCE_HEADER) {
                    private.extend_from_slice(seq);
                }
                let frame_ns = 1_000_000_000 * den / num;
                let mut tracks = vec![Track::Av1 { width: fw as u32, height: fh as u32, codec_private: private, frame_ns }];
                if let Some(a) = &audio {
                    tracks.push(Track::Vorbis { rate: a.rate, channels: a.channels, headers: a.headers.clone() });
                }
                mux = Some(Muxer::create(&target, &tracks)?);
            }
            if let Some(m) = mux.as_mut() {
                drain(m, enc.as_ref().expect("encoder"), std::mem::take(&mut pending), &mut audio_left)?;
            }
        }
        chunk += 1;
    }
    let Some(e) = enc.as_mut() else { return Err("FilmCraft exported no pictures of this video.".to_owned()) };
    e.send(None)?;
    let mut finished = false;
    while !finished {
        pending.extend(e.take(&mut finished)?);
        if stopped() {
            return Err(job::CANCELLED.to_owned());
        }
    }
    let mut m = mux.ok_or("the AV1 encoder gave no pictures")?;
    drain(&mut m, enc.as_ref().expect("encoder"), pending, &mut audio_left)?;
    for a in audio_left {
        m.add(a)?;
    }
    let length_ms = sent as f64 * 1000.0 * den as f64 / num as f64;
    m.finish(length_ms)?;
    let _ = fs::remove_dir_all(&frames_dir);
    job::deliver(&target, out_dir, &format!("{stem}.webm"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ebml_sizes() {
        assert_eq!(vint(0), [0x80]);
        assert_eq!(vint(126), [0xFE]);
        // 127 is the all-ones "unknown" value in one byte: two bytes are needed
        assert_eq!(vint(127), [0x40, 0x7F]);
        assert_eq!(sized_vint(5, 8), [0x01, 0, 0, 0, 0, 0, 0, 5]);
        assert_eq!(id_bytes(0xA3), [0xA3]);
        assert_eq!(id_bytes(EBML), [0x1A, 0x45, 0xDF, 0xA3]);
        assert_eq!(uint(0xD7, 1), [0xD7, 0x81, 0x01]);
    }

    #[test]
    fn xiph_lacing() {
        let laced = xiph_lace(&[vec![1; 30], vec![2; 300], vec![3; 5]]);
        assert_eq!(&laced[..4], &[2, 30, 255, 45]);
        assert_eq!(laced.len(), 4 + 335);
    }

    #[test]
    fn obus_and_delimiters() {
        // temporal delimiter (type 2, size 0), then a sequence header (type 1) of 2 bytes
        let tu = [0x12, 0x00, 0x0A, 0x02, 0xAA, 0xBB];
        let parsed = obus(&tu);
        assert_eq!(parsed.iter().map(|(k, _)| *k).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(strip_delimiters(&tu), [0x0A, 0x02, 0xAA, 0xBB]);
    }

    #[test]
    fn bmp_rows_and_colours() {
        // 2x2, 24-bit, bottom-up: bottom row blue, white; top row red, green
        let mut b = vec![0u8; 54];
        b[..2].copy_from_slice(b"BM");
        b[10] = 54;
        b[14] = 40;
        b[18] = 2;
        b[22] = 2;
        b[26] = 1;
        b[28] = 24;
        b.extend_from_slice(&[255, 0, 0, 255, 255, 255, 0, 0]);
        b.extend_from_slice(&[0, 0, 255, 0, 255, 0, 0, 0]);
        let (w, h, rgb) = read_bmp(&b).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(rgb, [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]);
        let yuv = to_yuv(w, h, &rgb);
        assert_eq!(yuv.y[3], 235, "white is 235 in limited range");
        assert_eq!((yuv.u.len(), yuv.v.len()), (1, 1));
    }

    /// The real FilmCraft: its demo exported as a short MP4, then that converted to WebM with sound. The result is
    /// checked by FilmCraft itself, which reads WebM (skipped without FilmCraft).
    #[test]
    fn real_engine_makes_a_webm_that_filmcraft_reads_back() {
        let Some(cli) = crate::engine::FILMCRAFT.find() else { return };
        let dir = std::env::temp_dir().join(format!("vf_webm_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mp4 = dir.join("demo.mp4");
        let made = Command::new(&cli).args(["--demo", "export"]).arg(&mp4).args(["--format", "h264", "--scale", "0.15", "--range", "custom", "--start", "0", "--end", "3"]).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        let spec = job::Spec { cli: cli.clone(), out_ext: "webm".into(), extra_args: vec![], env: vec![] };
        let started = std::time::Instant::now();
        let webm = crate::film::convert(&spec, &mp4, &dir.join("o")).expect("webm");
        eprintln!("webm in {:?}, {} bytes", started.elapsed(), fs::metadata(&webm).unwrap().len());
        assert_eq!(webm.file_name().unwrap(), "demo.webm");
        let out = Command::new(&cli).arg("probe").arg(&webm).output().unwrap();
        let v: Value = serde_json::from_slice(&out.stdout).expect("FilmCraft probes the WebM");
        eprintln!("{v}");
        assert!(v["video"]["codec"].as_str().unwrap_or("").contains("AV1"), "{v}");
        assert_eq!(v["audio_streams"][0]["codec"].as_str().map(str::to_lowercase).as_deref(), Some("vorbis"), "{v}");
        let secs = v["duration"].as_f64().unwrap() / 254_016_000_000.0;
        assert!((secs - 3.0).abs() < 0.3, "about 3 s long: {secs}");
        let _ = fs::remove_dir_all(&dir);
    }
}
