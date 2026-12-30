// SPDX-License-Identifier: GPL-3.0-or-later
// What the page measures of itself, when the core asks.

/** Runs `then` once what this frame drew has been handed to the compositor. */
export function afterPaint(then: () => void): void {
  requestAnimationFrame(() => {
    const channel = new MessageChannel();
    channel.port1.onmessage = then;
    channel.port2.postMessage(null);
  });
}

export async function record(name: string, ms: number): Promise<object> {
  const intervals: number[] = [];
  const work: number[] = [];
  const keys: number[] = [];
  // timeStamp is when the system made the event, before the page saw it.
  const onKey = (event: KeyboardEvent) => {
    afterPaint(() => keys.push(performance.now() - event.timeStamp));
  };
  window.addEventListener("keydown", onKey, true);
  await new Promise<void>((done) => {
    const channel = new MessageChannel();
    let began = 0;
    let last = 0;
    const start = performance.now();
    channel.port1.onmessage = () => work.push(performance.now() - began);
    const frame = (now: number) => {
      began = performance.now();
      if (last) intervals.push(now - last);
      last = now;
      channel.port2.postMessage(null);
      if (began - start < ms) requestAnimationFrame(frame);
      else done();
    };
    requestAnimationFrame(frame);
  });
  window.removeEventListener("keydown", onKey, true);
  return { type: "report", name, intervals, work, keys };
}
