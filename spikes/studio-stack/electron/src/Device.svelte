<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<script lang="ts">
  import { Handle, Position } from "@xyflow/svelte";
  import { getContext } from "svelte";

  type Playing = { step: number; bar: number; steps: (index: number) => string };
  let { data }: { data: { title: string; pattern?: number } } = $props();
  const playing = getContext<Playing>("playing");

  const steps = $derived(data.pattern === undefined ? "" : playing.steps(data.pattern));
  const lit = $derived(playing.step >= 0 && (!steps || steps[playing.step % steps.length] !== "."));
</script>

<div class="device">
  {#each ["left:6px;top:6px", "right:6px;top:6px", "left:6px;bottom:6px", "right:6px;bottom:6px"] as style (style)}
    <i class="screw" {style}></i>
  {/each}
  <span class="title">{data.title}</span>
  <i class="led" class:lit></i>
  <div class="screen">
    {#if steps}
      {#each steps as char, i (i)}
        <i class="cell" class:hit={char !== "."} class:now={i === playing.step}></i>
      {/each}
    {:else}
      BAR {String(playing.bar).padStart(3, "0")}<br />STEP {String(playing.step + 1).padStart(2, "0")}
    {/if}
  </div>
  <i class="dial" style="left: 24px"></i>
  <i class="dial" style="left: 60px"></i>
  <i class="dial" style="left: 96px"></i>
  {#if steps}
    <Handle type="source" position={Position.Right} />
  {:else}
    <Handle type="target" id="in0" position={Position.Left} style="top: 45px" />
    <Handle type="target" id="in1" position={Position.Left} style="top: 95px" />
  {/if}
</div>

<style>
  i {
    position: absolute;
  }
  .device {
    position: relative;
    width: 200px;
    height: 140px;
    background: linear-gradient(#26313a, #141b21);
    border: 1px solid #3a4853;
    border-radius: 6px;
    box-shadow: 0 6px 12px #0009;
  }
  .screw {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #0b1014;
    border: 1px solid #4a5963;
  }
  .title {
    position: absolute;
    left: 24px;
    top: 10px;
    font-size: 11px;
    font-weight: bold;
  }
  .led {
    right: 24px;
    top: 13px;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: #24352b;
  }
  .led.lit {
    background: var(--live);
    box-shadow: 0 0 9px var(--live);
  }
  .screen {
    position: absolute;
    left: 20px;
    top: 34px;
    width: 160px;
    height: 46px;
    padding: 7px 10px;
    background: #050a0d;
    border: 1px solid #000;
    border-radius: 3px;
    color: var(--accent);
    font-size: 12px;
    line-height: 16px;
    display: flex;
    gap: 2px;
  }
  .screen:not(:has(.cell)) {
    display: block;
  }
  .cell {
    position: static;
    flex: 1;
    background: #14201f;
  }
  .cell.hit {
    background: #1c7f73;
  }
  .cell.now {
    background: var(--live);
  }
  .dial {
    top: 94px;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    background: linear-gradient(#4a5963, #11171c);
    border: 3px solid #11171c;
  }
  .device :global(.svelte-flow__handle) {
    width: 14px;
    height: 14px;
    min-width: 0;
    background: #050a0d;
    border: 3px solid #8a9ba6;
    border-radius: 50%;
  }
</style>
