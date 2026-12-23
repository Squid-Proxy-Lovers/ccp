<script lang="ts">
  import {workspaceAvatar} from './workspaceAvatar.js';

  let {id, class: className = ''}: {id: string; class?: string} = $props();
  const art = $derived(workspaceAvatar(id));
</script>

<svg viewBox="0 0 16 16" class={['shrink-0 rounded-[24%]', className]} aria-hidden="true">
  {#if 'rarity' in art}
    <title>{art.name.slice(0, 1).toUpperCase() + art.name.slice(1)} ({art.rarity})</title>
  {/if}
  <g class={art.color} fill="currentColor">
    <rect width="16" height="16" opacity="0.12" />
    <g transform="translate(2 2)" shape-rendering="crispEdges">
      {#if 'glint' in art}
        <path d={art.shade} class={art.accent} fill="currentColor" />
        <path d={art.glint} class={art.highlight} fill="currentColor" />
      {:else}
        <path d={art.shade} opacity="0.55" />
      {/if}
      <path d={art.path} />
    </g>
  </g>
</svg>
