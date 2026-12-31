// SPDX-License-Identifier: GPL-3.0-or-later
//! The messages of `airsteel-engine serve` (`docs/protocol.md`): one JSON
//! object to a line.

use std::io::{BufRead, Read};
use std::num::NonZeroU32;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::pipewire::Asked;
use crate::recorder::Channels;
use crate::score::{Score, Tempo, Tracks, gain};

pub const VERSION: u64 = 1;
pub const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, PartialEq)]
pub enum Request {
    Load {
        score: Score,
        /// To be told each step of it.
        id: Option<u64>,
        /// The bar to go on from, from 1, if it comes in while another plays.
        bar: Option<NonZeroU32>,
        /// Those that start muted.
        mute: Tracks,
    },
    Play,
    Stop,
    Tempo(Tempo),
    /// Of the score loaded with `id`, or of any.
    Mute {
        tracks: Tracks,
        id: Option<u64>,
    },
    Gain {
        track: usize,
        gain: f32,
        id: Option<u64>,
    },
    /// What there is to record from.
    Inputs,
    /// Opens an input, or the system's own.
    Arm {
        input: Option<String>,
        channels: Channels,
        /// To be told how loud it is, and what a take looks like.
        levels: bool,
    },
    Disarm,
    Record {
        /// Where the take starts, from 1.
        bar: NonZeroU32,
        /// How long it is. Without it, until a stop.
        bars: Option<NonZeroU32>,
        count_in: CountIn,
        /// What the takes are named after.
        song: String,
    },
}

/// What plays in the bar before a take.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CountIn {
    #[default]
    Click,
    Score,
}

/// One of the devices to record from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InputReply {
    pub id: String,
    pub name: String,
    pub channels: u16,
    pub default: bool,
    pub latency_ms: Option<f64>,
    pub volume: Option<u32>,
    pub muted: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Reply {
    Ready {
        sample_rate: u32,
        buffer: u32,
        realtime: bool,
        device_rate: Option<u32>,
        pipewire: Option<Asked>,
    },
    Bar {
        bar: u64,
    },
    Step {
        id: u64,
        bar: u64,
        step: u32,
    },
    Error {
        message: String,
    },
    Xrun {
        count: u32,
    },
    Inputs {
        inputs: Vec<InputReply>,
    },
    Armed {
        input: String,
        channels: Vec<u16>,
        latency_ms: Option<f64>,
    },
    Level {
        peak: f32,
        take: Vec<f32>,
    },
    Recording {
        file: String,
    },
    Take {
        file: Option<String>,
        seconds: f64,
        peak: f32,
        slip_ms: f64,
    },
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum RawRequest {
    Load {
        score: Value,
        id: Option<u64>,
        bar: Option<NonZeroU32>,
        #[serde(default)]
        mute: Vec<usize>,
    },
    Play {},
    Stop {},
    Tempo {
        bpm: f64,
    },
    Mute {
        tracks: Vec<usize>,
        id: Option<u64>,
    },
    Gain {
        track: usize,
        gain: f64,
        id: Option<u64>,
    },
    Inputs {},
    Arm {
        input: Option<String>,
        channels: Option<Vec<u16>>,
        #[serde(default)]
        levels: bool,
    },
    Disarm {},
    Record {
        bar: Option<NonZeroU32>,
        bars: Option<NonZeroU32>,
        #[serde(default)]
        count_in: CountIn,
        song: Option<String>,
    },
}

impl Request {
    pub fn parse(line: &str) -> Result<Self, String> {
        let mut value: Value =
            serde_json::from_str(line).map_err(|e| format!("not a JSON message: {e}"))?;
        let message = value.as_object_mut().ok_or("a message is a JSON object")?;
        // First of all: another version may mean anything by the rest.
        match message.remove("v") {
            Some(v) if v.as_u64() == Some(VERSION) => {}
            Some(v) => return Err(format!("protocol version {v}, but this is {VERSION}")),
            None => return Err(format!("no protocol version: expected \"v\": {VERSION}")),
        }
        Ok(
            match serde_json::from_value(value).map_err(|e| e.to_string())? {
                RawRequest::Load {
                    score,
                    id,
                    bar,
                    mute,
                } => Self::Load {
                    score: Score::from_json(score)?,
                    id,
                    bar,
                    mute: Tracks::new(&mute)?,
                },
                RawRequest::Play {} => Self::Play,
                RawRequest::Stop {} => Self::Stop,
                RawRequest::Tempo { bpm } => Self::Tempo(Tempo::from_bpm(bpm)?),
                RawRequest::Mute { tracks, id } => Self::Mute {
                    tracks: Tracks::new(&tracks)?,
                    id,
                },
                RawRequest::Gain {
                    track,
                    gain: value,
                    id,
                } => {
                    Tracks::new(&[track])?;
                    let gain = gain(value)?;
                    Self::Gain { track, gain, id }
                }
                RawRequest::Inputs {} => Self::Inputs,
                RawRequest::Arm {
                    input,
                    channels,
                    levels,
                } => Self::Arm {
                    input,
                    levels,
                    channels: Channels::new(channels.as_deref().unwrap_or(&[1]))?,
                },
                RawRequest::Disarm {} => Self::Disarm,
                RawRequest::Record {
                    bar,
                    bars,
                    count_in,
                    song,
                } => Self::Record {
                    bar: bar.unwrap_or(NonZeroU32::MIN),
                    bars,
                    count_in,
                    song: song.unwrap_or_else(|| "take".into()),
                },
            },
        )
    }
}

impl Reply {
    /// One line, without its end.
    pub fn to_line(&self) -> String {
        #[derive(Serialize)]
        struct Versioned<'a> {
            v: u64,
            #[serde(flatten)]
            reply: &'a Reply,
        }
        serde_json::to_string(&Versioned {
            v: VERSION,
            reply: self,
        })
        .expect("a reply is strings and numbers")
    }
}

/// Reads one line, holding at most [`MAX_LINE_BYTES`] of it. The outer
/// `None` is the end of the input; a bad line is skipped whole.
pub fn read_line(input: &mut impl BufRead) -> std::io::Result<Option<Result<String, String>>> {
    let mut line = Vec::new();
    let limit = MAX_LINE_BYTES as u64 + 1;
    if input.by_ref().take(limit).read_until(b'\n', &mut line)? == 0 {
        return Ok(None);
    }
    if line.last() == Some(&b'\n') {
        line.pop();
    } else if line.len() > MAX_LINE_BYTES {
        input.skip_until(b'\n')?;
        return Ok(Some(Err(format!("a line over {MAX_LINE_BYTES} bytes"))));
    }
    Ok(Some(
        String::from_utf8(line).map_err(|_| "a line that isn't UTF-8".to_owned()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_parse() {
        let parse = Request::parse;
        assert_eq!(parse(r#"{"v":1,"type":"play"}"#), Ok(Request::Play));
        assert_eq!(parse(r#"{"type":"stop","v":1}"#), Ok(Request::Stop));
        assert_eq!(
            parse(r#"{"v":1,"type":"tempo","bpm":98.5}"#),
            Ok(Request::Tempo(Tempo::from_bpm(98.5).unwrap()))
        );
        let load = r#"{"v":1,"type":"load","score":{"tempo":120,"steps_per_bar":2,
            "track":[{"instrument":"kick","steps":"x."}]}}"#;
        assert!(
            matches!(parse(load), Ok(Request::Load { score, id: None, bar: None, .. }) if score.tracks.len() == 1)
        );
        assert_eq!(
            parse(r#"{"v":1,"type":"mute","tracks":[0,63]}"#),
            Ok(Request::Mute {
                tracks: Tracks::new(&[63, 0]).unwrap(),
                id: None
            })
        );
        assert_eq!(
            parse(r#"{"v":1,"type":"gain","id":7,"track":2,"gain":0.5}"#),
            Ok(Request::Gain {
                track: 2,
                gain: 0.5,
                id: Some(7)
            })
        );
        let load = load.replace(r#""type""#, r#""id":7,"mute":[1],"type""#);
        assert!(matches!(
            parse(&load),
            Ok(Request::Load { id: Some(7), mute, .. }) if mute.has(1) && !mute.has(0)
        ));
        let load = load.replace(r#""type""#, r#""bar":9,"type""#);
        assert!(matches!(
            parse(&load),
            Ok(Request::Load { bar: Some(bar), .. }) if bar.get() == 9
        ));
        assert_eq!(
            parse(r#"{"v":1,"type":"arm"}"#),
            Ok(Request::Arm {
                input: None,
                channels: Channels::One(1),
                levels: false
            })
        );
        assert_eq!(
            parse(r#"{"v":1,"type":"record"}"#),
            Ok(Request::Record {
                bar: NonZeroU32::MIN,
                bars: None,
                count_in: CountIn::Click,
                song: "take".into()
            })
        );
    }

    #[test]
    fn bad_requests_say_why() {
        for (line, why) in [
            ("", "not a JSON"),
            ("[]", "JSON object"),
            (r#"{"type":"play"}"#, "no protocol version"),
            (r#"{"v":2,"type":"play"}"#, "protocol version 2"),
            (r#"{"v":1}"#, "type"),
            (r#"{"v":1,"type":"jump"}"#, "jump"),
            (r#"{"v":1,"type":"play","loud":true}"#, "loud"),
            (r#"{"v":1,"type":"tempo","bpm":5}"#, "tempo"),
            (r#"{"v":1,"type":"load","bar":0,"score":{}}"#, "nonzero"),
            (r#"{"v":1,"type":"mute","tracks":[64]}"#, "no track 64"),
            (
                r#"{"v":1,"type":"gain","track":64,"gain":1}"#,
                "no track 64",
            ),
            (r#"{"v":1,"type":"gain","track":0,"gain":2.1}"#, "gain"),
            (r#"{"v":1,"type":"arm","channels":[]}"#, "one channel"),
            (r#"{"v":1,"type":"arm","channels":[0]}"#, "one channel"),
            (r#"{"v":1,"type":"arm","channels":[2,2]}"#, "different"),
            (r#"{"v":1,"type":"record","bar":0}"#, "nonzero"),
            (r#"{"v":1,"type":"record","count_in":"drum"}"#, "drum"),
            (
                r#"{"v":1,"type":"load","score":{"tempo":120}}"#,
                "steps_per_bar",
            ),
        ] {
            let e = Request::parse(line).unwrap_err();
            assert!(e.contains(why), "{line}: {e}");
        }
    }

    #[test]
    fn replies_carry_the_version() {
        let line = Reply::Bar { bar: 3 }.to_line();
        assert_eq!(line, r#"{"v":1,"type":"bar","bar":3}"#);
    }

    #[test]
    fn a_line_too_long_is_skipped_whole() {
        let mut text = "x".repeat(MAX_LINE_BYTES + 10);
        text.push_str("\nnext\nlast");
        let mut input = text.as_bytes();
        assert!(read_line(&mut input).unwrap().unwrap().is_err());
        assert_eq!(read_line(&mut input).unwrap(), Some(Ok("next".into())));
        assert_eq!(read_line(&mut input).unwrap(), Some(Ok("last".into())));
        assert_eq!(read_line(&mut input).unwrap(), None);
    }
}
