<script lang="ts">
  import {onDestroy, onMount, tick, untrack} from 'svelte';
  import {ChevronRight, Eye} from '@lucide/svelte';
  import PixelArt from '../components/PixelArt.svelte';
  import TemplateShelf from '../components/TemplateShelf.svelte';
  import {starters, suggestTemplate, templateFields, type Starter} from '../components/templateFields';
  import {app} from '../lib/app.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Field from '../lib/ui/Field.svelte';
  import Input from '../lib/ui/Input.svelte';
  import type {AppliedTemplate} from './manager';
  import {templateError, templateForm} from './template';

  let {prompt, sending = $bindable(), finish}: {
    prompt: string; sending: boolean; finish: (message: string, applied?: AppliedTemplate) => void;
  } = $props();

  const brief = untrack(() => prompt);
  const form = untrack(() => templateForm(app));
  const choices = starters.filter(item => item.fields.length);
  let selected = $state.raw<Starter | undefined>(suggestTemplate(brief));
  let values = $state<Record<string, string>>(untrack(() => selected ? templateFields(selected, brief) : {}));
  let proposal = $state.raw<Awaited<ReturnType<typeof form.preview>>>();
  let loading = $state(false);
  let error = $state('');
  let title: HTMLHeadingElement;

  async function focusStep() {
    await tick();
    title?.focus();
  }
  onMount(() => { void focusStep(); });
  onDestroy(form.cancel);

  function choose(item?: Starter) {
    selected = item;
    values = item ? templateFields(item, brief) : {};
    error = '';
    void focusStep();
  }

  function edit() {
    proposal = undefined;
    void focusStep();
  }

  async function preview(event: SubmitEvent) {
    event.preventDefault();
    if (!selected || loading || proposal || app.busy || !form.current()) return;
    error = templateError(selected, values);
    if (error) return;
    loading = true;
    try {
      proposal = await form.preview(selected, values);
      void focusStep();
    } catch (cause) {
      const status = (cause as {status?: number})?.status;
      error = status === 409 ? 'A shelf with this name already exists. Change the first field.'
        : status === 400 ? 'Check the fields and try a shorter shelf name.'
        : 'Couldn’t verify the preview. Nothing was created.';
    } finally { loading = false; }
  }

  function apply() {
    const intent = proposal;
    if (!intent || sending || app.busy || !form.current()) return;
    void app.run(async () => {
      sending = true;
      let outcome = 'uncertain';
      try { outcome = await intent.apply(); }
      catch { /* A lost response may mean the change was committed. */ }
      finally { sending = false; }
      if (outcome === 'applied') {
        finish('Template applied. Refresh Context to see the new shelf.', form.current() ? intent.selection : undefined);
      } else if (outcome === 'retired') {
        finish('This preview expired. Nothing was sent.');
      } else if (outcome === 'conflict') {
        error = 'The template changed or this shelf already exists. Check the fields and preview again.';
        edit();
      } else {
        finish('Template application unconfirmed. Check Context before applying another template. No retry was sent.');
      }
    }, 'manager-template');
  }
</script>

<div class="grid min-w-0 gap-4">
  <div class="flex items-center justify-between gap-2">
    <h3 class="section-heading flex min-w-0 items-center gap-2 outline-none" tabindex="-1" bind:this={title}>
      {#if selected && !proposal}<PixelArt icon={selected.icon} class="w-6 shrink-0 text-primary-ink" />{/if}
      {proposal ? 'Template preview' : selected?.label ?? 'Choose a template'}
    </h3>
    {#if selected && !proposal}
      <Button variant="ghost" size="sm" class="-mr-2 px-2 text-muted-foreground max-xl:h-11"
        disabled={loading} onclick={() => choose()}>Change template</Button>
    {/if}
  </div>

  {#if proposal && selected}
    <div class="grid gap-1">
      <p>Add one shelf to <strong><bdi>{app.workspace?.name}</bdi></strong> for everyone who can read this workspace.</p>
      <code class="text-xs text-muted-foreground">{proposal.workspace_id}</code>
    </div>
    <div class="min-w-0">
      <TemplateShelf shelf={proposal.shelf} {selected} />
    </div>
    <div class="flex flex-wrap items-center justify-end gap-2">
      <Button variant="ghost" class="mr-auto px-2 max-xl:h-11" disabled={sending} onclick={() => finish('Cancelled.')}>Cancel</Button>
      <Button variant="outline" class="max-xl:h-11" disabled={sending} onclick={edit}>Edit</Button>
      <Button class="max-xl:h-11" disabled={app.busy || !form.current()} busy={sending} onclick={apply}>Apply template</Button>
    </div>
  {:else if selected}
    <form class="grid min-w-0 gap-4" onsubmit={preview}>
      {#each selected.fields as input (input.key)}
        {@const id = 'manager-template-' + input.key}
        <Field {id} label={input.label} class="min-w-0">
          <Input {id} placeholder={input.hint} autocomplete="off" maxlength={256} required={input.required}
            disabled={loading} class="max-xl:h-11" bind:value={values[input.key]} />
        </Field>
      {/each}
      {#if error}<p role="alert" class="text-destructive">{error}</p>{/if}
      <div class="flex flex-wrap justify-end gap-2">
        <Button variant="ghost" class="max-xl:h-11" onclick={() => finish('Cancelled.')}>Cancel</Button>
        <Button type="submit" busy={loading} class="max-xl:h-11" disabled={app.busy || !form.current()
          || selected.fields.some(input => input.required && !values[input.key]?.trim())}>
          {#if !loading}<Eye aria-hidden="true" />{/if} Preview template
        </Button>
      </div>
    </form>
  {:else}
    <div class="grid gap-1">
      {#each choices as item (item.name)}
        <button type="button" aria-label={item.label} onclick={() => choose(item)}
          class="flex cursor-pointer items-center gap-3 rounded-xl px-3 py-3 text-left hover:bg-muted focus-visible:outline-ring">
          <PixelArt icon={item.icon} class="w-6 shrink-0 text-primary-ink" />
          <span class="min-w-0 flex-1">
            <span class="block text-base font-medium">{item.label}</span>
            <span class="mt-0.5 block text-muted-foreground">{item.description}</span>
          </span>
          <ChevronRight class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        </button>
      {/each}
    </div>
    <Button variant="ghost" class="justify-self-end max-xl:h-11" onclick={() => finish('Cancelled.')}>Cancel</Button>
  {/if}
  {#if !sending && !form.current()}
    <p role="status" class="text-muted-foreground">Finish pending work and save any one-time secrets first.</p>
  {/if}
</div>
