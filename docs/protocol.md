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
{"v":1,"type":"inputs"}
{"v":1,"type":"arm","input":"alsa_input.usb-interface.analog-stereo","channels":[1]}
{"v":1,"type":"arm","channels":[1,2],"levels":true}
{"v":1,"type":"record","bar":5,"bars":4,"count_in":"click","song":"teste"}
{"v":1,"type":"disarm"}
```

| Type | What it does |
|---|---|
| `load` | Takes a score: the same fields as in [`score.md`](score.md), with `track` a list. While playing, it comes in at the next bar; if another was still waiting, it takes its place. While stopped, it is what `play` starts. Loading doesn't start playing. With an `id`, a whole number from 0 that you choose, there is a `step` for each step of this score. With a `bar`, from 1, a score that comes in while another plays goes on from that bar, and the count with it: for a song that was edited, whose bars moved. Without it the count goes on. `play` always starts at bar 1. With `mute`, a list of tracks as in `mute` below, those start muted. |
| `play` | Starts at bar 1. Does nothing if already playing. |
| `stop` | Fades out in 10 ms. It ends a take too, which keeps what there is. |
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

### Recording

| Type | What it does |
|---|---|
| `inputs` | Asks what there is to record from: an `inputs` comes back. |
| `arm` | Opens an `input`, by its id, or the system's own if it isn't said. `channels` are counted from 1: one, or two for a stereo pair, and `[1]` if not said. An `armed` comes when it is ready, some 1.5 s later: the engine first learns how the times of the input and the output go together. Another `arm` takes its place. With `levels`, a `level` comes some 30 times a second from then on. |
| `record` | Stops whatever plays, counts one bar in, and records from the start of `bar` (from 1, and 1 if not said). It ends by itself after so many `bars`, and the music with it; without them, at a `stop`. `count_in` is `"click"`, a click on each beat, or `"score"`, the bar before; bar 1 has none before it, so it plays twice. It is `"click"` if not said. The take is a new file in `gravacoes/`, in the folder the engine runs in: `teste-1.wav`, `teste-2.wav`, for the `song` `"teste"`. |
| `disarm` | Closes the input. |

A take is a WAV file of 24 bits, at the engine's rate, mono or stereo. Its
first frame is the first of the bar, as the score has it: the way out and back
is taken out, with the latency that `airsteel latency` keeps for them, if it
does. It is never written over another, and is read-only once it ends.

While there is a take, `arm`, `disarm` and another `record` are refused: until
its `take` comes. A `load` is taken as ever, and `mute` and `gain` too: they
change what is heard, and not what is recorded, but for what the microphone
hears.

These four came after version 1 too, and it stays for the same reason. What
they answer with is never sent to a program that didn't send them.

`load`, `inputs`, `arm` and `disarm` can come first. The others before any
`load` are errors. A field that
isn't known is an error. A line has at most 4 MiB.

There is no reply to a request that worked.

## Replies

```json
{"v":1,"type":"ready","sample_rate":48000,"buffer":256,"realtime":true,"device_rate":48000,"pipewire":{"latency":"256/48000","quantum":null}}
{"v":1,"type":"bar","bar":1}
{"v":1,"type":"step","id":7,"bar":1,"step":1}
{"v":1,"type":"error","message":"no score loaded yet"}
{"v":1,"type":"xrun","count":1}
{"v":1,"type":"inputs","inputs":[{"id":"alsa_input.usb-interface.analog-stereo","name":"An interface","channels":2,"default":true,"latency_ms":3.2,"volume":100,"muted":false}]}
{"v":1,"type":"armed","input":"alsa_input.usb-interface.analog-stereo","channels":[1],"latency_ms":3.2}
{"v":1,"type":"level","peak":0.25,"take":[0.25,0.125,0.0625]}
{"v":1,"type":"recording","file":"./gravacoes/teste-1.wav"}
{"v":1,"type":"take","file":"./gravacoes/teste-1.wav","seconds":7.5,"peak":0.5,"slip_ms":0.0}
```

| Type | When |
|---|---|
| `ready` | Once, first: the device is open. With its sample rate, and how many frames it asks for at a time (`buffer`), and whether the system gave the audio thread real-time priority (`realtime`). Without it the engine works the same, but a busy machine can make it late. `device_rate` is the sound card's own rate, or `null` if it isn't known: when it isn't `sample_rate`, something on the way resamples. `pipewire` is what was asked of PipeWire, in frames over frames a second: a `latency`, which is a wish, or a `quantum`, which holds for every program (`--force-quantum`). It is `null` if the sound doesn't go through it. |
| `bar` | A bar started, counting from 1 at each `play`, or from the `bar` of a `load`. It is sent when the bar is computed, a little before it is heard: the device's latency. |
| `step` | A step started, of the score loaded with this `id`: the bar, and the step in it, both from 1. Only for a score that was loaded with one. It comes with the same lead over the sound as `bar`, and right after it on the first step. A swing isn't in it: a swung track plays the step a little later. |
| `error` | A request was refused, or the device had a problem, such as no longer asking for sound. A refused request changes nothing: what was playing plays on. |
| `xrun` | The device ran out of sound, `count` times since the last one. There was a gap, and the engine goes on. |
| `inputs` | The answer to `inputs`. `latency_ms` is what was measured for each with the output there is now, or `null`. `volume` is what the system's mixer has for it, in hundredths: over 100 it is made louder than it came, and may be cut at the top. `muted` is whether it is muted there. Either is `null` if it isn't known. |
| `armed` | The input is ready to record. If `latency_ms` is `null`, takes may be some milliseconds late. |
| `level` | Only after an `arm` with `levels`. `peak` is the loudest sample that came in since the last one, from 0 to 1, whether there is a take or not. `take` is what was written of the take since then: the loudest sample of each hundredth of a second, in order, the first of all being the first of the take. All of them come before the `take` that ends it. |
| `recording` | The take has started, in this `file`. As with `bar`, a little before it is heard. No `bar` or `step` is sent for a click that counts in; for the score they are. |
| `take` | The take has ended, and its file is whole. `peak` is its loudest sample, from 0 to 1: at 1 it was too loud for the input, and at 0 it is silent. `slip_ms` is how far its end is out of time with its start: more than some 3 ms means that sound was lost on the way. If it was stopped while it was counted in, `file` is `null`. It is too after an `error` that ended the take, when nothing more of it can be written: what there was by then stays in the file. |

`message` is for people to read; don't take it apart.

## The end

When its stdin closes, the engine fades out and exits with 0. If the
device can't be opened, or is lost, it sends an `error` and exits with 1.
