// SPDX-License-Identifier: GPL-3.0-or-later
//! What we ask of PipeWire, which takes ALSA's sound through a bridge. The
//! bridge offers no call for it: PipeWire reads it from the environment.

/// Asks for a delay, as a wish: PipeWire weighs it with everyone else's.
const LATENCY: &str = "PIPEWIRE_LATENCY";
/// Sets the size of the block for the whole system.
const QUANTUM: &str = "PIPEWIRE_QUANTUM";

/// The rate the fraction is written in. It is a time, so it stays right
/// when the device runs at another.
const RATE: u32 = 48_000;

/// The variable to set before the device opens, or `None` if whoever
/// started us has set it.
pub fn request(buffer: u32, force_quantum: bool) -> Option<(&'static str, String)> {
    let name = if force_quantum { QUANTUM } else { LATENCY };
    std::env::var_os(name)
        .is_none()
        .then(|| (name, format!("{buffer}/{RATE}")))
}

/// What was asked, in frames over frames a second.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Asked {
    pub latency: Option<String>,
    pub quantum: Option<String>,
}

/// To call once the device is open: `None` if the sound doesn't go through
/// PipeWire's bridge.
pub fn asked() -> Option<Asked> {
    let ours = std::fs::read_to_string("/proc/self/maps").ok()?;
    ours.contains("libasound_module_pcm_pipewire")
        .then(|| Asked {
            latency: std::env::var(LATENCY).ok(),
            quantum: std::env::var(QUANTUM).ok(),
        })
}

/// The rate the sound card runs at, in the kernel's words. `None` if it
/// isn't known: no card is playing, as with Bluetooth, or several differ.
pub fn card_rate() -> Option<u32> {
    let folders = |path: &std::path::Path, start: &str, end: &str| {
        let (start, end) = (start.to_owned(), end.to_owned());
        std::fs::read_dir(path)
            .into_iter()
            .flatten()
            .flatten()
            .filter(move |entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                name.starts_with(&start) && name.ends_with(&end)
            })
            .map(|entry| entry.path())
    };
    let mut rates = folders("/proc/asound".as_ref(), "card", "")
        .flat_map(|card| folders(&card, "pcm", "p"))
        .flat_map(|pcm| folders(&pcm, "sub", ""))
        .filter_map(|sub| std::fs::read_to_string(sub.join("hw_params")).ok())
        .filter_map(|text| rate_in(&text));
    let first = rates.next()?;
    rates.all(|rate| rate == first).then_some(first)
}

/// From a line such as `rate: 48000 (48000/1)`.
fn rate_in(hw_params: &str) -> Option<u32> {
    let rate = hw_params.lines().find_map(|l| l.strip_prefix("rate: "))?;
    rate.split(' ').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_a_time() {
        // Nobody sets these in a test run.
        let some = |name, value: &str| Some((name, value.to_owned()));
        assert_eq!(request(64, false), some("PIPEWIRE_LATENCY", "64/48000"));
        assert_eq!(request(128, true), some("PIPEWIRE_QUANTUM", "128/48000"));
    }

    #[test]
    fn the_kernel_tells_the_rate() {
        let open =
            "access: MMAP_INTERLEAVED\nchannels: 2\nrate: 44100 (44100/1)\nperiod_size: 64\n";
        assert_eq!(rate_in(open), Some(44_100));
        assert_eq!(rate_in("closed\n"), None);
    }
}
