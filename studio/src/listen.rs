// SPDX-License-Identifier: GPL-3.0-or-later
//! Solo and mute: how one listens, and not the music. They are in no text, no
//! history and no render, only beside the song, for the next time.

use serde_json::{Value, json};

use crate::score::Key;

/// The tracks that were chosen, by what they are called. One that isn't in the
/// score now does nothing, and counts again if it comes back.
#[derive(Debug, Default, PartialEq)]
pub struct Listen {
    solo: Vec<Key>,
    mute: Vec<Key>,
}

impl Listen {
    /// Only these play; or all again, if it was so already.
    pub fn solo(&mut self, tracks: &[Key]) {
        let same = self.solo.len() == tracks.len() && tracks.iter().all(|t| self.is_solo(t));
        self.solo.clear();
        if !same {
            self.add(tracks);
        }
    }

    /// These join the ones that play alone, or leave them.
    pub fn also_solo(&mut self, tracks: &[Key]) {
        match tracks.iter().all(|t| self.is_solo(t)) {
            true => self.solo.retain(|t| !tracks.contains(t)),
            false => self.add(tracks),
        }
    }

    /// To ask to hear one is to hear it: it is no longer muted.
    fn add(&mut self, tracks: &[Key]) {
        self.mute.retain(|t| !tracks.contains(t));
        self.solo.retain(|t| !tracks.contains(t));
        self.solo.extend_from_slice(tracks);
    }

    pub fn mute(&mut self, tracks: &[Key]) {
        let all = tracks.iter().all(|t| self.is_muted(t));
        self.mute.retain(|t| !tracks.contains(t));
        if !all {
            self.mute.extend_from_slice(tracks);
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn is_solo(&self, track: &Key) -> bool {
        self.solo.contains(track)
    }

    pub fn is_muted(&self, track: &Key) -> bool {
        self.mute.contains(track)
    }

    /// The places of those that aren't heard, of a score with these tracks.
    pub fn silent(&self, tracks: &[Key]) -> Vec<usize> {
        let alone = tracks.iter().any(|t| self.is_solo(t));
        let silent = |t: &Key| self.is_muted(t) || alone && !self.is_solo(t);
        let places = tracks.iter().enumerate().filter(|(_, t)| silent(t));
        places.map(|(place, _)| place).collect()
    }

    /// `SOLO congas`, or `None` if every track of the score is heard as it is.
    pub fn says(&self, tracks: &[Key]) -> Option<String> {
        let part = |what: &str, is: &dyn Fn(&Key) -> bool| {
            let names: Vec<&str> = tracks.iter().filter(|t| is(t)).map(|t| &*t.name).collect();
            let said = match names[..] {
                [] => return None,
                [one] => short(one),
                [one, two] => format!("{}, {}", short(one), short(two)),
                [one, ..] => format!("{} +{}", short(one), names.len() - 1),
            };
            Some(format!("{what} {said}"))
        };
        let solo = part("SOLO", &|t| self.is_solo(t));
        let mute = part("MUTE", &|t| self.is_muted(t));
        let parts: Vec<String> = solo.into_iter().chain(mute).collect();
        (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
    }

    /// Tracks were given other names in the text: they are the same ones.
    pub fn rename(&mut self, renamed: &[(Key, Key)]) {
        for list in [&mut self.solo, &mut self.mute] {
            // Another may have the name of one that is gone.
            let named = |key: Key| match renamed.iter().find(|(old, _)| *old == key) {
                Some((_, new)) => Some(new.clone()),
                None => Some(key).filter(|key| renamed.iter().all(|(_, new)| new != key)),
            };
            *list = std::mem::take(list).into_iter().filter_map(named).collect();
        }
    }

    /// To keep beside the song, if there is anything.
    pub fn to_json(&self) -> Option<String> {
        let keys =
            |keys: &[Key]| -> Value { keys.iter().map(|key| json!([key.name, key.nth])).collect() };
        let kept = json!({"v": 1, "solo": keys(&self.solo), "mute": keys(&self.mute)});
        (*self != Self::default()).then(|| kept.to_string())
    }

    /// Whatever can't be read is nothing.
    pub fn from_json(text: &str) -> Self {
        let kept: Value = serde_json::from_str(text).unwrap_or_default();
        if kept["v"] != 1 {
            return Self::default();
        }
        let keys = |list: &Value| {
            let key = |key: &Value| {
                Some(Key {
                    name: key[0].as_str()?.to_owned(),
                    nth: key[1].as_u64()? as usize,
                })
            };
            let list = list.as_array().into_iter().flatten();
            list.filter_map(key).collect()
        };
        Self {
            solo: keys(&kept["solo"]),
            mute: keys(&kept["mute"]),
        }
    }
}

fn short(name: &str) -> String {
    match name.char_indices().nth(14) {
        Some((end, _)) => format!("{}\u{2026}", &name[..end]),
        None => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(names: &str) -> Vec<Key> {
        let key = |name: &str| Key {
            name: name.to_owned(),
            nth: 0,
        };
        names.split(' ').map(key).collect()
    }

    #[test]
    fn a_solo_is_of_one_until_another_is_added() {
        let all = keys("kick congas bass");
        let mut listen = Listen::default();
        assert_eq!((listen.silent(&all), listen.says(&all)), (vec![], None));
        listen.solo(&all[1..2]);
        assert_eq!(listen.silent(&all), [0, 2]);
        listen.solo(&all[2..]);
        assert_eq!(listen.silent(&all), [0, 1]);
        listen.also_solo(&all[..1]);
        assert_eq!(listen.silent(&all), [1]);
        assert_eq!(listen.says(&all).unwrap(), "SOLO kick, bass");
        listen.also_solo(&all[2..]);
        assert_eq!(listen.silent(&all), [1, 2]);
        listen.solo(&all[..1]);
        assert_eq!(listen, Listen::default());
    }

    #[test]
    fn a_mute_wins_until_one_asks_to_hear_the_track() {
        let all = keys("kick congas bass");
        let mut listen = Listen::default();
        listen.mute(&all[1..2]);
        assert_eq!(listen.silent(&all), [1]);
        listen.solo(&all[..1]);
        assert_eq!(listen.says(&all).unwrap(), "SOLO kick \u{b7} MUTE congas");
        listen.solo(&all[1..2]);
        assert_eq!(listen.silent(&all), [0, 2]);
        listen.mute(&all[1..2]);
        assert_eq!(listen.silent(&all), [0, 1, 2]);
        listen.mute(&all[1..2]);
        listen.mute(&all);
        assert_eq!(
            listen.says(&all).unwrap(),
            "SOLO congas \u{b7} MUTE kick +2"
        );
        listen.clear();
        assert!(listen.silent(&all).is_empty());
    }

    #[test]
    fn a_track_that_is_gone_silences_nobody_and_may_come_back() {
        let mut listen = Listen::default();
        listen.solo(&keys("congas"));
        let without = keys("kick bass");
        assert_eq!(
            (listen.silent(&without), listen.says(&without)),
            (vec![], None)
        );
        assert_eq!(listen.silent(&keys("kick congas")), [0]);
        // With another name it is the same one.
        let names = keys("congas atabaque");
        listen.rename(&[(names[0].clone(), names[1].clone())]);
        assert_eq!(listen.silent(&keys("congas atabaque")), [0]);
    }

    #[test]
    fn it_is_kept_and_read_again() {
        let mut listen = Listen::default();
        assert_eq!(listen.to_json(), None);
        listen.solo(&keys("congas \"q\""));
        listen.mute(&keys("kick"));
        assert_eq!(Listen::from_json(&listen.to_json().unwrap()), listen);
        for bad in [
            "",
            "[]",
            "{\"v\":2,\"solo\":[[\"a\",0]]}",
            "{\"v\":1,\"solo\":[7]}",
        ] {
            assert_eq!(Listen::from_json(bad), Listen::default());
        }
    }
}
