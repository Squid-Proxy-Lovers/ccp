<script lang="ts">
  import {tick, type Snippet} from 'svelte';
  import {ArrowUp, Check, ChevronDown, LockKeyhole, Plus, SlidersHorizontal, X} from '@lucide/svelte';
  import type {ChatPreferences, ReplyStyle} from './manager';

  let {field = $bindable(), question = $bindable(''), preferences = $bindable(),
    localModel, selectedModel, provider, topics, modelQuestion, waiting, empty, connectors, compact, connection, workspace,
    shortcuts, onsend, onmode, oncontext, onconnect}: {
    compact: boolean; connection: Snippet; workspace: boolean;
    field: HTMLTextAreaElement | undefined;
    question: string;
    preferences: ChatPreferences & {enterSends: boolean; pin: boolean; shortcutsOnly: boolean};
    localModel: string | null; selectedModel: string; provider: string;
    topics: string[]; modelQuestion: boolean; waiting: boolean; empty: boolean; connectors: boolean;
    shortcuts: Snippet<[() => void]>; onsend: (event: SubmitEvent) => void;
    onmode: (shortcuts: boolean) => void; oncontext: (include: boolean) => void;
    onconnect: () => void;
  } = $props();

  type Panel = 'settings' | 'model' | 'actions';
  let panel = $state<Panel | null>(null);
  let root: HTMLFormElement;
  let opener: HTMLButtonElement | null = null;
  let popover: HTMLDivElement | undefined = $state();
  const pinned = $derived(!compact && !empty && preferences.pin);
  const styles: {id: ReplyStyle; label: string}[] = [
    {id: 'concise', label: 'Concise'}, {id: 'balanced', label: 'Balanced'}, {id: 'detailed', label: 'Detailed'},
  ];
  const activeChat = $derived(localModel && !provider && !preferences.shortcutsOnly);
  const control = 'grid size-11 shrink-0 cursor-pointer place-items-center rounded-full text-muted-foreground outline-none hover:bg-foreground/5 hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-expanded:bg-foreground/10 aria-expanded:text-foreground xl:size-9';
  const option = 'flex min-h-11 w-full cursor-pointer items-center justify-between gap-3 rounded-lg px-2 py-1.5 text-left text-sm hover:bg-muted focus-visible:outline-ring disabled:cursor-not-allowed disabled:opacity-50';

  function close(restore = false) {
    panel = null;
    if (restore) opener?.focus();
  }
  async function toggle(next: Panel, trigger: HTMLButtonElement) {
    if (next === panel) { close(true); return; }
    opener = trigger;
    panel = next;
    await tick();
    const first = popover?.querySelector<HTMLElement>('input:checked, button:enabled[aria-pressed=true]')
      ?? popover?.querySelector<HTMLElement>('button:enabled:not([aria-label="Close options"])');
    (first ?? popover?.querySelector('button'))?.focus({preventScroll:true});
  }
  function outside(event: PointerEvent) {
    if (panel && !root.contains(event.target as Node)) close();
  }
  function leave(event: FocusEvent) {
    // A breakpoint change closes and immediately reopens the dialog, briefly
    // returning focus to the launcher before restoring the active option.
    const dialog = root.closest('dialog');
    const next = event.relatedTarget;
    if (panel && dialog?.open && next instanceof Node && next !== dialog && !root.contains(next)) close();
  }
  function dismiss(event: KeyboardEvent) {
    if (event.key === 'Escape' && panel) {
      event.preventDefault();
      close(true);
    }
  }
  function keydown(event: KeyboardEvent & {currentTarget: HTMLTextAreaElement}) {
    if (event.key !== 'Enter' || event.isComposing || event.shiftKey) return;
    if (!preferences.enterSends && !(event.ctrlKey || event.metaKey)) return;
    event.preventDefault();
    event.currentTarget.form?.requestSubmit();
  }
  function choose(shortcutsOnly: boolean) {
    close();
    onmode(shortcutsOnly);
    field?.focus();
  }
</script>

<svelte:window onpointerdown={outside} onkeydown={dismiss} />
<form bind:this={root} class="grid min-w-0 gap-2" onsubmit={event => { close(); onsend(event); }}
  onfocusout={leave}>
  {#if pinned}
    <div class="flex flex-wrap gap-1.5">{@render shortcuts(() => close())}</div>
  {/if}
  {#if panel}
    <div bind:this={popover} data-compose-menu id="manager-options" role="group"
      aria-label={panel === 'model' ? 'Chat mode' : panel === 'actions' ? 'Shortcuts' : 'Composer settings'}
      class="absolute z-10 overflow-auto overscroll-contain rounded-2xl border bg-popover p-2 text-popover-foreground shadow-lg">
      <div class="flex items-center justify-between gap-2 pl-2">
        <h3 class="text-sm font-semibold">{panel === 'model' ? 'Chat mode' : panel === 'actions' ? 'Shortcuts' : 'Composer settings'}</h3>
        <button type="button" class={control} aria-label="Close options" onclick={() => close(true)}><X class="size-4" /></button>
      </div>
      {#if panel === 'actions'}
        <div class="grid gap-1">{@render shortcuts(() => close(true))}</div>
      {:else if panel === 'model'}
        {#if localModel}
          <button type="button" class={option} disabled={waiting} aria-pressed={!!activeChat} onclick={() => choose(false)}>
            <span><strong class="font-medium">{localModel}</strong><span class="block text-xs text-muted-foreground">Local AI on this server</span></span>
            {#if activeChat}<Check class="size-4 shrink-0 text-primary-ink" />{/if}
          </button>
        {/if}
        <button type="button" class={option} disabled={waiting} aria-pressed={!provider && !activeChat} onclick={() => choose(true)}>
          <span><strong class="font-medium">Shortcuts only</strong><span class="block text-xs text-muted-foreground">Use CCP directly without a model</span></span>
          {#if !provider && !activeChat}<Check class="size-4 shrink-0 text-primary-ink" />{/if}
        </button>
        {#if provider}
          <p class="px-2 py-2 text-xs text-muted-foreground">{provider} routes tasks using {selectedModel}. Only the listed topics and a fixed task list are shared. Switching modes disconnects it.</p>
          {#if compact}{@render connection()}{/if}
        {:else if connectors}
          <button type="button" class={option} onclick={() => { close(); onconnect(); }}>Connect a provider</button>
        {:else}
          <p class="px-2 py-2 text-xs leading-5 text-muted-foreground">Cloud providers are off on this server.</p>
        {/if}
      {:else}
        {#if activeChat}
          <fieldset class="px-2 pb-3">
            <legend class="mb-2 text-sm">Reply length</legend>
            <div class="grid grid-cols-3 gap-0.5 rounded-xl bg-muted p-1">
              {#each styles as style}
                <label class="min-w-0 cursor-pointer">
                  <input type="radio" name="reply-length" class="peer sr-only" value={style.id} bind:group={preferences.style} />
                  <span class="flex min-h-11 xl:min-h-9 items-center justify-center rounded-lg text-[13px] text-muted-foreground peer-checked:bg-background peer-checked:font-medium peer-checked:text-foreground peer-checked:shadow-xs peer-focus-visible:ring-2 peer-focus-visible:ring-ring">{style.label}</span>
                </label>
              {/each}
            </div>
          </fieldset>
          <button type="button" role="switch" aria-label="Workspace context" aria-checked={preferences.includeWorkspace}
            class={option} disabled={waiting} onclick={() => oncontext(!preferences.includeWorkspace)}>
            <span>Workspace context<span class="block text-xs leading-4 text-muted-foreground">Include counts, access and recent messages</span></span>
            {@render switchTrack(preferences.includeWorkspace)}
          </button>
        {/if}
        <button type="button" role="switch" aria-checked={preferences.pin} class={option}
          onclick={() => preferences.pin = !preferences.pin}>
          Keep shortcuts visible {@render switchTrack(preferences.pin)}
        </button>
        <button type="button" role="switch" aria-checked={preferences.enterSends} class={option}
          onclick={() => preferences.enterSends = !preferences.enterSends}>
          Enter to send {@render switchTrack(preferences.enterSends)}
        </button>
        <p class="px-2 py-2 text-xs leading-5 text-muted-foreground">Closing Manager clears this conversation.</p>
      {/if}
    </div>
  {/if}
  <div class="composer min-w-0 rounded-[20px] border bg-muted/40 p-2 focus-within:border-foreground/35">
    <label for="manager-question" class="sr-only">How can I help?</label>
    <textarea id="manager-question" bind:this={field} bind:value={question} onkeydown={keydown}
      onfocus={() => close()} rows="2" autocomplete="off" spellcheck="false" maxlength={2000} required
      class="block max-h-[min(9rem,24dvh)] min-h-12 w-full resize-none bg-transparent px-2 pt-1.5 pb-2 text-base leading-6 outline-none [field-sizing:content] placeholder:text-muted-foreground focus-visible:outline-none xl:text-[15px]"
      aria-describedby={provider && question.trim() ? 'manager-topics' : undefined}
      placeholder={provider ? 'Describe a task…' : activeChat ? 'Ask Manager…' : workspace ? 'Ask about this workspace…' : 'Ask about your workspaces…'}></textarea>
    {#if provider && question.trim()}
      <p class="mx-2 mb-2 text-[13px] leading-5 text-muted-foreground" id="manager-topics">
        {#if modelQuestion}
          Answered locally
        {:else if topics.length}
          Topics for {provider}
          <strong class="ml-1 font-medium text-foreground">{topics.join(', ')}</strong>
        {:else}
          No topics selected
        {/if}
      </p>
    {/if}
    <div class="flex min-w-0 items-center gap-0.5">
      {#if !empty && !pinned}
        <button type="button" aria-label="Shortcuts" title="Shortcuts" class={control} aria-expanded={panel === 'actions'}
          onclick={event => toggle('actions', event.currentTarget)}><Plus class="size-[18px]" /></button>
      {/if}
      <button type="button" aria-label={'Chat mode: ' + selectedModel} title={selectedModel}
        class="flex min-h-11 min-w-11 cursor-pointer items-center gap-1 rounded-lg px-1.5 text-[13px] font-medium hover:bg-foreground/5 xl:min-h-9"
        aria-expanded={panel === 'model'} onclick={event => toggle('model', event.currentTarget)}>
        {#if activeChat}<LockKeyhole class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />{/if}
        <span class="truncate">{selectedModel}</span><ChevronDown class="size-3.5 shrink-0 text-muted-foreground" />
      </button>
      <button type="button" aria-label="Composer settings" title="Composer settings" class={control+' ml-auto'}
        aria-expanded={panel === 'settings'} onclick={event => toggle('settings', event.currentTarget)}>
        <SlidersHorizontal class="size-4" />
      </button>
      <button type="submit" class="ml-1 grid size-11 shrink-0 cursor-pointer place-items-center rounded-full bg-primary text-primary-foreground transition-opacity hover:opacity-90 disabled:cursor-default disabled:opacity-35 xl:size-9"
        aria-label={provider && !modelQuestion ? 'Send previewed topics' : 'Ask locally'} disabled={waiting || !question.trim()}>
        <ArrowUp class="size-[18px]" />
      </button>
    </div>
  </div>
  {#if (activeChat && !preferences.includeWorkspace) || !preferences.enterSends}
    <p class="flex justify-between px-2 text-xs text-muted-foreground">
      <span>{activeChat && !preferences.includeWorkspace ? 'Context off' : ''}</span>
      {#if !preferences.enterSends}<span>Ctrl / ⌘ + Enter sends</span>{/if}
    </p>
  {/if}
</form>

{#snippet switchTrack(on: boolean)}
  <span aria-hidden="true" class={['flex h-5 w-9 shrink-0 rounded-full p-0.5', on ? 'bg-primary' : 'bg-foreground/25']}>
    <span class={['size-4 rounded-full transition-transform', on ? 'translate-x-4 bg-primary-foreground' : 'bg-background']}></span>
  </span>
{/snippet}

<style>
  @media (max-height: 32rem) {
    /* Keep the send row reachable when the keyboard shortens the viewport. */
    .composer textarea { min-height: 2.5rem; max-height: 2.5rem; }
    #manager-topics { max-height: 2.5rem; overflow-y: auto; }
  }
  /* Anchor to the drawer when a tall draft or a scrolling connector
     section can push the space above the composer outside the viewport. */
  [data-compose-menu] {
    inset-inline: 1rem;
    bottom: max(1rem, env(safe-area-inset-bottom));
    max-height: min(22rem, calc(100dvh - 2rem - env(safe-area-inset-bottom)));
  }
  @media (min-height: 32rem) {
    [data-compose-menu] { bottom: 7rem; }
  }
</style>
