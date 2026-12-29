<script module lang="ts">
  import type {Starter, Field, Shelf} from './templateFields';
  export type Selection = Pick<Starter, 'label' | 'icon'> & {
    template: {name: string; variables: Record<string, string>}; shelf: string;
  };
</script>

<script lang="ts">
  import {onMount, tick} from 'svelte';
  import {ArrowLeft, Check, ChevronDown, ChevronRight, CircleAlert, Eye} from '@lucide/svelte';
  import Button from '../lib/ui/Button.svelte';
  import TemplateShelf from './TemplateShelf.svelte';
  import {starters, templateSelection} from './templateFields';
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

  async function preview() {
    if (!selected || busy || shelf) return;
    busy = true;
    error = '';
    try {
      const plan = await setupRequest('preview', templateSelection(selected, values));
      shelf = plan.shelves[0];
      void focusTitle();
    } catch (cause) {
      if (cause instanceof SetupError && cause.status === 409) return oncomplete();
      error = cause instanceof SetupError ? cause.message : 'Couldn’t preview this template. Try again.';
    } finally { busy = false; }
  }
  function accept() {
    if (!selected || !shelf) return;
    onchoose({template: templateSelection(selected, values), shelf: shelf.name, label: selected.label, icon: selected.icon});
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
  <div class="mt-7"><TemplateShelf {shelf} {selected} /></div>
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
