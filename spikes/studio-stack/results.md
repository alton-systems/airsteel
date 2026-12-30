# Results

Written by `bench.sh`. What they mean is in `README.md`.

## The three

| | electron | tauri | gpui |
|---|---|---|---|
| Frame interval, dragging a knob, p50 / p95 / p99 (ms) | 6.9 / 7.0 / 7.0 | 16.0 / 21.0 / 23.0 | 6.9 / 8.2 / 9.3 |
| Late frames, dragging | 0.0% | 95.1% | 0.2% |
| Frame interval, meter running (ms) | 6.9 / 7.0 / 7.0 | 14.0 / 19.0 / 24.0 | 6.9 / 7.5 / 8.1 |
| Late frames, meter running | 0.0% | 92.2% | 0.0% |
| Main-thread work a frame, dragging (ms) | 1.6 / 3.4 / 4.0 | 3.0 / 4.0 / 6.0 | 2.6 / 4.0 / 4.5 |
| Key to paint, inside the app (ms) | 11.2 / 12.5 / 13.1 | 4.0 / 10.8 / 11.0 | 13.1 / 14.2 / 14.4 |
| Key to the screen, from outside (ms) | 22.2 / 25.8 / 38.1 | 46.6 / 52.2 / 52.5 | 19.9 / 21.9 / 22.8 |
| RSS idle / active (MB) | 614 / 624 | 502 / 516 | 166 / 166 |
| PSS idle / active (MB) | 246 / 254 | 288 / 302 | 111 / 112 |
| Processes | 7 | 3 | 1 |
| CPU idle / active (% of a core) | 9.0 / 41.6 | 19.0 / 57.4 | 2.4 / 28.4 |
| Xorg and picom, active (% of a core) | 15.2 | 22.8 | 13.2 |
| Start, from disk / again (ms, median) | 368 / 250 | 503 / 410 | 173 / 140 |
| GPU | Intel | Intel | Intel, NVIDIA |
| Package | 286 MB (120 packed) | 6 MB (2 packed), and WebKitGTK, 150 MB | 35 MB (14 packed) |
| Lines of code, not blank | 715 (697 the page) | 768 (the same page) | 799 |

## Workarounds and the other GPU

| | tauri-no-dmabuf | tauri-full-rate | tauri-both | tauri-no-compositing | gpui-nvidia |
|---|---|---|---|---|---|
| Frame interval, dragging a knob, p50 / p95 / p99 (ms) | 16.0 / 20.0 / 22.0 | 17.0 / 21.0 / 23.0 | 17.0 / 21.0 / 24.0 | 17.0 / 19.0 / 21.2 | 6.9 / 7.9 / 9.1 |
| Late frames, dragging | 82.8% | 98.5% | 96.2% | 99.6% | 0.4% |
| Frame interval, meter running (ms) | 16.0 / 21.0 / 24.0 | 17.0 / 21.0 / 21.0 | 17.0 / 21.0 / 26.0 | 17.0 / 18.0 / 18.0 | 6.9 / 7.5 / 8.0 |
| Late frames, meter running | 71.7% | 99.8% | 89.0% | 100.0% | 0.0% |
| Main-thread work a frame, dragging (ms) | 9.0 / 13.0 / 16.0 | 3.0 / 4.0 / 6.0 | 9.0 / 16.0 / 23.0 | 6.0 / 11.0 / 14.0 | 2.5 / 4.0 / 4.5 |
| Key to paint, inside the app (ms) | 9.0 / 11.0 / 11.0 | -3.0 / 0.0 / 0.8 | 9.0 / 10.0 / 10.8 | 9.0 / 11.5 / 12.0 | 5.3 / 13.4 / 13.7 |
| Key to the screen, from outside (ms) | 16.3 / 21.3 / 26.3 | 47.7 / 51.5 / 59.7 | 18.4 / 23.1 / 25.3 | 20.0 / 23.1 / 28.2 | 18.6 / 20.7 / 21.5 |
| RSS idle / active (MB) | 403 / 423 | 507 / 521 | 406 / 427 | 495 / 507 | 218 / 223 |
| PSS idle / active (MB) | 251 / 267 | 293 / 307 | 254 / 271 | 285 / 298 | 142 / 144 |
| Processes | 3 | 3 | 3 | 3 | 1 |
| CPU idle / active (% of a core) | 3.6 / 61.8 | 19.0 / 60.6 | 3.6 / 63.2 | 4.0 / 62.0 | 3.0 / 30.6 |
| Xorg and picom, active (% of a core) | 16.0 | 23.2 | 14.6 | 21.0 | 12.8 |
| Start, from disk / again (ms, median) | 422 / 309 | 506 / 427 | 387 / 301 | 535 / 412 | 327 / 276 |
| GPU | Intel | Intel | Intel | Intel | Intel, NVIDIA |
