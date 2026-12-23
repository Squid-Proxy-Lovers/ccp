<script lang="ts">
  import {revisionDiff} from '../../lib/revisionDiff.js';
  import type {Snapshot} from './content';
  let {before, after}: {before: Snapshot | null; after: Snapshot} = $props();
  const diff = $derived(revisionDiff(before?.content.text ?? '', after.content.text));
  const metadata = $derived([
    {field: 'Description', old: before?.content.description ?? '', next: after.content.description},
    {field: 'Labels', old: JSON.stringify(before?.content.labels ?? []), next: JSON.stringify(after.content.labels)},
  ].filter(item => item.old !== item.next));
</script>

<section class="min-w-0 overflow-hidden rounded-lg border text-xs" aria-label="Revision diff">
  <header class="flex flex-wrap items-center gap-3 bg-muted/50 px-3 py-2 font-medium">
    <span>{before ? 'Revision ' + before.revision.revision : 'Empty entry'} → Revision {after.revision.revision}</span>
    <span class="text-emerald-800 dark:text-emerald-300">+{diff.added} added</span>
    <span class="text-red-800 dark:text-red-300">−{diff.removed} removed</span>
  </header>
  {#each metadata as item}
    <p class="border-t px-3 py-2 font-medium">{item.field}</p>
    <p class="whitespace-pre-wrap bg-red-500/10 px-3 py-1 font-mono [overflow-wrap:anywhere]">− {item.old || '(empty)'}</p>
    <p class="whitespace-pre-wrap bg-emerald-500/10 px-3 py-1 font-mono [overflow-wrap:anywhere]">+ {item.next || '(empty)'}</p>
  {/each}
  {#if diff.block}<p class="px-3 py-2">Large edit shown as a block replacement.</p>{/if}
  {#if !diff.rows.length && !metadata.length}<p class="px-3 py-2 text-muted-foreground">No content changes.</p>{/if}
  <div class="max-h-96 overflow-auto font-mono">
    {#each diff.rows as row}
      <div class={'grid grid-cols-[4rem_4rem_1.5rem_minmax(0,1fr)] py-0.5 ' + (row.sign === '+' ? 'bg-emerald-500/10' : row.sign === '-' ? 'bg-red-500/10' : '')}>
        <span class="select-none pr-2 text-right text-muted-foreground">{row.old ?? ''}</span>
        <span class="select-none pr-2 text-right text-muted-foreground">{row.next ?? ''}</span>
        <span class="text-center font-bold">{row.sign}</span>
        <span class="whitespace-pre-wrap pr-2 [overflow-wrap:anywhere]">{row.text}</span>
      </div>
    {/each}
  </div>
  {#if diff.omitted}<p class="border-t p-2">{diff.omitted} more lines omitted. Read each revision for the full text.</p>{/if}
</section>
