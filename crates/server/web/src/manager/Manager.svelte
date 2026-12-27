<script lang="ts">
  import {onDestroy, tick, untrack} from 'svelte';
  import {MediaQuery} from 'svelte/reactivity';
  import {MessageCircle, X, SquarePen, ChevronDown, Square} from '@lucide/svelte';
  import {app} from '../lib/app.svelte';
  import PixelArt from '../components/PixelArt.svelte';
  import Button from '../lib/ui/Button.svelte';
  import WorkspaceAvatar from '../components/WorkspaceAvatar.svelte';
  import Composer from './Composer.svelte';
  import ChangeForm from './Change.svelte';
  import Providers from './Providers.svelte';
  import SkillReview from './Skill.svelte';
  import {
    activeWorkspace, asksAboutModel, availableSkills, canPropose, chatSafe, Denied, localRequest, modelInfo,
    native, permitted, preview, providers, visit,
    type Change, type ChatPreferences, type ChatTurn, type Link, type Provider, type Read, type Skill, type Summary,
  } from './manager';

  const workspace = $derived(activeWorkspace(app));
  const allowed = $derived(permitted(app));
  const change = $derived(allowed.includes('create_workspace') ? 'create_workspace'
    : allowed.includes('create_shelf') ? 'create_shelf' : null);
  const docked = new MediaQuery('(min-width: 80rem)');
  const localModel = $derived(app.session?.manager_chat ? modelInfo(app.session.manager_chat_model, true, '').label : null);
  let preferences = $state<ChatPreferences & {shortcutsOnly: boolean; pin: boolean; enterSends: boolean}>({
    style: 'balanced', includeWorkspace: true, shortcutsOnly: false, pin: false, enterSends: true,
  });
  const localChat = $derived(Boolean(localModel) && !preferences.shortcutsOnly);
  let dialog: HTMLDialogElement;
  let launcher: HTMLButtonElement | null = $state(null);
  let field: HTMLTextAreaElement | undefined = $state();
  let transcript: HTMLDivElement | undefined = $state();
  let opened = $state(false);
  let turns = $state.raw<ChatTurn[]>([]);
  let history = $state.raw<ChatTurn[]>([]);
  let loadingIntro = $state(false);

  let question = $state('');
  const topics = $derived(preview(question));
  let message = $state('');
  let summary = $state.raw<Summary | null>(null);
  let retryRead = $state.raw<{kind: Read; after: string | null} | null>(null);
  let pending = $state.raw<ReturnType<typeof visit> | null>(null);
  const waiting = $derived(!!pending && !loadingIntro);
  let link = $state.raw<Link | null>(null);
  let pairing = $state('');
  let chatgpt = $state(false);
  const providerName = $derived(chatgpt ? 'ChatGPT' : link ? providers[link.provider] : '');
  const skills = $derived(pairing ? [] : availableSkills(app, link));
  let offered = $state<Skill>();
  let review = $state.raw<{link: Link; task: ReturnType<typeof visit>; suggested?: Skill} | null>(null);
  const model = $derived(modelInfo(app.session?.manager_chat_model, localChat, providerName));
  let form = $state<Change | null>(null);
  let suggested = $state('');
  let sending = $state(false);
  let expiry: ReturnType<typeof setTimeout> | undefined;
  let options = $state(false);

  function warnIfSending(event: BeforeUnloadEvent) {
    if (sending) {
      event.preventDefault();
      event.returnValue = '';
    }
  }

  function stop() {
    if (retryRead) message = '';
    retryRead = null;
    pending?.cancel();
    pending = null;
    loadingIntro = false;
    offered = undefined;
    review?.task.cancel();
    review = null;
  }

  function forget() {
    clearTimeout(expiry);
    pairing = '';
    link = null;
    chatgpt = false;
    options = false;
  }

  function reset() {
    stop();
    question = message = suggested = '';
    summary = form = null;
    turns = [];
    history = [];
    options = false;
    if (pairing) forget();
  }

  onDestroy(() => { reset(); forget(); });

  async function run(operation: (task: NonNullable<typeof pending>) => Promise<void>, external = false, intro = false) {
    stop();
    const task = visit(app);
    pending = task;
    loadingIntro = intro;
    message = '';
    try { await operation(task); }
    catch (error) {
      if (!task.current()) return;
      if (external) {
        forget();
        message = error instanceof Denied ? 'Provider sign-in failed or expired. Start a new connector to reconnect.'
          : 'Connection unconfirmed. Stop the connector in your terminal. Manager is local again.';
      } else message = 'Couldn’t verify this summary.';
    } finally {
      if (pending === task) {
        pending = null;
        loadingIntro = false;
        scrollToLatest();
      }
    }
  }

  function scrollToLatest() {
    void tick().then(() => {
      if (transcript) transcript.scrollTop = transcript.scrollHeight;
    });
  }

  function add(role: ChatTurn['role'], content: string) {
    turns = [...turns.slice(-23), {role, content}];
    scrollToLatest();
  }

  function read(kind: Read, after: string | null = null, intro = false) {
    if (!after) summary = null;
    void run(async task => {
      const result = await task.summary(kind, after).catch(error => {
        if (task.current()) retryRead = {kind, after};
        throw error;
      });
      if (task.current()) {
        summary = result;
        if (turns.length) add('assistant', [result.title, result.details, ...result.items ?? []].join('\n'));
      }
    }, false, intro);
  }

  function newChat() {
    reset();
    if (allowed.length) read(workspace ? 'overview' : 'workspaces', null, true);
    void tick().then(() => field?.focus({preventScroll: true}));
  }

  function toggle() {
    if (sending) return;
    if (dialog.open) { dialog.close(); return; }
    opened = true;
    if (docked.current) dialog.show();
    else dialog.showModal();
    newChat();
  }

  // On wide screens leave the page interactive. On small screens native modal
  // behavior provides a focus trap and keeps the underlying page out of reach.
  $effect(() => {
    const wide = docked.current;
    if (!opened || !dialog.open || dialog.matches(':modal') === !wide) return;
    const focused = document.activeElement;
    dialog.close();
    if (wide) dialog.show();
    else dialog.showModal();
    if (focused instanceof HTMLElement && dialog.contains(focused)) focused.focus({preventScroll: true});
  });

  function closed() {
    if (dialog.open) return; // A breakpoint change immediately reopened it.
    opened = false;
    reset();
    launcher?.focus({preventScroll: true});
  }

  function escape(event: KeyboardEvent) {
    if (!opened || sending || event.key !== 'Escape' || event.defaultPrevented) return;
    if (dialog.querySelector('[data-compose-menu]') || document.querySelector('dialog:modal:not(#manager-panel), [role=menu]:not([hidden])')) return;
    if (review || options) {
      event.preventDefault();
      if (review) cancelReview();
      else cancelPairing();
      return;
    }
    if (!docked.current) return;
    event.preventDefault();
    dialog.close();
  }

  // Keep the panel available as the user navigates inside the same scope.
  // Retire old reads, proposals and pairings at every view boundary.
  let lastView = '';
  $effect(() => {
    const view = JSON.stringify([app.generation, app.view]);
    if (lastView && lastView !== view) untrack(() => {
      stop();
      summary = null;
      forget();
      options = false;
      if (!sending) form = null;
      if (opened && !turns.length) read(workspace ? 'overview' : 'workspaces', null, true);
    });
    lastView = view;
  });

  function chooseProvider() {
    stop();
    options = true;
    void tick().then(() => transcript?.scrollTo({top: 0}));
  }

  function cancelPairing() {
    stop();
    forget();
    void tick().then(() => field?.focus());
  }

  function prepare(provider: Provider, planLogin = false) {
    const next = {provider, nonce: crypto.randomUUID()};
    void run(async task => {
      const code = await task.provider(next, 'prepare');
      if (!task.current()) return;
      link = next;
      chatgpt = planLogin;
      pairing = planLogin ? `chatgpt-${code}` : native(provider) ? `${provider}-${code}` : code;
      expiry = setTimeout(() => {
        stop();
        forget();
        if (!sending) { form = null; message = 'Connection expired. Manager is local again.'; }
      }, 15 * 60_000);
    }, true);
  }

  function connect() {
    const next = link;
    if (!next || !pairing) return;
    void run(async task => {
      await task.provider(next, 'connect');
      if (!task.current()) return;
      pairing = '';
      options = false;
      message = `${providerName} connected. Check the topics before sending.`;
      void tick().then(() => field?.focus());
    }, true);
  }

  function reviewSkill(suggested?: Skill) {
    if (!link || waiting || !skills.length) return;
    stop();
    review = {link, task: visit(app), suggested};
  }

  function cancelReview() {
    stop();
    finish('Cancelled.');
  }

  function confirmSkill(skill: Skill) {
    const intent = review;
    if (!intent || !intent.task.current() || intent.link !== link || !skills.includes(skill)) return;
    review = null;
    void run(async task => {
      const status = await task.skill(intent.link, skill);
      if (!task.current()) return;
      message = status === 'ran' ? 'CLI skill ran on the host. Only the status was returned.'
        : 'This read is not configured. Check --skills and the target in your terminal.';
    }, true);
    void tick().then(() => field?.focus());
  }

  function disconnect() {
    const previous = link;
    forget();
    stop();
    if (previous) void run(async task => {
      await task.provider(previous, 'disconnect');
      if (task.current()) message = 'Disconnected. Manager is local again.';
    }, true);
  }

  async function show(plan: string, words: string[]) {
    offered = undefined;
    if (plan === 'overview' || plan === 'workspaces' || plan === 'invitations') {
      read(plan);
    } else if (plan === 'grants') {
      add('assistant', 'Open Clients & access and choose Clients to review grants for this workspace.');
    } else if (plan === 'guidance') {
      add('assistant', workspace ? 'Open Guidance to review workspace instructions.'
        : 'Open Global guidance to review instance instructions.');
    } else if (plan === 'shelves') {
      add('assistant', 'Open Context and choose Shelves to browse the books on each shelf.');
    } else if (plan === 'create_workspace' || plan === 'create_shelf') {
      if (!canPropose(app, plan)) {
        message = 'Finish pending work and save any one-time secrets first.';
        return;
      }
      suggested = words.includes('design') && words.includes('reviews') ? 'Design reviews' : '';
      form = plan;
      await tick();
      dialog.querySelector<HTMLInputElement>('#manager-name')?.focus();
    } else message = 'I can’t do that here. Choose one of the available tasks.';
    offered = skills.find(skill => skill === plan);
  }

  function ask(event: SubmitEvent) {
    event.preventDefault();
    const text = question.trim();
    if (waiting || pairing || !text) return;
    const words = topics, connected = link;
    if (!chatSafe(text) && (!connected || !words.length)) {
      message = 'Remove links, keys and private codes before sending.';
      scrollToLatest();
      return;
    }
    // Paired providers get only topic names, even if the question contains a link.
    const visible = connected ? words.join(', ') : text;
    if (chatSafe(text) && asksAboutModel(text)) {
      stop();
      question = message = '';
      summary = null;
      add('user', text);
      add('assistant', model.description);
      field?.focus();
      return;
    }
    if (connected && !visible) {
      message = 'No topics to share. Try “open invitations” or disconnect to ask locally.';
      scrollToLatest();
      return;
    }
    stop();
    summary = null;
    question = message = '';
    field?.focus();
    add('user', visible);
    if (connected) {
      void run(async task => {
        const plan = await task.provider(connected, 'plan', text);
        if (task.current()) await show(plan, words);
      }, true);
      return;
    }

    const plan = localChat && !preferences.includeWorkspace ? 'chat' : localRequest(text, allowed, localChat);
    if (plan !== 'chat' && plan !== 'unknown') {
      void show(plan, words);
      return;
    }
    if (plan === 'unknown') {
      add('assistant', workspace
        ? 'I can check workspace activity, client counts and access. Try “How many entries are there?”'
        : 'I can check active and archived workspaces. Try “List workspaces”.');
      return;
    }
    void run(async task => {
      try {
        const answer = await task.chat(text, history, preferences);
        if (!task.current()) return;
        if (preferences.includeWorkspace) history = [...history.slice(-4), {role: 'user', content: text}, {role: 'assistant', content: answer}];
        add('assistant', answer);
      } catch {
        if (task.current()) add('assistant', 'The local model couldn’t answer. Try another question or use the shortcuts below.');
      }
    });
  }

  function changeMode(shortcutsOnly: boolean) {
    if (waiting || (!link && shortcutsOnly === preferences.shortcutsOnly)) return;
    if (link) disconnect();
    else stop();
    preferences.shortcutsOnly = shortcutsOnly;
    history = [];
    options = false;
  }

  function setContext(include: boolean) {
    if (waiting) return;
    stop();
    preferences.includeWorkspace = include;
    history = [];
  }

  function finish(result: string) {
    form = null;
    message = result;
    scrollToLatest();
    void tick().then(() => field?.focus());
  }
</script>

<svelte:window onbeforeunload={warnIfSending} onkeydown={escape} />

{#snippet shortcuts(close: () => void)}
  {@const chip = 'min-h-11 xl:min-h-9 cursor-pointer rounded-full bg-muted px-3 text-[13px] font-medium hover:bg-foreground/10 focus-visible:outline-ring disabled:cursor-default disabled:opacity-50'}
  <button type="button" class={chip} disabled={waiting}
    onclick={() => { close(); read(workspace ? 'overview' : 'workspaces'); }}>Summary</button>
  {#if allowed.includes('invitations')}
    <button type="button" class={chip} disabled={waiting}
      onclick={() => { close(); read('invitations'); }}>Open invitations</button>
  {/if}
  {#if change}
    <button type="button" class={chip} disabled={waiting}
      onclick={() => { close(); if (change) void show(change, []); }}>
      {change === 'create_workspace' ? 'New workspace' : 'New shelf'}
    </button>
  {/if}
  {#if skills.length}
    <button type="button" class={chip} disabled={waiting}
      onclick={() => { close(); reviewSkill(offered); }}>Run CLI skill</button>
  {/if}
{/snippet}

<Button bind:ref={launcher} variant="ghost" size="icon-sm" aria-label={opened ? 'Hide Manager' : 'Open Manager'}
  title={opened ? 'Hide Manager' : 'Manager'} aria-haspopup="dialog" aria-expanded={opened} aria-controls="manager-panel"
  class={opened ? 'bg-accent text-foreground' : 'text-muted-foreground'} disabled={!allowed.length || sending} onclick={toggle}>
  <MessageCircle aria-hidden="true" />
</Button>

<dialog bind:this={dialog} id="manager-panel" aria-labelledby="manager-title" onclose={closed}
  oncancel={event => { if (sending) event.preventDefault(); }}
  class="manager-drawer fixed inset-y-0 right-0 left-auto m-0 h-dvh max-h-dvh w-full max-w-[var(--manager-width)] overflow-hidden border-l bg-background p-0 text-sm text-foreground backdrop:bg-black/35">
  <div class="flex h-full min-h-0 flex-col [overflow-wrap:anywhere]">
    <div class="flex h-14 shrink-0 items-center justify-between gap-2 px-4 sm:px-5">
      <h2 id="manager-title" class="section-heading flex items-center gap-2">
        <PixelArt icon="squid" class="w-5 text-primary-ink" />Manager
      </h2>
      <div class="flex gap-1 text-muted-foreground">
        {#if turns.length}
          <Button variant="ghost" size="icon-sm" aria-label="New conversation" title="New conversation" disabled={sending} onclick={newChat}>
            <SquarePen aria-hidden="true" />
          </Button>
        {/if}
        <Button variant="ghost" size="icon-sm" aria-label="Close Manager" title="Close Manager" disabled={sending} onclick={() => dialog.close()}><X /></Button>
      </div>
    </div>

    <div bind:this={transcript} class="min-h-0 flex-1 space-y-6 overflow-y-auto overscroll-contain px-4 py-4 sm:px-5 md:py-6">
      <details class="group text-xs text-muted-foreground">
        <summary class="flex cursor-pointer list-none items-center gap-2.5 rounded-md outline-none focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
          {#if workspace}<WorkspaceAvatar id={workspace.id} class="size-7 shrink-0" />{/if}
          <span class="flex min-w-0 flex-1 flex-wrap items-center justify-between gap-1">
            <bdi class="truncate text-sm font-semibold text-foreground">{workspace?.name ?? 'All workspaces'}</bdi>
            <span>{workspace?.archived ? 'Archived' : change === 'create_workspace' ? 'Read and create workspaces' : change ? 'Read and create shelves' : 'Read only'}</span>
          </span>
          <ChevronDown class="size-4 transition-transform group-open:rotate-180" aria-hidden="true" />
        </summary>
        <p class="mt-3">Instance <code class="select-all">{app.session?.instance_id}</code></p>
        {#if workspace}<p class="mt-1">Workspace <code class="select-all">{workspace.id}</code></p>{/if}
      </details>
      {#if form}
        <ChangeForm kind={form} {suggested} bind:sending {finish} />
      {:else if review}
        <SkillReview {skills} suggested={review.suggested} confirm={confirmSkill} cancel={cancelReview} />
      {:else}
        {#if !turns.length && summary}
          <section aria-live="polite" class="grid gap-1.5 rounded-xl bg-muted/60 p-4">
            <h3 class="font-semibold">{summary.title}</h3>
            <p class="tabular-nums">{summary.details}</p>
            {#if summary.items?.length}
              <ul class="space-y-1 text-[13px] text-muted-foreground">
                {#each summary.items as item}<li>{item}</li>{/each}
              </ul>
            {/if}
          </section>
        {/if}
        {#if options}
          <Providers provider={link?.provider} {pairing} {chatgpt} busy={!!pending} {prepare} {connect} cancel={cancelPairing} />
        {/if}
        <div hidden={options} role="log" aria-label="Conversation" aria-live="polite" class="space-y-5 empty:hidden">
          {#each turns as turn}
            {#if turn.role === 'user'}
              <p class="ml-auto w-fit max-w-[88%] rounded-2xl rounded-br-sm bg-muted px-3.5 py-2.5 leading-relaxed whitespace-pre-wrap"><span class="sr-only">You: </span>{turn.content}</p>
            {:else}
              <div class="flex items-start gap-3">
                <PixelArt icon="squid" class="mt-1 w-4 shrink-0 text-primary-ink" />
                <p class="min-w-0 leading-relaxed whitespace-pre-wrap"><span class="sr-only">Manager: </span>{turn.content}</p>
              </div>
            {/if}
          {/each}
        </div>
        {#if !options && summary?.next && !retryRead}
          <Button size="sm" variant="outline" disabled={waiting} onclick={() => { read('invitations', summary?.next); field?.focus(); }}>Next page</Button>
        {/if}
        {#if offered && !pending}
          <Button variant="outline" class="max-xl:min-h-11" onclick={() => reviewSkill(offered)}>Review {offered} skill</Button>
        {/if}
        <div role="status" class="text-[13px] empty:hidden">{message}</div>
        {#if retryRead && !pending}
          {@const retry = retryRead}
          <Button size="sm" variant="outline" onclick={() => { read(retry.kind, retry.after); field?.focus(); }}>Retry summary</Button>
        {/if}
        {#if pending}
          <div role="status" class="flex items-center justify-between gap-2 text-muted-foreground">
            <span>{loadingIntro ? 'Checking workspace…' : 'Working…'}</span>
            {#if !options}
              <Button size="sm" variant="ghost" onclick={() => { stop(); message = 'Cancelled.'; field?.focus(); }}>
                <Square class="size-3" aria-hidden="true" /> Cancel
              </Button>
            {/if}
          </div>
        {/if}
      {/if}
    </div>

    {#if !form && !review && !options}
      <div class={['grid max-h-[75dvh] shrink-0 gap-3 overflow-y-auto overscroll-contain px-4 pt-2 pb-[max(1rem,env(safe-area-inset-bottom))] sm:px-5',
        app.session?.manager !== 'connector' && '[@media(min-height:48rem)]:max-h-none [@media(min-height:48rem)]:overflow-visible']}>
        <Composer bind:field bind:question bind:preferences {localModel} selectedModel={model.label}
          provider={providerName} {topics} {waiting} empty={!turns.length} connectors={app.session?.manager === 'connector'}
          {shortcuts} onsend={ask} onmode={changeMode} oncontext={setContext} onconnect={chooseProvider} />
        {#if link}
          <div class="flex items-center justify-between gap-2 text-[13px]">
            {#if chatgpt}
              <span>Using ChatGPT plan <a class="ml-2 underline" href="https://chatgpt.com/settings/usage" target="_blank" rel="noreferrer noopener">Manage usage</a></span>
            {:else}
              <span>{providerName}{native(link.provider) ? '' : ' API key'}</span>
            {/if}
            <Button size="sm" variant="ghost" disabled={!!pending} onclick={disconnect}>Disconnect</Button>
          </div>
        {:else if app.session?.manager === 'connector'}
          <Button size="sm" variant="ghost" class="-ml-2 justify-self-start text-muted-foreground" onclick={chooseProvider}>Connect a provider</Button>
        {/if}
      </div>
    {/if}
  </div>
</dialog>
