<script lang="ts" generics="T extends {id: string}">
  import {tick, untrack, type Snippet} from 'svelte';
  import {ChevronLeft, ChevronRight, Plus, RotateCcw, Search, X} from '@lucide/svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Empty from '../../lib/ui/Empty.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import Skeleton from '../../lib/ui/Skeleton.svelte';
  import Delayed from '../../lib/ui/Delayed.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import type {Pager} from './pager.svelte';
  import {relative, stamp} from '../../lib/notify.svelte';
  import LibraryMark from './LibraryMark.svelte';

  const app = mountedView(panelApp);
  let {id, kind, title, pager, selectedId, pinned = null, label, detail, creator, badge, onselect, time, emptyText,
    onretry, actions, create, draft = false, onnew, class: className}: {
    id: string; kind: 'shelf' | 'book' | 'entry'; title: string; pager: Pager<T>; selectedId: string | null;
    pinned?: T | null; label: (item: T) => string; detail?: (item: T) => string; badge?: (item: T) => string | undefined;
    creator?: (item: T) => string;
    onselect: (item: T) => void; time: (item: T) => number; emptyText: string; onretry: () => void;
    actions?: Snippet; create?: Snippet<[() => void]>; draft?: boolean; onnew?: () => void; class: string;
  } = $props();

  let creating = $state(untrack(() => draft));
  let query = $state('');
  const filter = $derived(query.trim().toLowerCase());
  const offPage = (item: T) => item === pinned && !pager.items.some(other => other.id === item.id);
  const rows = $derived(pinned && offPage(pinned) ? [pinned, ...pager.items] : pager.items);
  const matches = $derived(filter ? rows.filter(item =>
    label(item).toLowerCase().includes(filter) || detail?.(item)?.toLowerCase().includes(filter)) : rows);
  const paged = $derived(Boolean(pager.after || pager.next));
  let list: HTMLElement | undefined = $state();
  let search: HTMLInputElement | null = $state(null);

  async function toggleCreate() {
    if (onnew) { onnew(); return; }
    creating = !creating;
    await tick();
    if (creating) app.effect(() => document.getElementById(`create-${kind}-name`)?.focus());
  }

  async function turn(action: () => Promise<void>, key: string) {
    await app.run(action, key);
    await tick();
    app.effect(() => {
      if (document.activeElement === document.body || !document.activeElement?.isConnected) {
        (list?.querySelector<HTMLElement>('[data-row]') ?? document.getElementById(`${id}-title`))?.focus();
      }
    });
  }
</script>

<section aria-labelledby={`${id}-title`} class={['@container/pane min-h-0 min-w-0 flex-col', className]}>
  <div class="flex min-h-9 flex-wrap items-center justify-between gap-2">
    <h2 id={`${id}-title`} tabindex="-1" class="min-w-0 scroll-mt-24 rounded section-heading outline-none focus-visible:ring-2 focus-visible:ring-ring">
      {title}
      {#if pager.loaded && !paged && !filter && pager.items.length}
        <span class="tabular ml-1 text-xs font-normal text-muted-foreground">{pager.items.length}</span>
      {/if}
    </h2>
    <div class="flex flex-wrap items-center gap-1">
      {@render actions?.()}
      {#if create || onnew}
        <Button size="sm" variant={creating ? 'ghost' : 'default'} disabled={app.busy}
          aria-expanded={create ? creating : undefined} onclick={toggleCreate}>
          {#if creating}<X /> Close{:else}<Plus /> {draft ? 'Resume' : 'New'} {kind}{/if}
        </Button>
      {/if}
    </div>
  </div>
  {#if create && creating}
    <div class="max-w-xl">
      {@render create(() => { creating = false; query = ''; })}
    </div>
  {/if}
  {#if pager.loaded && (rows.length > 1 || paged || query)}
    <div class="relative mt-4">
      <Search class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden="true" />
      <Input bind:value={query} bind:ref={search} placeholder={paged ? 'Filter this page' : `Find ${title.toLowerCase()}`}
        aria-label={`Filter ${title.toLowerCase()}${paged ? ' on this page' : ''}`} class="rounded-lg pr-10 pl-9 text-base sm:text-sm" autocomplete="off" spellcheck={false} />
      {#if query}
        <button type="button" aria-label="Clear filter" class="absolute top-0 right-0 grid size-9 cursor-pointer place-items-center rounded-md text-muted-foreground hover:text-foreground"
          onclick={() => { query = ''; search?.focus(); }}><X class="size-4" /></button>
      {/if}
    </div>
  {/if}

  <div bind:this={list} class="-mx-2 mt-2 min-h-0 overflow-y-auto md:max-h-[max(16rem,55dvh)]" aria-busy={pager.loading || undefined}>
    {#if pager.error}
      <div class="flex flex-wrap items-center justify-between gap-2 p-2 text-sm" role="alert">
        <p class="text-destructive">{pager.loaded ? 'Couldn’t refresh. Showing the previous page.' : pager.error}</p>
        <Button variant="outline" size="sm" busy={app.working(`${id}-retry`)} onclick={onretry}><RotateCcw /> Retry</Button>
      </div>
    {/if}
    {#if !pager.loaded && !pager.error}
      <span class="sr-only" role="status">Loading {title.toLowerCase()}</span>
      <Delayed>
        {#each ['w-28', 'w-20', 'w-32', 'w-24'] as width, index (index)}
          <div class="flex items-center gap-3 p-2" aria-hidden="true">
            <Skeleton class="size-9" /><Skeleton class={['h-4', width]} />
          </div>
        {/each}
      </Delayed>
    {:else if pager.loaded && !matches.length}
      {#if filter}
        <Empty art="search" title={paged ? 'No matches on this page' : 'No matches'}>
          <Button size="sm" variant="outline" onclick={() => { query = ''; search?.focus(); }}>Clear filter</Button>
        </Empty>
      {:else if !(create && creating) && !pager.error}
        <Empty art="book" title={paged ? 'This page is empty' : emptyText} />
      {/if}
    {:else if matches.length}
      <ul class="grid grid-cols-1 gap-1" aria-label={title}>
        {#each matches as item (item.id)}
          {@const selected = item.id === selectedId}
          {@const byline = creator?.(item)}
          {@const tag = badge?.(item) ?? (offPage(item) ? 'Off page' : undefined)}
          <li class="min-w-0">
            <button type="button" data-row={`${kind}:${item.id}`} aria-current={selected ? 'true' : undefined} onclick={() => onselect(item)}
              class="flex min-h-14 w-full cursor-pointer items-center gap-3 rounded-xl p-2 text-left text-sm outline-none hover:bg-foreground/5 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset aria-[current=true]:bg-primary/10">
              <LibraryMark {kind} id={item.id} />
              <span class="min-w-0 flex-1">
                <bdi class="block truncate font-medium" title={label(item)}>{label(item)}</bdi>
                {#if detail?.(item)}<span class="line-clamp-2 text-[13px] leading-5 text-muted-foreground [overflow-wrap:anywhere] @min-[32rem]/pane:line-clamp-1" title={detail(item)}>{detail(item)}</span>{/if}
                {#if byline}<span class="block truncate text-xs text-muted-foreground @min-[32rem]/pane:hidden" title={byline}>{byline}</span>{/if}
              </span>
              {#if tag}<Badge tone="outline">{tag}</Badge>{/if}
              <span class="hidden max-w-[40%] text-right text-xs leading-5 text-muted-foreground @min-[32rem]/pane:grid">
                {#if byline}<span class="truncate font-medium text-foreground" title={byline}>{byline}</span>{/if}
                <time datetime={new Date(time(item)*1000).toISOString()} title={stamp(time(item))}>
                  {kind === 'entry' ? 'Updated' : 'Created'} {relative(time(item))}
                </time>
              </span>
              <ChevronRight class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
  {#if pager.loaded && paged}
    <nav aria-label={`${title} pages`} class="mt-4 flex flex-wrap items-center justify-between gap-1">
      <span class="tabular text-xs text-muted-foreground">Page {pager.page}</span>
      <div class="flex gap-1">
        {#if pager.after}
          <Button variant="ghost" size="sm" busy={app.working(`${id}-first`)} onclick={() => turn(() => pager.first(), `${id}-first`)}><ChevronLeft /> First</Button>
        {/if}
        {#if pager.next}
          <Button variant="ghost" size="sm" busy={app.working(`${id}-next`)} onclick={() => turn(() => pager.forward(), `${id}-next`)}>Next <ChevronRight /></Button>
        {/if}
      </div>
    </nav>
  {/if}
</section>
