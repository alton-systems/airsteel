# The protocol of `airsteel-engine serve`

What ae's package will speak to the engine. Messages are JSON objects,
one to a line, in UTF-8: requests on the engine's stdin, replies on its
stdout. stderr is for people, and may say anything.

Every message has `"v"`, the protocol's version, now 1. A request with
another version, or none, is refused with an `error`. A version changes
when a program written for the old one would break. A new field in a
reply doesn't: ignore the ones you don't know.

## Requests

```json
{"v":1,"type":"load","score":{"tempo":120,"steps_per_bar":4,"track":[{"instrument":"kick","steps":"x..x*3"},{"instrument":"synth","notes":"36:2 48:2"}]}}
{"v":1,"type":"load","id":7,"score":{"tempo":120,"steps_per_bar":4,"track":[{"instrument":"kick","steps":"x..x"}]}}
{"v":1,"type":"load","id":8,"bar":18,"score":{"tempo":120,"steps_per_bar":4,"track":[{"instrument":"kick","steps":"xx.x"}]}}
{"v":1,"type":"play"}
{"v":1,"type":"load","id":8,"mute":[0],"score":{"tempo":120,"steps_per_bar":4,"track":[{"instrument":"kick","steps":"x..x"}]}}
{"v":1,"type":"tempo","bpm":132.5}
{"v":1,"type":"mute","id":8,"tracks":[]}
{"v":1,"type":"gain","id":8,"track":0,"gain":0.4}
{"v":1,"type":"stop"}
```

| Type | What it does |
|---|---|
| `load` | Takes a score: the same fields as in [`score.md`](score.md), with `track` a list. While playing, it comes in at the next bar; if another was still waiting, it takes its place. While stopped, it is what `play` starts. Loading doesn't start playing. With an `id`, a whole number from 0 that you choose, there is a `step` for each step of this score. With a `bar`, from 1, a score that comes in while another plays goes on from that bar, and the count with it: for a song that was edited, whose bars moved. Without it the count goes on. `play` always starts at bar 1. With `mute`, a list of tracks as in `mute` below, those start muted. |
| `play` | Starts at bar 1. Does nothing if already playing. |
| `stop` | Fades out in 10 ms. |
| `tempo` | Changes the tempo from the next step on, until another score is loaded. |
| `mute` | Only these `tracks` are silent, by their places in the score, from 0: the others are heard again. At once, in 10 ms, and not at the next bar. A muted track goes on playing: it ducks others as before, and is heard in the middle of its note when it is let back in. |
| `gain` | The `gain` of a `track`, from 0 to 2, at once and as smoothly. |

`mute` and `gain` are for the score loaded with that `id`, playing, waiting
for its bar, or already replaced with a last note that still sounds. Without
an `id` they are for all of those. They last as long as the score does: the
next one loaded has its own. A track or an `id` that isn't there changes
nothing, and is no error: another score may just have taken its place.

They came after version 1, which stays: a program that doesn't send them sees
no difference. An older engine answers them with an `error`, and refuses a
`load` with `mute`.

All but `load` before any `load` are errors. A field that
isn't known is an error. A line has at most 4 MiB.

There is no reply to a request that worked.

## Replies

```json
{"v":1,"type":"ready","sample_rate":48000,"buffer":256,"realtime":true,"device_rate":48000,"pipewire":{"latency":"256/48000","quantum":null}}
{"v":1,"type":"bar","bar":1}
{"v":1,"type":"step","id":7,"bar":1,"step":1}
{"v":1,"type":"error","message":"no score loaded yet"}
{"v":1,"type":"xrun","count":1}
```

| Type | When |
|---|---|
| `ready` | Once, first: the device is open. With its sample rate, and how many frames it asks for at a time (`buffer`), and whether the system gave the audio thread real-time priority (`realtime`). Without it the engine works the same, but a busy machine can make it late. `device_rate` is the sound card's own rate, or `null` if it isn't known: when it isn't `sample_rate`, something on the way resamples. `pipewire` is what was asked of PipeWire, in frames over frames a second: a `latency`, which is a wish, or a `quantum`, which holds for every program (`--force-quantum`). It is `null` if the sound doesn't go through it. |
| `bar` | A bar started, counting from 1 at each `play`, or from the `bar` of a `load`. It is sent when the bar is computed, a little before it is heard: the device's latency. |
| `step` | A step started, of the score loaded with this `id`: the bar, and the step in it, both from 1. Only for a score that was loaded with one. It comes with the same lead over the sound as `bar`, and right after it on the first step. A swing isn't in it: a swung track plays the step a little later. |
| `error` | A request was refused, or the device had a problem, such as no longer asking for sound. A refused request changes nothing: what was playing plays on. |
| `xrun` | The device ran out of sound, `count` times since the last one. There was a gap, and the engine goes on. |

`message` is for people to read; don't take it apart.

## The end

When its stdin closes, the engine fades out and exits with 0. If the
device can't be opened, or is lost, it sends an `error` and exits with 1.
