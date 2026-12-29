<script lang="ts">
  import {BookOpen, ChevronDown, Info} from '@lucide/svelte';
  import Popover from '../lib/ui/Popover.svelte';
  import PixelArt from './PixelArt.svelte';
  import type {Shelf, Starter} from './templateFields';

  let {shelf, selected}: {shelf: Shelf; selected: Starter} = $props();
  const count = $derived(shelf?.books.reduce((n, book) => n + book.seed_entries.length, 0) ?? 0);
</script>

<div class="flex items-center gap-3">
  <PixelArt icon={selected.icon} class="w-8 shrink-0 text-primary-ink" />
  <div class="min-w-0">
    <h2 class="text-lg font-medium [overflow-wrap:anywhere]">{shelf.name}</h2>
    <p class="text-sm text-muted-foreground">{shelf.books.length} books and {count} starter notes</p>
  </div>
</div>
<div class="mt-4 grid gap-0.5">
  {#each shelf.books as book (book.name)}
    <details class="group min-w-0">
      <summary class="-mx-2 flex min-h-11 cursor-pointer list-none items-center gap-3 rounded-md px-2 outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
        <BookOpen class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        <span class="min-w-0 flex-1 font-medium capitalize [overflow-wrap:anywhere]">{book.name}</span>
        <span class="text-sm text-muted-foreground">{book.seed_entries.length} {book.seed_entries.length === 1 ? 'note' : 'notes'}</span>
        <ChevronDown class="size-4 text-muted-foreground group-open:rotate-180" aria-hidden="true" />
      </summary>
      <div class="space-y-3 pb-4 pl-7 text-sm leading-relaxed [overflow-wrap:anywhere]">
        <p class="text-muted-foreground">{book.description}</p>
        {#each book.seed_entries as note (note.name)}
          <section>
            <div class="flex items-center justify-between gap-2">
              <h3 class="min-w-0 font-medium">{note.name}</h3>
              {#if note.description}
                <Popover label={'About ' + note.name} class="w-56 max-w-[calc(100vw-6rem)] p-3 shadow-sm"
                  triggerClass="-my-2 grid size-9 place-items-center rounded-md text-muted-foreground hover:text-foreground aria-expanded:bg-accent aria-expanded:text-foreground">
                  {#snippet trigger()}<Info class="size-4" aria-hidden="true" />{/snippet}
                  {#snippet children()}<p>{note.description}</p>{/snippet}
                </Popover>
              {/if}
            </div>
            <p class="mt-1 whitespace-pre-wrap text-muted-foreground">{note.text}</p>
            {#if note.labels?.length}<p class="mt-1 text-xs text-primary-ink">{note.labels.join(', ')}</p>{/if}
          </section>
        {/each}
      </div>
    </details>
  {/each}
</div>
