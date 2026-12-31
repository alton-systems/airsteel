// SPDX-License-Identifier: GPL-3.0-or-later
//! From what an input hears to a file that starts on a bar: `Ears` in the
//! input's callback, a `Recorder` on a normal thread. It opens no device, so
//! that tests can be one.

use std::collections::VecDeque;
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use rtrb::{Consumer, Producer, RingBuffer};

use crate::link::Mark;
use crate::timeline::{Stamp, Timeline};

/// How much waits between the two, in seconds: a disk may take its time.
const WAITING: usize = 10;
/// The folder for takes, beside the song.
pub const FOLDER: &str = "gravacoes";
/// What a sample of 24 bits is multiplied by.
const FULL_SCALE: f32 = 8_388_608.0;

/// Which channels of a device are recorded: one, or two that are a stereo
/// pair. From 1, as they are written on an interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channels {
    One(u16),
    Pair(u16, u16),
}

impl Channels {
    pub fn new(channels: &[u16]) -> Result<Self, String> {
        match *channels {
            [one] if one > 0 => Ok(Self::One(one)),
            [left, right] if left > 0 && right > 0 && left != right => Ok(Self::Pair(left, right)),
            _ => Err("an input is one channel, or two different ones, from 1".into()),
        }
    }

    pub fn count(self) -> u16 {
        match self {
            Self::One(_) => 1,
            Self::Pair(..) => 2,
        }
    }

    pub fn last(self) -> u16 {
        match self {
            Self::One(one) => one,
            Self::Pair(left, right) => left.max(right),
        }
    }

    pub fn numbers(self) -> Vec<u16> {
        match self {
            Self::One(one) => vec![one],
            Self::Pair(left, right) => vec![left, right],
        }
    }

    /// Those of one frame, which has at least [`Self::last`].
    fn of(self, frame: &[f32]) -> impl Iterator<Item = f32> {
        let (first, second) = match self {
            Self::One(one) => (one, None),
            Self::Pair(left, right) => (left, Some(right)),
        };
        let at = |channel: u16| frame[usize::from(channel) - 1];
        std::iter::once(at(first)).chain(second.map(at))
    }
}

impl std::fmt::Display for Channels {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::One(one) => write!(f, "{one}"),
            Self::Pair(left, right) => write!(f, "{left}+{right}"),
        }
    }
}

/// The end that is in the input's callback.
pub struct Ears {
    channels: Channels,
    /// Of the device.
    all: usize,
    samples: Producer<f32>,
    stamps: Producer<Stamp>,
    frame: u64,
}

/// What it heard, on its way to a [`Recorder`].
pub struct Heard {
    channels: Channels,
    samples: Consumer<f32>,
    stamps: Consumer<Stamp>,
}

/// `all` is how many channels the device has.
pub fn ears(channels: Channels, all: u16, sample_rate: u32) -> Result<(Ears, Heard), String> {
    if channels.last() > all {
        return Err(format!(
            "the input has {all} channels, and no {}",
            channels.last()
        ));
    }
    let samples = sample_rate as usize * WAITING * usize::from(channels.count());
    let (samples_in, samples_out) = RingBuffer::new(samples);
    let (stamps_in, stamps_out) = RingBuffer::new(4096);
    let ears = Ears {
        channels,
        all: usize::from(all),
        samples: samples_in,
        stamps: stamps_in,
        frame: 0,
    };
    let heard = Heard {
        channels,
        samples: samples_out,
        stamps: stamps_out,
    };
    Ok((ears, heard))
}

impl Ears {
    /// Takes in what the device brings, all channels interleaved; `nanos` is
    /// when its first frame was captured. It is the whole of the callback: it
    /// allocates nothing, and waits for nobody.
    pub fn hear(&mut self, block: &[f32], nanos: i64) {
        let frames = block.len() / self.all;
        let samples = frames * usize::from(self.channels.count());
        // Nobody has read for seconds. All of the block or none of it: what
        // is lost isn't counted, and so shows as a slip.
        let Ok(room) = self.samples.write_chunk_uninit(samples) else {
            return;
        };
        let channels = self.channels;
        room.fill_from_iter(block.chunks_exact(self.all).flat_map(|f| channels.of(f)));
        let _ = self.stamps.push(Stamp {
            frame: self.frame,
            nanos,
        });
        self.frame += frames as u64;
    }
}

/// Where a take goes.
pub enum Place {
    /// It must not be there yet.
    File(PathBuf),
    Memory,
}

/// A take that has ended.
#[derive(Debug, PartialEq)]
pub struct Taken {
    /// Where it was asked to go.
    pub file: Option<PathBuf>,
    /// And if that was memory.
    pub samples: Vec<f32>,
    pub frames: u64,
    /// The loudest sample, from 0 to 1. At 1 it was too loud for the input.
    pub peak: f32,
    /// By how much the sound and the score moved apart from the first bar to
    /// the end, in milliseconds. More than a few means that some was lost on
    /// the way, and that the take is out of time from there on.
    pub slip_ms: f64,
}

/// What happened to a take.
#[derive(Debug, PartialEq)]
pub enum Told {
    Started(Option<PathBuf>),
    Taken(Taken),
    /// It was stopped before its first bar, and there is no file.
    Cancelled,
    Failed(String),
}

pub struct Recorder {
    sample_rate: u32,
    channels: usize,
    heard: Heard,
    /// The score's sound, at the ear, and the input's, at the microphone.
    played: Timeline,
    captured: Timeline,
    /// What the system doesn't know of the way there and back.
    latency_nanos: i64,
    /// What came in and wasn't written: a second of it, or the start of a take.
    kept: VecDeque<f32>,
    /// The frame it starts with.
    kept_from: u64,
    take: Option<Take>,
    /// The loudest sample that came in since somebody asked.
    loudest: f32,
    /// What there is to tell of a take that has ended.
    wave: Vec<f32>,
}

enum Take {
    /// The bar before it plays.
    CountIn(Place),
    Running(Box<Running>),
}

struct Running {
    /// The score's frame it starts on, and the input's.
    starts: u64,
    from: i64,
    /// The input's, less the score's, in nanoseconds, when it started.
    apart: i64,
    /// In frames, once it is known.
    length: Option<u64>,
    /// The score's frame that ends it.
    ends: u64,
    written: u64,
    peak: f32,
    /// The frames in a hundredth of a second, the loudest of this one, and
    /// those before it that nobody has asked for.
    each: u64,
    now: f32,
    wave: Vec<f32>,
    file: Option<PathBuf>,
    writer: Writer,
}

enum Writer {
    File(hound::WavWriter<BufWriter<File>>),
    Memory(Vec<f32>),
}

impl Recorder {
    /// `latency_ms` is what was measured for this input and output: how much
    /// later than the system says a sound comes back.
    pub fn new(heard: Heard, sample_rate: u32, latency_ms: f64) -> Self {
        Self {
            sample_rate,
            channels: usize::from(heard.channels.count()),
            heard,
            played: Timeline::new(sample_rate),
            captured: Timeline::new(sample_rate),
            latency_nanos: (latency_ms * 1e6) as i64,
            kept: VecDeque::new(),
            kept_from: 0,
            take: None,
            loudest: 0.0,
            wave: Vec::new(),
        }
    }

    /// When a frame of the score is heard.
    pub fn played(&mut self, stamp: Stamp) {
        self.played.push(stamp);
    }

    /// Whether it knows both times well enough to start: some 1.5 s after it
    /// was made.
    pub fn is_ready(&self) -> bool {
        self.apart().is_some()
    }

    pub fn has_take(&self) -> bool {
        self.take.is_some()
    }

    /// Waits for the next [`Mark`] to start one.
    pub fn arm(&mut self, place: Place) -> Result<(), String> {
        if self.take.is_some() {
            return Err("a take is being recorded".into());
        }
        if !self.is_ready() {
            return Err("the input isn't ready yet".into());
        }
        if let Place::File(path) = &place {
            // Said now, and not after the bar that counts in.
            if path.exists() {
                return Err(format!("{} is there already", path.display()));
            }
            if let Some(folder) = path.parent().filter(|f| *f != Path::new("")) {
                std::fs::create_dir_all(folder)
                    .map_err(|e| format!("{}: {e}", folder.display()))?;
            }
        }
        self.take = Some(Take::CountIn(place));
        Ok(())
    }

    /// Waits no more: nobody was told to play.
    pub fn forget(&mut self) {
        self.take = None;
    }

    /// To call often, after every mark there is and every frame played.
    pub fn poll(&mut self, marks: impl IntoIterator<Item = Mark>) -> Vec<Told> {
        while let Ok(stamp) = self.heard.stamps.pop() {
            self.captured.push(stamp);
        }
        let ready = self.heard.samples.slots();
        if let Ok(chunk) = self.heard.samples.read_chunk(ready) {
            for sample in chunk {
                if sample.is_finite() {
                    self.loudest = self.loudest.max(sample.abs().min(1.0));
                }
                self.kept.push_back(sample);
            }
        }
        let mut told = Vec::new();
        for mark in marks {
            let done = match mark {
                Mark::Starts(frame) => self.start(frame),
                Mark::Ends(frame) => self.end(frame),
            };
            told.extend(done);
        }
        told.extend(self.write());
        told
    }

    /// Since the last time: the loudest sample that came in, and of a take, the
    /// loudest of each hundredth of a second of it.
    pub fn level(&mut self) -> (f32, Vec<f32>) {
        let mut wave = std::mem::take(&mut self.wave);
        if let Some(Take::Running(running)) = &mut self.take {
            wave.append(&mut running.wave);
        }
        (std::mem::take(&mut self.loudest), wave)
    }

    /// The nanoseconds from the score's frame 0, as heard, to the input's.
    fn apart(&self) -> Option<i64> {
        Some(self.captured.zero()? - self.played.zero()?)
    }

    fn start(&mut self, starts: u64) -> Option<Told> {
        let place = match self.take.take()? {
            Take::CountIn(place) => place,
            running @ Take::Running(_) => {
                self.take = Some(running);
                return None;
            }
        };
        let made = self
            .apart()
            .ok_or_else(|| "the input stopped".to_owned())
            .and_then(|apart| Ok((apart, Writer::new(&place, self.sample_rate, self.channels)?)));
        let (apart, writer) = match made {
            Ok(made) => made,
            Err(message) => return Some(Told::Failed(message)),
        };
        let late = i128::from(self.latency_nanos - apart) * i128::from(self.sample_rate);
        let late = (late + 500_000_000).div_euclid(1_000_000_000) as i64;
        let file = match place {
            Place::File(file) => Some(file),
            Place::Memory => None,
        };
        self.take = Some(Take::Running(Box::new(Running {
            starts,
            from: starts as i64 + late,
            apart,
            length: None,
            ends: 0,
            written: 0,
            peak: 0.0,
            each: u64::from(self.sample_rate / 100).max(1),
            now: 0.0,
            wave: Vec::new(),
            file: file.clone(),
            writer,
        })));
        Some(Told::Started(file))
    }

    fn end(&mut self, frame: u64) -> Option<Told> {
        let Take::Running(running) = self.take.as_mut()? else {
            self.take = None;
            return Some(Told::Cancelled);
        };
        if running.length.is_none() {
            running.length = Some(frame.saturating_sub(running.starts));
            running.ends = frame;
        }
        None
    }

    /// Writes what has come of the take, and ends it if that is all.
    fn write(&mut self) -> Option<Told> {
        let Some(Take::Running(running)) = &mut self.take else {
            // A take may start a little before now.
            let second = self.sample_rate as usize * self.channels;
            let extra = self.kept.len().saturating_sub(second);
            self.kept.drain(..extra);
            self.kept_from += (extra / self.channels) as u64;
            return None;
        };
        let failed = running.write(&mut self.kept, &mut self.kept_from, self.channels);
        // An input that is gone never brings the rest.
        let gone = running.length.is_some()
            && self.played.last() > running.ends + 3 * u64::from(self.sample_rate);
        if failed.is_ok() && !gone && running.length != Some(running.written) {
            return None;
        }
        let apart = self.apart();
        let Take::Running(mut running) = self.take.take()? else {
            return None;
        };
        self.wave.append(&mut running.wave);
        let slip = apart.map_or(0, |apart| apart - running.apart);
        let taken = failed.and_then(|()| running.finish(slip as f64 / 1e6));
        Some(taken.map_or_else(Told::Failed, Told::Taken))
    }
}

impl Running {
    fn write(
        &mut self,
        kept: &mut VecDeque<f32>,
        kept_from: &mut u64,
        channels: usize,
    ) -> Result<(), String> {
        let left = |written: u64, length: Option<u64>| length.map_or(u64::MAX, |l| l - written);
        // A stop may come after what it cuts was written.
        if let Some(length) = &mut self.length {
            *length = (*length).max(self.written);
        }
        // What came before the take, or the silence there was no input for.
        let next = self.from + self.written as i64;
        let early = next - *kept_from as i64;
        if early > 0 {
            let frames = (early as usize).min(kept.len() / channels);
            kept.drain(..frames * channels);
            *kept_from += frames as u64;
        } else {
            for _ in 0..early.unsigned_abs().min(left(self.written, self.length)) {
                self.frame(&[0.0, 0.0][..channels])?;
            }
        }
        if self.from + self.written as i64 == *kept_from as i64 {
            let here = (kept.len() / channels) as u64;
            for _ in 0..here.min(left(self.written, self.length)) {
                let mut frame = [0.0; 2];
                for (slot, sample) in frame.iter_mut().zip(kept.drain(..channels)) {
                    *slot = sample;
                }
                *kept_from += 1;
                self.frame(&frame[..channels])?;
            }
        }
        Ok(())
    }

    fn frame(&mut self, frame: &[f32]) -> Result<(), String> {
        for sample in frame {
            let sample = if sample.is_finite() { *sample } else { 0.0 };
            self.now = self.now.max(sample.abs().min(1.0));
            match &mut self.writer {
                Writer::Memory(samples) => samples.push(sample),
                Writer::File(file) => {
                    let whole = (sample * FULL_SCALE).round();
                    let whole = whole.clamp(-FULL_SCALE, FULL_SCALE - 1.0) as i32;
                    file.write_sample(whole)
                        .map_err(|e| failed(self.file.as_deref(), &e))?;
                }
            }
        }
        self.written += 1;
        self.peak = self.peak.max(self.now);
        if self.written.is_multiple_of(self.each) {
            self.wave.push(std::mem::take(&mut self.now));
        }
        // The header too, once a second or so: after a crash there is a take.
        if self.written.is_multiple_of(1 << 16)
            && let Writer::File(file) = &mut self.writer
        {
            file.flush().map_err(|e| failed(self.file.as_deref(), &e))?;
        }
        Ok(())
    }

    fn finish(self, slip_ms: f64) -> Result<Taken, String> {
        let samples = match self.writer {
            Writer::Memory(samples) => samples,
            Writer::File(writer) => {
                let path = self.file.as_deref();
                writer.finalize().map_err(|e| failed(path, &e))?;
                // It is the original: nothing changes it, not even by mistake.
                let read_only = |path: &Path| {
                    let mut rights = std::fs::metadata(path)?.permissions();
                    rights.set_readonly(true);
                    std::fs::set_permissions(path, rights)
                };
                path.map_or(Ok(()), read_only)
                    .map_err(|e| failed(path, &e))?;
                Vec::new()
            }
        };
        Ok(Taken {
            file: self.file,
            samples,
            frames: self.written,
            peak: self.peak,
            slip_ms,
        })
    }
}

fn failed(file: Option<&Path>, e: &dyn std::fmt::Display) -> String {
    let file = file.unwrap_or(Path::new("the take"));
    format!("{}: {e}", file.display())
}

impl Writer {
    fn new(place: &Place, sample_rate: u32, channels: usize) -> Result<Self, String> {
        let Place::File(path) = place else {
            return Ok(Self::Memory(Vec::new()));
        };
        let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
        let spec = hound::WavSpec {
            channels: channels as u16,
            sample_rate,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        // Never over another file, even one that has just appeared.
        let file = File::create_new(path).map_err(|e| failed(&e))?;
        let mut writer =
            hound::WavWriter::new(BufWriter::new(file), spec).map_err(|e| failed(&e))?;
        writer.flush().map_err(|e| failed(&e))?;
        Ok(Self::File(writer))
    }
}

/// A name nobody has used, in the folder for takes beside a song: one more
/// than the highest there is, so that a take that was thrown away doesn't
/// give its name to another.
pub fn new_file(beside: &Path, song: &str) -> Result<PathBuf, String> {
    if song.is_empty() || song.len() > 100 || song.starts_with('.') || song.contains(['/', '\0']) {
        return Err(format!("{song:?} can't be the name of a take"));
    }
    let folder = beside.join(FOLDER);
    let files = std::fs::read_dir(&folder).into_iter().flatten().flatten();
    let last = files
        .filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            let number = name.strip_prefix(song)?.strip_prefix('-')?;
            number.strip_suffix(".wav")?.parse::<u32>().ok()
        })
        .max();
    let next = last.map_or(Some(1), |last| last.checked_add(1));
    let next = next.ok_or("there are too many takes")?;
    Ok(folder.join(format!("{song}-{next}.wav")))
}
