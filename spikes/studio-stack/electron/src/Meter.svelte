<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<script lang="ts">
  import { onMount } from "svelte";
  import { onTick } from "./core";

  const SEGMENTS = 32;
  let canvas: HTMLCanvasElement;

  onMount(() => {
    const scale = devicePixelRatio;
    canvas.width = 70 * scale;
    canvas.height = 200 * scale;
    const context = canvas.getContext("2d")!;
    context.scale(scale, scale);
    const draw = (levels: number[]) => {
      context.clearRect(0, 0, 70, 200);
      levels.forEach((level, channel) => {
        for (let i = 0; i < SEGMENTS; i++) {
          const colour = i >= 29 ? "#a78bfa" : i >= 23 ? "#d49a4a" : "#86efac";
          context.fillStyle = i < level * SEGMENTS ? colour : "#1b242c";
          context.fillRect(8 + channel * 30, 194 - i * 6, 24, 4);
        }
      });
    };
    draw([0, 0]);
    return onTick(({ l, r }) => draw([l, r]));
  });
</script>

<canvas bind:this={canvas}></canvas>
<p>L &nbsp; R</p>

<style>
  canvas {
    position: absolute;
    left: 520px;
    top: 24px;
    width: 70px;
    height: 200px;
    background: #050a0d;
    border-radius: 4px;
  }
  p {
    position: absolute;
    left: 520px;
    top: 228px;
    width: 70px;
    margin: 0;
    text-align: center;
    color: var(--dim);
    font-size: 11px;
  }
</style>
