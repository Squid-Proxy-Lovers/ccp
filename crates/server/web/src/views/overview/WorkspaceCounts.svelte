<script lang="ts">
  import {Archive, ChevronRight, BookOpen, Files, Library, Users} from '@lucide/svelte';
  import {whole, type Overview} from './types';

  let {overview, wide = false, onopen}: {
    overview: Overview; wide?: boolean; onopen: (view: 'context' | 'access') => void;
  } = $props();
  const totals = $derived(overview.totals);
  const inventory = $derived([
    {icon: Files, label: 'Entries', count: totals.entries},
    {icon: Archive, label: 'Archived entries', count: totals.archived_entries},
    {icon: BookOpen, label: 'Books', count: totals.books},
    {icon: Library, label: 'Active shelves', count: totals.shelves},
  ]);
</script>

<section aria-label="Workspace counts" class={['min-w-0 order-last', wide && 'col-span-full']}>
  <div class="mb-2 flex min-h-9 items-center justify-between">
    <h2 class="section-heading">Workspace</h2>
    <button type="button" onclick={() => onopen('context')} class="inline-flex min-h-9 cursor-pointer items-center gap-1 rounded text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
      Context <ChevronRight aria-hidden="true" class="size-4" />
    </button>
  </div>
  <dl class={wide ? 'grid @min-[44rem]:grid-cols-[1fr_1.2fr_1fr_1.2fr_1fr] @min-[58rem]:grid-cols-5 @min-[44rem]:gap-4' : ''}>
    {#each inventory as item (item.label)}
      <div class={['flex min-h-10 items-center justify-between gap-2.5 text-sm', wide && '@min-[44rem]:flex-col @min-[44rem]:items-start @min-[44rem]:justify-start @min-[44rem]:gap-1.5']}>
        <dt class="flex items-center gap-2.5 text-muted-foreground"><item.icon aria-hidden="true" class="size-4 shrink-0" /> {item.label}</dt>
        <dd class={['tabular font-medium', wide && '@min-[44rem]:text-xl']}>{whole.format(item.count)}</dd>
      </div>
    {/each}
    <div>
      <dt class="sr-only">Client access</dt>
      <dd>
        <button type="button" class={['-mx-2 flex min-h-10 w-[calc(100%+1rem)] cursor-pointer items-center gap-2.5 rounded-lg px-2 text-left text-sm hover:bg-foreground/5 focus-visible:ring-2 focus-visible:ring-ring',
          wide && '@min-[44rem]:flex-col @min-[44rem]:items-start @min-[44rem]:gap-1.5']} onclick={() => onopen('access')}>
          <span class="flex flex-1 items-center gap-2.5 text-muted-foreground">
            <Users class="size-4 shrink-0" aria-hidden="true" />
            <span>Clients<span class={wide ? '@min-[44rem]:@max-[58rem]:sr-only' : ''}>{' with access'}</span> <ChevronRight class="inline size-3.5" aria-hidden="true" /></span>
          </span>
          <span class={['tabular font-medium', wide && '@min-[44rem]:text-xl']}>{whole.format(overview.access.active_clients)}</span>
        </button>
      </dd>
    </div>
  </dl>
</section>
