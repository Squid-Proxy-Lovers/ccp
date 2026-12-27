<script module lang="ts">
  import type {PixelIcon} from './PixelArt.svelte';

  type Field = {key: string; label: string; hint: string; required?: boolean};
  type Starter = {name: string; label: string; icon: PixelIcon; description: string; fields: Field[]};
  type Book = {name: string; description: string; seed_entries: {name: string; description?: string; text: string; labels: string[]}[]};
  type Shelf = {name: string; books: Book[]};
  export type Selection = Pick<Starter, 'label' | 'icon'> & {
    template: {name: string; variables: Record<string, string>}; shelf: string;
  };

  // Only the setup questions live here. The server renders the same plans as the CLI.
  const starters: Starter[] = [
    {name: 'empty', label: 'Blank workspace', icon: 'squid', description: 'Organize your own shelves and books.', fields: []},
    {name: 'code-review', label: 'Code review', icon: 'search', description: 'Check changes and verify findings.',
      fields: [{key: 'scope', label: 'What are you reviewing?', hint: 'Current changes'}]},
    {name: 'research-handoff', label: 'Research handoff', icon: 'book', description: 'Collect evidence and open questions.',
      fields: [{key: 'topic', label: 'Research topic', hint: 'Investigation'}]},
    {name: 'hill-climbing', label: 'Hill climbing', icon: 'peaks', description: 'Compare experiments against a baseline.',
      fields: [
        {key: 'objective', label: 'What do you want to improve?', hint: 'Reduce build time', required: true},
        {key: 'eval_command', label: 'Evaluation command', hint: 'e.g. time make build'},
        {key: 'runs', label: 'Runs per experiment', hint: '3'},
        {key: 'noise_floor', label: 'Baseline variability', hint: 'e.g. 2%'},
        {key: 'constraints', label: 'Constraints', hint: 'Keep the test data fixed'},
      ]},
  ];
</script>

<script lang="ts">
  import {onMount, tick} from 'svelte';
  import {ArrowLeft, BookOpen, Check, ChevronDown, ChevronRight, CircleAlert, Eye, Info} from '@lucide/svelte';
  import Button from '../lib/ui/Button.svelte';
  import Popover from '../lib/ui/Popover.svelte';
  import Input from '../lib/ui/Input.svelte';
  import {setupRequest, SetupError} from '../lib/setup.js';
  import PixelArt from './PixelArt.svelte';

  let {current, onchoose, oncomplete}: {
    current: Selection | null; onchoose: (choice: Selection | null) => void; oncomplete: () => void;
  } = $props();

  let selected = $state<Starter>();
  let values = $state<Record<string, string>>({});
  let shelf = $state<Shelf>();
  let busy = $state(false);
  let error = $state('');
  let title: HTMLHeadingElement;
  const count = $derived(shelf?.books.reduce((n, book) => n + book.seed_entries.length, 0) ?? 0);

  async function focusTitle() {
    await tick();
    title?.focus();
  }
  onMount(() => { void focusTitle(); });

  function choose(item: Starter) {
    if (!item.fields.length) return onchoose(null);
    selected = item;
    const saved = current?.template.name === item.name ? current.template.variables : {};
    values = Object.fromEntries(item.fields.map(({key}) => [key, saved[key] ?? '']));
    void focusTitle();
  }
  function back() {
    if (busy) return;
    if (shelf) shelf = undefined;
    else if (selected) selected = undefined;
    else return onchoose(current);
    error = '';
    void focusTitle();
  }

  function selection(item: Starter) {
    const variables: Record<string, string> = {};
    for (const {key} of item.fields) {
      const value = values[key]?.trim();
      if (value) variables[key] = value;
    }
    return {name: item.name, variables};
  }
  async function preview() {
    if (!selected || busy || shelf) return;
    busy = true;
    error = '';
    try {
      const plan = await setupRequest('preview', selection(selected));
      shelf = plan.shelves[0];
      void focusTitle();
    } catch (cause) {
      if (cause instanceof SetupError && cause.status === 409) return oncomplete();
      error = cause instanceof SetupError ? cause.message : 'Couldn’t preview this template. Try again.';
    } finally { busy = false; }
  }
  function accept() {
    if (!selected || !shelf) return;
    onchoose({template: selection(selected), shelf: shelf.name, label: selected.label, icon: selected.icon});
  }
</script>

{#snippet field(input: Field)}
  <div class="grid gap-2">
    <label class="text-sm font-medium" for={'template-' + input.key}>{input.label}</label>
    <Input id={'template-' + input.key} placeholder={input.hint} required={input.required} disabled={busy}
      class="h-11 text-base" autocomplete="off" maxlength={256} bind:value={values[input.key]} />
  </div>
{/snippet}

<Button variant="ghost" class="-ml-3 mb-3 h-10 text-muted-foreground" disabled={busy} onclick={back}>
  <ArrowLeft aria-hidden="true" /> Back
</Button>
<h1 class="stage-heading outline-none" tabindex="-1" bind:this={title}>
  {shelf ? 'Template preview' : selected?.label ?? 'Choose a template'}
</h1>
{#if shelf && selected}
  <p role="status" class="mt-2 flex items-center gap-2 text-sm text-muted-foreground">
    <Eye class="size-4 text-primary-ink" aria-hidden="true" /> Dry run. Nothing has been created.
  </p>
  <div class="mt-7 flex items-center gap-3">
    <PixelArt icon={selected.icon} class="w-8 shrink-0 text-primary-ink" />
    <div class="min-w-0">
      <h2 class="text-lg font-medium [overflow-wrap:anywhere]">{shelf.name}</h2>
      <p class="text-sm text-muted-foreground">{shelf.books.length} books and {count} starter notes</p>
    </div>
  </div>
  <div class="mt-4 grid gap-0.5">
    {#each shelf.books as book (book.name)}
      <details class="group">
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
                <h3 class="font-medium">{note.name}</h3>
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
  <Button id="use-template" class="mt-6 h-11 w-full" onclick={accept}>Use this template <Check aria-hidden="true" /></Button>
{:else if selected}
  <p class="mt-2 text-muted-foreground">{selected.description}</p>
  <form class="mt-7 grid grid-cols-1 gap-5" onsubmit={event => { event.preventDefault(); void preview(); }}>
    {#if selected.fields[0]}{@render field(selected.fields[0])}{/if}
    {#if selected.fields.length > 1}
      <details class="group">
        <summary class="flex min-h-10 w-fit cursor-pointer list-none items-center gap-2 rounded text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
          Experiment settings <ChevronDown class="size-4 group-open:rotate-180" aria-hidden="true" />
        </summary>
        <div class="mt-3 grid gap-4">
          {#each selected.fields.slice(1) as input (input.key)}{@render field(input)}{/each}
        </div>
      </details>
    {/if}
    {#if error}<p role="alert" class="flex items-center gap-2 text-sm text-destructive"><CircleAlert class="size-4" aria-hidden="true" />{error}</p>{/if}
    <Button type="submit" id="preview-template" class="h-11 w-full" {busy}
      disabled={selected.fields.some(input => input.required && !values[input.key]?.trim())}>
      {#if !busy}<Eye aria-hidden="true" />{/if} {busy ? 'Loading preview…' : 'Preview template'}
    </Button>
  </form>
{:else}
  <p class="mt-2 text-muted-foreground">Preview the books and notes before you start.</p>
  <div class="mt-6 grid gap-1">
    {#each starters as item (item.name)}
      {@const active = item.name === (current?.template.name ?? 'empty')}
      <button type="button" id={'template-' + item.name} aria-pressed={active} onclick={() => choose(item)}
        class={['-mx-3 flex cursor-pointer items-center gap-4 rounded-xl px-3 py-4 text-left outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring', active && 'bg-foreground/[0.055]']}>
        <PixelArt icon={item.icon} class="w-7 shrink-0 text-primary-ink" />
        <span class="min-w-0 flex-1">
          <span class="block font-medium">{item.label}</span>
          <span class="mt-0.5 block text-sm text-muted-foreground">{item.description}</span>
        </span>
        {#if active}<Check class="size-4 text-primary-ink" aria-hidden="true" />
        {:else}<ChevronRight class="size-4 text-muted-foreground" aria-hidden="true" />{/if}
      </button>
    {/each}
  </div>
{/if}
