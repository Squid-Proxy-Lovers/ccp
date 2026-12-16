<script lang="ts">
  import {workspaceAvatar} from './workspaceAvatar.js';

  let {id, class: className = ''}: {id: string; class?: string} = $props();
  const art = $derived(workspaceAvatar(id));
</script>

<svg viewBox="0 0 16 16" class={['shrink-0 rounded-[24%]', className]} aria-hidden="true">
  <g class={art.color} fill="currentColor">
    <rect width="16" height="16" opacity="0.12" />
    <g transform="translate(2 2)" shape-rendering="crispEdges">
      <path d={art.shade} opacity="0.55" />
      <path d={art.path} />
    </g>
  </g>
</svg>
