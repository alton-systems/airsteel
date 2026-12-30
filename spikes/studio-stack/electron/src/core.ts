// SPDX-License-Identifier: GPL-3.0-or-later
// The WebSocket to the core, the same for the three front ends.
import { record } from "./bench";

export type Tick = { step: number; bar: number; l: number; r: number };

const listeners = new Set<(tick: Tick) => void>();
let socket: WebSocket | undefined;

export function onTick(listener: (tick: Tick) => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function send(message: object): void {
  if (socket?.readyState === WebSocket.OPEN) socket.send(JSON.stringify(message));
}

export function connect(onOpen: () => void): void {
  socket = new WebSocket("ws://127.0.0.1:7878");
  socket.onopen = onOpen;
  socket.onclose = () => setTimeout(() => connect(() => {}), 200);
  socket.onmessage = async (event) => {
    const message = JSON.parse(event.data);
    if (message.type === "tick") for (const listener of listeners) listener(message);
    if (message.type === "record") send(await record(message.name, message.ms));
  };
}
