<script lang="ts">
  import {tick, type Snippet} from 'svelte';
  import {ArrowUp, Check, ChevronDown, LockKeyhole, Plus, X} from '@lucide/svelte';
  import {efforts, type ManagerPreferences} from './manager';
  import ChatGPT from './ChatGPT.svelte';

  let {field = $bindable(), question = $bindable(''), preferences = $bindable(),
    localModel, selectedModel, provider, topics, modelQuestion, taskIntent, templateIntent, waiting, empty, compact, chatgpt, workspace,
    shortcuts, onsend, onmode}: {
    compact: boolean; chatgpt: boolean; workspace: boolean;
    field: HTMLTextAreaElement | undefined;
    question: string;
    preferences: ManagerPreferences;
    localModel: string | null; selectedModel: string; provider: string;
    topics: string[]; modelQuestion: boolean; taskIntent: boolean; templateIntent: boolean; waiting: boolean; empty: boolean;
    shortcuts: Snippet<[() => void]>; onsend: (event: SubmitEvent) => void;
    onmode: (shortcuts: boolean) => void;
  } = $props();

  type Panel = 'model' | 'actions';
  let panel = $state<Panel | null>(null);
  let root: HTMLFormElement;
  let composerHeight = $state(0);
  let menuHeight = $state(0);
  let opener: HTMLButtonElement | null = null;
  let popover: HTMLDivElement | undefined = $state();
  const pinned = $derived(!compact && !empty && preferences.pin);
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
<form bind:this={root} bind:offsetHeight={composerHeight} class="grid min-w-0 gap-2" onsubmit={event => { close(); onsend(event); }}
  onfocusout={leave}>
  {#if pinned}
    <div class="flex flex-wrap gap-1.5">{@render shortcuts(() => close())}</div>
  {/if}
  {#if panel}
    <div bind:this={popover} bind:offsetHeight={menuHeight}
      style:bottom={'clamp(0.75rem, calc(' + composerHeight + 'px + max(1.5rem, env(safe-area-inset-bottom))), calc(100dvh - ' + menuHeight + 'px - 1rem))'}
      data-compose-menu id="manager-options" role="group"
      aria-label={panel === 'actions' ? 'Shortcuts' : provider ? 'Reasoning effort' : 'Chat mode'}
      class="absolute z-10 overflow-auto overscroll-contain rounded-2xl border bg-popover p-2 text-popover-foreground shadow-lg">
      <div class="flex items-center justify-between gap-2 pl-2">
        <h3 class="text-sm font-semibold">{panel === 'actions' ? 'Shortcuts' : provider ? 'Reasoning effort' : 'Chat mode'}</h3>
        <button type="button" class={control} aria-label="Close options" onclick={() => close(true)}><X class="size-4" /></button>
      </div>
      {#if panel === 'actions'}
        <div class="grid gap-1">{@render shortcuts(() => close(true))}</div>
      {:else if provider}
        <fieldset class="p-1">
          <legend class="sr-only">Reasoning effort</legend>
          <div class="grid grid-cols-3 gap-1 rounded-xl bg-muted p-1">
            {#each efforts as effort}
              <label class="min-w-0 cursor-pointer">
                <input type="radio" name="effort" class="peer sr-only" value={effort} bind:group={preferences.effort} />
                <span class="flex min-h-11 items-center justify-center rounded-lg text-sm text-muted-foreground capitalize peer-checked:bg-background peer-checked:font-medium peer-checked:text-foreground peer-checked:shadow-xs peer-focus-visible:ring-2 peer-focus-visible:ring-ring xl:min-h-9">{effort}</span>
              </label>
            {/each}
          </div>
        </fieldset>
      {:else}
        {#if localModel}
          <button type="button" class={option} disabled={waiting} aria-pressed={!!activeChat} onclick={() => choose(false)}>
            <span>{localModel}</span>
            {#if activeChat}<Check class="size-4 shrink-0 text-primary-ink" />{/if}
          </button>
        {/if}
        <button type="button" class={option} disabled={waiting} aria-pressed={!activeChat} onclick={() => choose(true)}>
          Shortcuts only
          {#if !activeChat}<Check class="size-4 shrink-0 text-primary-ink" />{/if}
        </button>
      {/if}
    </div>
  {/if}
  <div class="composer min-w-0 rounded-[20px] border bg-muted/40 p-2 focus-within:border-foreground/35">
    <label for="manager-question" class="sr-only">How can I help?</label>
    <textarea id="manager-question" bind:this={field} bind:value={question} onkeydown={keydown}
      onfocus={() => close()} rows="2" autocomplete="off" spellcheck="false" maxlength={2000} required
      class="block max-h-[min(9rem,24dvh)] min-h-12 w-full resize-none bg-transparent px-2 pt-1.5 pb-2 text-base leading-6 outline-none [field-sizing:content] placeholder:text-muted-foreground focus-visible:outline-none xl:text-[15px]"
      aria-describedby={provider && question.trim() ? 'manager-topics' : undefined}
      placeholder={provider ? 'Describe a task…' : activeChat ? preferences.includeWorkspace ? 'Ask Manager…' : 'Ask without workspace context…' : workspace ? 'Ask about this workspace…' : 'Ask about your workspaces…'}></textarea>
    {#if provider && question.trim()}
      <p class="mx-2 mb-2 text-[13px] leading-5 text-muted-foreground" id="manager-topics">
        {#if templateIntent}
          Preview template in CCP
        {:else if taskIntent}
          Review the full brief before sharing
        {:else if modelQuestion}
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
      {#if provider || localModel}
        <button type="button" aria-label={'Chat mode: ' + selectedModel + (provider ? ', ' + preferences.effort + ' reasoning' : '')}
          title={provider ? 'Reasoning effort' : 'Choose chat mode'}
          class="flex min-h-11 min-w-11 cursor-pointer items-center gap-1.5 rounded-xl px-2 text-[13px] font-medium hover:bg-foreground/5 xl:min-h-9"
          aria-expanded={panel === 'model'} onclick={event => toggle('model', event.currentTarget)}>
          {#if chatgpt}<span class="text-black dark:text-white"><ChatGPT /></span>
          {:else if activeChat}<LockKeyhole class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />{/if}
          <span class="truncate">{selectedModel}</span>
          {#if provider}<span class="text-muted-foreground capitalize">{preferences.effort}</span>{/if}
          <ChevronDown class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
        </button>
      {:else}
        <span class="truncate px-2 text-[13px] text-muted-foreground">{selectedModel}</span>
      {/if}
      <button type="submit" class="ml-auto grid size-11 shrink-0 cursor-pointer place-items-center rounded-full bg-primary text-primary-foreground transition-opacity hover:opacity-90 disabled:cursor-default disabled:opacity-35 xl:size-9"
        title={preferences.enterSends ? 'Send' : 'Send with Ctrl or ⌘ + Enter'}
        aria-label={templateIntent ? 'Review template' : taskIntent ? 'Review task' : provider && !modelQuestion ? 'Send previewed topics' : 'Ask locally'} disabled={waiting || !question.trim()}>
        <ArrowUp class="size-[18px]" />
      </button>
    </div>
  </div>
</form>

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
    max-width: 20rem;
    max-height: min(22rem, calc(100dvh - 2rem - env(safe-area-inset-bottom)));
  }
</style>
