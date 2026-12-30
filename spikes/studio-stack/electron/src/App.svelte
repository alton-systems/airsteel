<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<script lang="ts">
  import { onMount } from "svelte";
  import { afterPaint } from "./bench";
  import { connect, onTick, send } from "./core";
  import Editor from "./Editor.svelte";
  import Graph from "./Graph.svelte";
  import KnobView from "./Knob.svelte";
  import Meter from "./Meter.svelte";
  import { findNumber, findPatterns, knobs, source, type Knob } from "./score";

  let text = $state(source);
  let step = $state(-1);
  let bar = $state(0);
  let editor: Editor;

  const values = $derived(knobs.map((knob) => findNumber(text, knob.id)?.value ?? knob.min));
  const patterns = $derived(findPatterns(text));

  function turn(knob: Knob, value: number) {
    const number = findNumber(text, knob.id);
    if (!number) return;
    editor.replace(number.from, number.to, value.toFixed(knob.digits));
    send({ type: "knob", id: knob.id, value });
  }

  onMount(() => {
    const ready = () =>
      afterPaint(() =>
        send({ type: "report", name: "ready", at: performance.timeOrigin + performance.now() }),
      );
    // With the editor's font, or the first paint is not the real one.
    document.fonts.ready.then(() => connect(ready));
    return onTick((tick) => {
      step = tick.step;
      bar = tick.bar;
    });
  });
</script>

<header>
  <b>airsteel studio</b>
  <span class="lamp" class:on={step >= 0}></span>
  <span>132 BPM</span>
  <span class="clock">BAR {String(bar).padStart(3, "0")} STEP {String(step + 1).padStart(2, "0")}</span>
</header>
<main>
  <Editor bind:this={editor} bind:text {step} />
  <Graph {patterns} {step} {bar} />
  <section>
    {#each knobs as knob, i (knob.id)}
      <KnobView {knob} value={values[i]} onturn={(value) => turn(knob, value)} />
    {/each}
    <Meter />
  </section>
</main>

<style>
  header {
    height: 40px;
    padding: 0 16px;
    display: flex;
    align-items: center;
    gap: 14px;
    background: var(--panel);
    border-bottom: 1px solid var(--line);
    color: var(--dim);
  }
  b {
    color: var(--fg);
  }
  .lamp {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--line);
  }
  .lamp.on {
    background: var(--live);
    box-shadow: 0 0 8px var(--live);
  }
  .clock {
    margin-left: auto;
    color: var(--accent);
  }
  main {
    display: grid;
    grid-template: 480px 280px / 640px 640px;
  }
  section {
    position: relative;
    display: flex;
    padding: 55px 0 0 15px;
    background: linear-gradient(#161d24, #0c1116);
    border-top: 1px solid var(--line);
  }
</style>
