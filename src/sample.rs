// SPDX-License-Identifier: GPL-3.0-or-later
//! WAV files, read whole into memory before anything plays them.

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use fundsp::math::spline;

pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// What a file may grow to in memory, once at the engine's sample rate.
pub const MAX_FRAMES: usize = 32 * 1024 * 1024;

/// A sound in stereo, at the engine's sample rate.
#[derive(Debug, PartialEq)]
pub struct Sample {
    pub frames: Vec<[f32; 2]>,
}

/// The samples in use, by file.
///
/// It keeps a handle on each one it gave out until nobody else has any, so
/// the last handle is never dropped, and the memory never freed, in the
/// audio callback.
pub struct SampleBank {
    sample_rate: u32,
    folder: PathBuf,
    by_file: HashMap<PathBuf, (Stamp, Arc<Sample>)>,
    /// Older contents of files that changed, while something still plays them.
    replaced: Vec<Arc<Sample>>,
}

/// Tells that a file changed.
type Stamp = (Option<SystemTime>, u64);

impl SampleBank {
    /// Relative paths start at `folder`.
    pub fn new(sample_rate: u32, folder: impl Into<PathBuf>) -> Self {
        Self {
            sample_rate,
            folder: folder.into(),
            by_file: HashMap::new(),
            replaced: Vec::new(),
        }
    }

    pub fn load(&mut self, file: &str) -> Result<Arc<Sample>, String> {
        let path = self.folder.join(file);
        let failed = |e: &dyn std::fmt::Display| format!("sample {}: {e}", path.display());
        // Checked before opening it: opening a pipe would wait forever.
        let meta = std::fs::metadata(&path).map_err(|e| failed(&e))?;
        if !meta.is_file() {
            return Err(failed(&"not a file"));
        }
        if meta.len() > MAX_FILE_BYTES {
            return Err(failed(&format!("over {} MiB", MAX_FILE_BYTES >> 20)));
        }
        let stamp = (meta.modified().ok(), meta.len());
        if let Some((known, sample)) = self.by_file.get(&path)
            && *known == stamp
        {
            return Ok(sample.clone());
        }
        let sample = Arc::new(read_wav(&path, self.sample_rate).map_err(|e| failed(&e))?);
        if let Some((_, old)) = self.by_file.insert(path, (stamp, sample.clone())) {
            self.replaced.push(old);
        }
        Ok(sample)
    }

    /// Frees what nothing plays any more. A count of 1 is only ours, and
    /// nobody can make another from a handle they don't have.
    pub fn free_unused(&mut self) {
        self.by_file
            .retain(|_, (_, sample)| Arc::strong_count(sample) > 1);
        self.replaced.retain(|sample| Arc::strong_count(sample) > 1);
    }
}

fn read_wav(path: &Path, sample_rate: u32) -> Result<Sample, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_FILE_BYTES).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    decode_wav(&bytes, sample_rate)
}

pub fn decode_wav(bytes: &[u8], sample_rate: u32) -> Result<Sample, String> {
    let mut reader = hound::WavReader::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    if !(1..=2).contains(&spec.channels) {
        return Err(format!("{} channels: only mono or stereo", spec.channels));
    }
    if !(1_000..=384_000).contains(&spec.sample_rate) {
        return Err(format!("a sample rate of {} Hz", spec.sample_rate));
    }
    let samples: Result<Vec<f32>, hound::Error> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect(),
        hound::SampleFormat::Int => {
            if !(1..=32).contains(&spec.bits_per_sample) {
                return Err(format!("{} bits per sample", spec.bits_per_sample));
            }
            let full = (1u64 << (spec.bits_per_sample - 1)) as f32;
            reader
                .samples::<i32>()
                .map(|s| s.map(|s| s as f32 / full))
                .collect()
        }
    };
    let samples = samples.map_err(|e| e.to_string())?;
    if samples.iter().any(|s| !s.is_finite()) {
        return Err("it has samples that are not numbers".into());
    }
    let frames: Vec<[f32; 2]> = samples
        .chunks_exact(usize::from(spec.channels))
        .map(|f| [f[0], f[f.len() - 1]])
        .collect();
    if frames.is_empty() {
        return Err("it is empty".into());
    }
    Ok(Sample {
        frames: resample(frames, spec.sample_rate, sample_rate)?,
    })
}

/// Cubic interpolation, once at load time. The first frame stays the first.
fn resample(frames: Vec<[f32; 2]>, from: u32, to: u32) -> Result<Vec<[f32; 2]>, String> {
    let length = (frames.len() as u64 * u64::from(to)).div_ceil(u64::from(from));
    if length > MAX_FRAMES as u64 {
        return Err("too long".into());
    }
    if from == to {
        return Ok(frames);
    }
    let at = |i: i64, c: usize| frames[i.clamp(0, frames.len() as i64 - 1) as usize][c];
    Ok((0..length)
        .map(|k| {
            let position = k * u64::from(from);
            let i = (position / u64::from(to)) as i64;
            let x = (position % u64::from(to)) as f32 / to as f32;
            [0, 1].map(|c| spline(at(i - 1, c), at(i, c), at(i + 1, c), at(i + 2, c), x))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, samples: &[f32]) -> Vec<u8> {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut bytes = Cursor::new(Vec::new());
        let mut writer = hound::WavWriter::new(&mut bytes, spec).unwrap();
        for s in samples {
            writer.write_sample(*s).unwrap();
        }
        writer.finalize().unwrap();
        bytes.into_inner()
    }

    #[test]
    fn resampling_keeps_the_pitch_and_the_start() {
        let sine = |i: usize, rate: f32| (i as f32 * 440.0 * std::f32::consts::TAU / rate).cos();
        let source: Vec<f32> = (0..4410).map(|i| sine(i, 44_100.0)).collect();
        let sample = decode_wav(&wav(44_100, &source), 48_000).unwrap();
        assert_eq!(sample.frames.len(), 4800);
        assert_eq!(sample.frames[0], [1.0, 1.0]);
        for (i, frame) in sample.frames.iter().enumerate().take(4790) {
            assert!((frame[0] - sine(i, 48_000.0)).abs() < 0.001, "frame {i}");
        }
    }

    #[test]
    fn what_is_not_a_sound_is_refused() {
        assert!(decode_wav(b"not a wav", 48_000).is_err());
        assert!(decode_wav(&wav(48_000, &[]), 48_000).is_err());
        assert!(decode_wav(&wav(48_000, &[f32::NAN]), 48_000).is_err());
        let mut bank = SampleBank::new(48_000, "/");
        assert!(bank.load("dev/zero").unwrap_err().contains("not a file"));
        assert!(bank.load("no/such.wav").is_err());
    }
}
