<script lang="ts">
  // A row of spines, a closed book, then an individual page.
  let {kind, id, inline = false}: {kind: 'shelf' | 'book' | 'entry'; id: string; inline?: boolean} = $props();
  const inks = [
    'text-teal-700 dark:text-teal-300', 'text-indigo-700 dark:text-indigo-300',
    'text-rose-700 dark:text-rose-300', 'text-sky-700 dark:text-sky-300',
    'text-amber-700 dark:text-amber-300', 'text-purple-700 dark:text-purple-300',
  ];
  const seed = $derived([...id].reduce((h, c) => Math.imul(h ^ c.charCodeAt(0), 16777619), 2166136261) >>> 0);
</script>

<svg viewBox={inline ? '2 2 16 16' : '0 0 20 20'} class={['shrink-0', inline ? 'size-5' : 'size-9 rounded-lg', kind === 'entry' ? 'text-primary-ink' : inks[seed % inks.length]]}
  fill="currentColor" aria-hidden="true">
  {#if !inline}<rect width="20" height="20" opacity="0.08" />{/if}
  <g shape-rendering="crispEdges">
    {#if kind === 'shelf'}
      <path d="M3 14h14v1H3zM4 6h3v8H4zM8 4h3v10H8zM12 7h1v7h-1z" />
      <path d="M13 6h2v3h1v3h1v2h-2v-2h-1V9h-1z" opacity=".6" />
      <path d="M4 8h3v1H4zM8 6h3v1H8zM8 12h3v1H8z" class="fill-background" opacity=".8" />
    {:else if kind === 'book'}
      <path d="M5 4h1V3h9v11H6v1h9v1H6v-1H5z" />
      <path d="M7 3h1v11H7zM10 3h3v6h-1V8h-1v1h-1z" class="fill-background" opacity=".75" />
    {:else}
      <path d="M5 4h7v1h1v1h1v1h1v9H5z" opacity=".15" />
      <path d="M5 4h7v1H6v10h8V7h1v9H5zM11 5h1v2h2v1h-3zM12 5h1v1h-1zM13 6h1v1h-1zM8 10h5v1H8zM8 12h4v1H8z" />
    {/if}
  </g>
</svg>
