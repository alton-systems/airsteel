// SPDX-License-Identifier: GPL-3.0-or-later
// What the screen needs to find in the score's text. No parser: a spike.
import source from "../../core/score.lisp?raw";

export { source };

export const knobs = [
  { id: "drive", label: "DRIVE", min: 0, max: 10, digits: 1 },
  { id: "cutoff", label: "CUTOFF", min: 0, max: 1, digits: 2 },
  { id: "reso", label: "RESO", min: 0, max: 1, digits: 2 },
  { id: "level", label: "LEVEL", min: 0, max: 1, digits: 2 },
] as const;
export type Knob = (typeof knobs)[number];

/** Where the number after `:id` is in the text. */
export function findNumber(text: string, id: string) {
  const match = new RegExp(`(:${id}\\s+)(\\d+(?:\\.\\d+)?)`).exec(text);
  if (!match) return undefined;
  const from = match.index + match[1].length;
  return { from, to: from + match[2].length, value: Number(match[2]) };
}

export type Pattern = { offsets: number[]; steps: string };

/** Each step string, and where its steps are. */
export function findPatterns(text: string): Pattern[] {
  return [...text.matchAll(/"([Xxo.](?:\s+[Xxo.])+)\s*"/g)].map((match) => {
    const offsets: number[] = [];
    let steps = "";
    [...match[1]].forEach((char, i) => {
      if (/\s/.test(char)) return;
      offsets.push(match.index + 1 + i);
      steps += char;
    });
    return { offsets, steps };
  });
}
