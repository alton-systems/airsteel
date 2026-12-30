<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<script lang="ts">
  import { Background, SvelteFlow } from "@xyflow/svelte";
  import "@xyflow/svelte/dist/base.css";
  import { setContext } from "svelte";
  import Cable from "./Cable.svelte";
  import Device from "./Device.svelte";
  import type { Pattern } from "./score";

  let { patterns, step, bar }: { patterns: Pattern[]; step: number; bar: number } = $props();

  // By context, and not in the nodes' data: a step would rebuild every node.
  setContext("playing", {
    get step() {
      return step;
    },
    get bar() {
      return bar;
    },
    steps: (index: number) => patterns[index]?.steps ?? "",
  });

  const device = (id: string, x: number, y: number, data: object) => ({
    id,
    type: "device",
    position: { x, y },
    data: data as Record<string, unknown>,
  });
  const cable = (source: string, colour: string, targetHandle: string) => ({
    id: source,
    type: "cable",
    source,
    target: "mixer",
    targetHandle,
    data: { colour },
  });
  let nodes = $state.raw([
    device("kick", 40, 50, { title: "KICK 808", pattern: 0 }),
    device("bass", 40, 280, { title: "ACID BASS", pattern: 3 }),
    device("mixer", 390, 165, { title: "MIXER" }),
  ]);
  let edges = $state.raw([cable("kick", "#2dd4bf", "in0"), cable("bass", "#d49a4a", "in1")]);
</script>

<div>
  <SvelteFlow
    bind:nodes
    bind:edges
    nodeTypes={{ device: Device }}
    edgeTypes={{ cable: Cable }}
    proOptions={{ hideAttribution: true }}
    zoomOnDoubleClick={false}
  >
    <Background gap={20} bgColor="#0a0f14" patternColor="#1b242c" />
  </SvelteFlow>
</div>

<style>
  div {
    overflow: hidden;
  }
</style>
