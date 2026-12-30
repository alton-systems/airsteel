<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<script lang="ts">
  import type { Knob } from "./score";

  let { knob, value, onturn }: { knob: Knob; value: number; onturn: (value: number) => void } =
    $props();

  // From 7 o'clock to 5 o'clock, in degrees from the top.
  const SWEEP = 270;
  const angle = $derived(((value - knob.min) / (knob.max - knob.min) - 0.5) * SWEEP);
  const ticks = Array.from({ length: 11 }, (_, i) => (i / 10 - 0.5) * SWEEP);

  function at(degrees: number, radius: number) {
    const a = ((degrees - 90) * Math.PI) / 180;
    return `${55 + radius * Math.cos(a)} ${55 + radius * Math.sin(a)}`;
  }
  const arc = (to: number) =>
    `M${at(-SWEEP / 2, 41)} A41 41 0 ${to + SWEEP / 2 > 180 ? 1 : 0} 1 ${at(to, 41)}`;

  let from: { y: number; value: number } | undefined;

  // The mousedown is stopped below, so that the editor keeps the focus.
  function down(event: PointerEvent) {
    (event.currentTarget as Element).setPointerCapture(event.pointerId);
    from = { y: event.clientY, value };
  }
  function move(event: PointerEvent) {
    if (!from) return;
    const turned = from.value + ((from.y - event.clientY) / 180) * (knob.max - knob.min);
    const next = Math.min(knob.max, Math.max(knob.min, turned));
    if (next.toFixed(knob.digits) !== value.toFixed(knob.digits)) onturn(next);
  }
</script>

<div>
  <svg
    width="110"
    height="110"
    role="slider"
    tabindex="0"
    aria-label={knob.label}
    aria-valuenow={value}
    onmousedown={(event) => event.preventDefault()}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={() => (from = undefined)}
  >
    <defs>
      <linearGradient id="rim" x2="0" y2="1">
        <stop offset="0" stop-color="#4a5963" />
        <stop offset="1" stop-color="#11171c" />
      </linearGradient>
      <linearGradient id="cap" x2="0" y2="1">
        <stop offset="0" stop-color="#2b363f" />
        <stop offset="1" stop-color="#171e24" />
      </linearGradient>
    </defs>
    {#each ticks as tick (tick)}
      <path d="M{at(tick, 47)} L{at(tick, 51)}" stroke="#55666f" stroke-width="1.5" />
    {/each}
    <path d={arc(SWEEP / 2)} fill="none" stroke="#1b242c" stroke-width="4" />
    <path d={arc(angle)} fill="none" stroke="#2dd4bf" stroke-width="4" />
    <circle cx="55" cy="59" r="34" fill="#000" opacity="0.45" />
    <circle cx="55" cy="55" r="34" fill="url(#rim)" />
    <circle cx="55" cy="55" r="29" fill="url(#cap)" />
    <path d="M{at(angle, 14)} L{at(angle, 27)}" stroke="#d6e4ea" stroke-width="3" stroke-linecap="round" />
  </svg>
  <p>{knob.label}</p>
  <output>{value.toFixed(knob.digits)}</output>
</div>

<style>
  div {
    width: 110px;
    text-align: center;
  }
  svg {
    display: block;
    cursor: ns-resize;
    touch-action: none;
    outline: none;
  }
  p {
    margin: 4px 0 6px;
    color: var(--dim);
    font-size: 11px;
  }
  output {
    display: inline-block;
    width: 56px;
    padding: 3px 0;
    background: #050a0d;
    border: 1px solid var(--line);
    border-radius: 3px;
    color: var(--accent);
  }
</style>
