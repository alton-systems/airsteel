<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<script lang="ts">
  import type { EdgeProps } from "@xyflow/svelte";

  let { sourceX, sourceY, targetX, targetY, data }: EdgeProps = $props();

  // A cable leaves its jack sideways and hangs a little.
  const reach = $derived(Math.max(60, Math.abs(targetX - sourceX) * 0.5));
  const path = $derived(
    `M${sourceX} ${sourceY} C${sourceX + reach} ${sourceY + 40} ${targetX - reach} ${targetY + 40} ${targetX} ${targetY}`,
  );
</script>

<g fill="none" stroke-linecap="round">
  <path d={path} transform="translate(0 4)" stroke="#000" stroke-opacity="0.5" stroke-width="6" />
  <path d={path} stroke={data?.colour as string} stroke-width="5" />
  <path d={path} transform="translate(0 -1)" stroke="#fff" stroke-opacity="0.3" stroke-width="1" />
</g>
