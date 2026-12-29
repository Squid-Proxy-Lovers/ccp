<script lang="ts">
  import {onDestroy, tick, untrack} from 'svelte';
  import {MediaQuery} from 'svelte/reactivity';
  import {MessageCircle, X, SquarePen, ChevronDown, Square, ArrowDown, ArrowUpRight, Layers, LoaderCircle} from '@lucide/svelte';
  import {app} from '../lib/app.svelte';
  import PixelArt from '../components/PixelArt.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Popover from '../lib/ui/Popover.svelte';
  import Dialog from '../lib/ui/Dialog.svelte';
  import {beginLogin, LoginError} from './browserLogin';
  import WorkspaceAvatar from '../components/WorkspaceAvatar.svelte';
  import ManagerSettings from './ManagerSettings.svelte';
  import ChatGPT from './ChatGPT.svelte';
  import ToolResult from './ToolResult.svelte';
  import Markdown from '../views/guidance/Markdown.svelte';
  import Composer from './Composer.svelte';
  import ChangeForm from './Change.svelte';
  import Providers from './Providers.svelte';
  import SkillReview from './Skill.svelte';
  import {
    activeWorkspace, asksAboutModel, availableSkills, canPropose, canSignIn, chatSafe, Denied, localRequest, modelInfo,
    native, permitted, preview, providers, visit,
    type Change, type ManagerPreferences, type ChatTurn, type Link, type Provider, type Read, type Skill, type Summary,
  } from './manager';

  const workspace = $derived(activeWorkspace(app));
  const allowed = $derived(permitted(app));
  const change = $derived(allowed.includes('create_workspace') ? 'create_workspace'
    : allowed.includes('create_shelf') ? 'create_shelf' : null);
  const compact = new MediaQuery('(max-height: 32rem)');
  const docked = new MediaQuery('(min-width: 80rem)');
  const localModel = $derived(app.session?.manager_chat ? modelInfo(app.session.manager_chat_model, true, '').label : null);
  let preferences = $state<ManagerPreferences>({
    style: 'balanced', effort: 'medium', includeWorkspace: true, shortcutsOnly: false, pin: false, enterSends: true,
  });
  const localChat = $derived(Boolean(localModel) && !preferences.shortcutsOnly);
  let dialog: HTMLDialogElement;
  let launcher: HTMLButtonElement | null = $state(null);
  let field: HTMLTextAreaElement | undefined = $state();
  let transcript: HTMLDivElement | undefined = $state();
  let opened = $state(false);
  // Only the local chat history goes to the model. Summaries stay in the view.
  type TopicTurn = {role: 'user'; topics: string[]; provider: string; action?: string};
  const actionLabels: Partial<Record<string, string>> = {
    workspaces: 'List workspaces', overview: 'Show workspace overview', invitations: 'Check open invitations',
    create_workspace: 'New workspace', create_shelf: 'New shelf', grants: 'Check client access',
    guidance: 'Find guidance', shelves: 'Find shelves',
  };
  type Turn = ChatTurn | TopicTurn | {role: 'assistant'; summary: Summary};
  let turns = $state.raw<Turn[]>([]);
  let latestBelow = $state(false);
  const connectors = $derived(app.session?.manager === 'connector');
  const scope = $derived(workspace?.name ?? 'All workspaces');
  let history = $state.raw<ChatTurn[]>([]);
  let loadingIntro = $state(false);
  let reading = $state<Read>();

  let question = $state('');
  const topics = $derived(preview(question));
  const modelQuestion = $derived(chatSafe(question.trim()) && asksAboutModel(question));
  let message = $state('');
  let summary = $state.raw<Summary | null>(null);
  let retryRead = $state.raw<{kind: Read; after: string | null} | null>(null);
  let pending = $state.raw<ReturnType<typeof visit> | null>(null);
  const waiting = $derived(!!pending && !loadingIntro);
  let link = $state.raw<Link | null>(null);
  let pairing = $state('');
  const browserLogin = $derived(canSignIn(app));
  let closeLogin = $state<(() => void) | null>(null);
  let welcome = $state(false);
  let reconnect = $state(false);
  const providerName = $derived(link ? providers[link.provider] : '');
  const skills = $derived(pairing ? [] : availableSkills(app, link));
  let offered = $state<Skill>();
  let review = $state.raw<{link: Link; task: ReturnType<typeof visit>; suggested?: Skill} | null>(null);
  const model = $derived(modelInfo(app.session?.manager_chat_model, localChat, providerName, preferences.effort));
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
    closeLogin?.();
    closeLogin = null;
    pending = null;
    reading = undefined;
    loadingIntro = false;
    offered = undefined;
    review?.task.cancel();
    review = null;
  }

  function forget() {
    clearTimeout(expiry);
    pairing = '';
    // A provider draft may contain text the user expected to send only as topics.
    if (link) question = '';
    link = null;
    welcome = false;
    options = false;
  }

  function reset() {
    stop();
    question = message = suggested = '';
    reconnect = false;
    summary = form = null;
    turns = [];
    latestBelow = false;
    history = [];
    options = false;
    if (pairing) forget();
  }

  onDestroy(() => { reset(); forget(); });

  async function run(operation: (task: NonNullable<typeof pending>) => Promise<void>, provider?: Provider, intro = false) {
    stop();
    const task = visit(app);
    pending = task;
    loadingIntro = intro;
    message = '';
    reconnect = false;
    try { await operation(task); }
    catch (error) {
      if (!task.current()) return;
      if (provider === 'chatgpt') {
        forget();
        reconnect = true;
        message = error instanceof LoginError ? error.message : 'ChatGPT is unavailable. Try signing in again.';
      } else if (provider) {
        forget();
        message = error instanceof Denied ? 'Provider sign-in failed or expired. Start a new connector to reconnect.'
          : 'Connection unconfirmed. Stop the connector in your terminal. Manager is local again.';
      } else message = 'Couldn’t verify this summary.';
    } finally {
      if (pending === task) {
        pending = null;
        reading = undefined;
        loadingIntro = false;
        if (message && !intro && !latestBelow) scrollToLatest();
      }
    }
  }

  function trackScroll() {
    latestBelow = !!transcript && transcript.scrollHeight - transcript.scrollTop - transcript.clientHeight > 32;
  }

  async function scrollToLatest() {
    await tick();
    if (transcript) transcript.scrollTop = transcript.scrollHeight;
    trackScroll();
  }

  async function append(turn: Turn) {
    const follow = turn.role === 'user' || !latestBelow;
    turns = [...turns.slice(-23), turn];
    await tick();
    if (!transcript || !follow) return;
    const last = transcript.querySelector('[role="log"] > :last-child');
    if (!last) return;
    // Fit short replies at the bottom. Leave the start of long ones in view.
    transcript.scrollTop += Math.max(0, last.getBoundingClientRect().top - transcript.getBoundingClientRect().top - 16);
    trackScroll();
  }

  function add(role: ChatTurn['role'], content: string) {
    void append({role, content});
  }

  function quickRead(kind: Read) {
    add('user', kind === 'invitations' ? 'Show open invitations' : kind === 'overview' ? 'Show workspace overview' : 'List workspaces');
    read(kind);
    field?.focus({preventScroll: true});
  }

  function read(kind: Read, after: string | null = null, intro = false) {
    if (!after) summary = null;
    void run(async task => {
      reading = kind;
      const result = await task.summary(kind, after).catch(error => {
        if (task.current()) retryRead = {kind, after};
        throw error;
      });
      if (task.current()) {
        summary = result;
        if (turns.length) void append({role: 'assistant', summary: result});
      }
    }, undefined, intro);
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
    if (docked.current && !dialog.contains(event.target as Node)) return;
    if (dialog.querySelector('[data-compose-menu]') || document.querySelector('dialog:modal:not(#manager-panel), [role=menu]:not([hidden])')) return;
    if (review || options || closeLogin) {
      event.preventDefault();
      if (closeLogin) cancelLogin();
      else if (review) cancelReview();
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
    message = '';
    options = true;
    void tick().then(() => transcript?.scrollTo({top: 0}));
  }

  function cancelPairing() {
    stop();
    forget();
    void tick().then(() => field?.focus());
  }

  function remember(next: Link) {
    link = next;
    expiry = setTimeout(() => {
      stop();
      forget();
      if (!sending) { form = null; message = 'Connection expired. Manager is local again.'; }
    }, 15 * 60_000);
  }

  function connected(first = false) {
    pairing = '';
    options = false;
    welcome = first;
    message = first ? '' : `${providerName} connected. Check the topics before sending.`;
    if (!first) void tick().then(() => field?.focus());
  }

  function signIn() {
    if (link || waiting || !browserLogin) return;
    options = false;
    void run(async task => {
      const login = beginLogin();
      closeLogin = login.close;
      try {
        const first = await task.login(login);
        if (!task.current()) return;
        remember({provider: 'chatgpt', nonce: login.nonce});
        connected(first);
      } finally {
        login.close();
        if (pending === task) closeLogin = null;
      }
    }, 'chatgpt');
  }

  function cancelLogin() {
    stop();
    reconnect = true;
    message = 'Sign-in cancelled.';
    void tick().then(() => field?.focus());
  }

  function prepare(provider: Exclude<Provider, 'chatgpt'>) {
    const next = {provider, nonce: crypto.randomUUID()};
    void run(async task => {
      const code = await task.provider(next, 'prepare');
      if (!task.current()) return;
      remember(next);
      pairing = native(provider) ? `${provider}-${code}` : code;
    }, provider);
  }

  function connect() {
    const next = link;
    if (!next || !pairing) return;
    void run(async task => {
      await task.provider(next, 'connect');
      if (task.current()) connected();
    }, next.provider);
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
    }, intent.link.provider);
    void tick().then(() => field?.focus());
  }

  function disconnect() {
    const previous = link;
    forget();
    stop();
    if (previous) void run(async task => {
      await task.provider(previous, 'disconnect');
      if (task.current()) {
        reconnect = previous.provider === 'chatgpt';
        message = 'Disconnected. Manager is local again.';
      }
    }, previous.provider);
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
    if (welcome || waiting || pairing || !text) return;
    reconnect = false;
    const words = topics, connected = link;
    if (!chatSafe(text) && (!connected || !words.length)) {
      message = 'Remove links, keys and private codes before sending.';
      scrollToLatest();
      return;
    }
    // Paired providers get only topic names, even if the question contains a link.
    if (modelQuestion) {
      stop();
      question = message = '';
      summary = null;
      add('user', connected ? 'Which model are you using?' : text);
      add('assistant', model.description);
      field?.focus();
      return;
    }
    if (connected && !words.length) {
      message = 'No topics to share. Try “open invitations” or disconnect to ask locally.';
      scrollToLatest();
      return;
    }
    stop();
    summary = null;
    question = message = '';
    field?.focus();
    if (connected) {
      const request: TopicTurn = {role: 'user', topics: words, provider: providerName};
      void append(request);
      void run(async task => {
        const plan = await task.provider(connected, 'plan', text, preferences.effort);
        if (!task.current()) return;
        // Keep only the approved topic names and the resulting action in the transcript.
        turns = turns.map(turn => turn === request ? {...request, action: actionLabels[plan]} : turn);
        await show(plan, words);
      }, connected.provider);
      return;
    }

    add('user', text);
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
    if (waiting || link || shortcutsOnly === preferences.shortcutsOnly) return;
    stop();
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

<svelte:window onbeforeunload={warnIfSending} onkeydown={escape} onpagehide={() => { if (closeLogin) stop(); }} />

{#snippet signInButton()}
  <Button class="min-h-11 rounded-full! bg-black! px-5 text-white! hover:opacity-90 dark:bg-white! dark:text-black!" disabled={waiting} onclick={signIn}>
    <ChatGPT /> Continue with ChatGPT
  </Button>
{/snippet}

{#snippet usage()}
  <a class="underline underline-offset-2" href="https://chatgpt.com/settings/usage" target="_blank" rel="noreferrer noopener">Manage usage</a>
{/snippet}

{#snippet shortcuts(close: () => void, expanded = false)}
  {@const action = expanded
    ? 'group flex min-h-12 w-full cursor-pointer items-center gap-3 rounded-xl px-3 py-2 text-left text-[15px] font-medium hover:bg-muted focus-visible:outline-ring disabled:opacity-50'
    : 'min-h-11 xl:min-h-9 cursor-pointer rounded-full bg-muted px-3 text-[13px] font-medium hover:bg-foreground/10 focus-visible:outline-ring disabled:opacity-50'}
  {#snippet arrow()}
    {#if expanded}<ArrowUpRight class="ml-auto size-4 shrink-0 text-muted-foreground group-hover:text-foreground" aria-hidden="true" />{/if}
  {/snippet}
  <button type="button" class={action} disabled={waiting}
    onclick={() => { close(); quickRead(workspace ? 'overview' : 'workspaces'); }}>
    {#if expanded}
      <PixelArt icon="peaks" class="w-5 shrink-0 text-primary-ink" />
      <span class="grid gap-0.5">
        <span>{summary?.title ?? (workspace ? 'Workspace overview' : 'Workspaces')}</span>
        {#if summary}
          <span class="text-[13px] font-normal text-muted-foreground">{#if summary.access}
            {summary.access.active} active {summary.access.active === 1 ? 'client' : 'clients'}, {summary.access.pending} pending {summary.access.pending === 1 ? 'invitation' : 'invitations'}
          {:else}{summary.details}{/if}</span>
          {#if summary.warning}<span class="text-[13px] font-normal text-warning-text">{summary.warning}</span>{/if}
        {/if}
      </span>
    {:else}Summary{/if}
    {@render arrow()}
  </button>
  {#if allowed.includes('invitations')}
    <button type="button" class={action} disabled={waiting}
      onclick={() => { close(); quickRead('invitations'); }}>
      {#if expanded}<PixelArt icon="letter" class="w-5 shrink-0 text-primary-ink" />{/if}
      Open invitations {@render arrow()}
    </button>
  {/if}
  {#if change}
    <button type="button" class={action} disabled={waiting}
      onclick={() => { close(); if (change) void show(change, []); }}>
      {#if expanded}<PixelArt icon="book" class="w-5 shrink-0 text-primary-ink" />{/if}
      {change === 'create_workspace' ? 'New workspace' : 'New shelf'} {@render arrow()}
    </button>
  {/if}
  {#if skills.length}
    <button type="button" class={action} disabled={waiting}
      onclick={() => { close(); reviewSkill(offered); }}>
      {#if expanded}<PixelArt icon="key" class="w-5 shrink-0 text-primary-ink" />{/if}
      Run CLI skill {@render arrow()}
    </button>
  {/if}
{/snippet}

{#snippet introduction()}
  <div class="my-auto grid shrink-0 justify-items-center gap-4 py-4 text-center [@media(max-height:32rem)]:py-0">
    <div class="relative w-56 text-primary-ink [@media(max-height:36rem)]:hidden" aria-hidden="true">
      <PixelArt scene swim class="w-full" />
      <svg class="absolute inset-0" viewBox="0 0 128 38" fill="currentColor" shape-rendering="crispEdges">
        <path d="M77 1h18v1h2v2h1v8h-1v2h-2v1H82v2h-2v2h-2v-4h-1v-1h-2v-2h-1V4h1V2h2z" />
        <path class="text-background" d="M80 7h2v2h-2zM85 7h2v2h-2zM90 7h2v2h-2z" />
      </svg>
    </div>
    <h3 class="text-[25px] leading-8 font-medium tracking-tight [@media(max-height:32rem)]:hidden">How can I help?</h3>
    {#if connectors && !link}
      {#if browserLogin}
        <div class="flex items-center gap-1.5">
          {@render signInButton()}
          <Button variant="secondary" size="icon" class="min-h-11 min-w-11 rounded-full!" aria-label="Connect a provider" title="Other providers" onclick={chooseProvider}>
            <ChevronDown aria-hidden="true" />
          </Button>
        </div>
      {:else}
        <Button variant="outline" class="min-h-11 rounded-full! px-5" onclick={chooseProvider}>Connect a provider</Button>
      {/if}
    {/if}
  </div>
  <section aria-label="Shortcuts" aria-live="polite" class="grid shrink-0 gap-1">
    {@render shortcuts(() => {}, true)}
  </section>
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
    <div class="flex h-14 shrink-0 items-center gap-0.5 pl-4 pr-2 sm:pl-5 sm:pr-3">
      <h2 id="manager-title" class="section-heading mr-auto shrink-0">Manager</h2>
      <div class="min-w-0">
        <Popover label={'Scope: ' + scope} class="right-[-5.5rem]! w-[min(16rem,calc(100vw-4rem))] text-[13px]"
          triggerClass="flex w-full min-h-11 items-center gap-1.5 rounded-lg px-2 hover:bg-muted xl:min-h-9">
          {#snippet trigger()}
            {#if workspace}
              <WorkspaceAvatar id={workspace.id} class="size-5 shrink-0" />
            {:else}
              <Layers class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            {/if}
            <bdi class="truncate font-medium max-[360px]:hidden">{scope}</bdi>
            <ChevronDown class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
          {/snippet}
          {#snippet children()}
            <bdi class="font-semibold">{scope}</bdi>
            <p class="mt-1 text-muted-foreground">{workspace?.archived ? 'Archived' : change === 'create_workspace' ? 'Read and create workspaces' : change ? 'Read and create shelves' : 'Read only'}</p>
            {#if workspace}<p class="mt-3">Workspace <code class="block text-xs text-muted-foreground select-all">{workspace.id}</code></p>{/if}
            <p class="mt-3">Instance <code class="block text-xs text-muted-foreground select-all">{app.session?.instance_id}</code></p>
          {/snippet}
        </Popover>
      </div>
      {#if turns.length}
        <Button variant="ghost" size="icon-sm" class="text-muted-foreground max-xl:size-11" aria-label="New conversation" title="New conversation" disabled={sending} onclick={newChat}>
          <SquarePen aria-hidden="true" />
        </Button>
      {/if}
      {#if !form && !review && !options && !closeLogin}
        <ManagerSettings bind:preferences {connectors} provider={link?.provider} local={localChat && !link}
          {waiting} oncontext={setContext} onconnect={chooseProvider} ondisconnect={disconnect} />
      {/if}
      <Button variant="ghost" size="icon-sm" class="text-muted-foreground max-xl:size-11" aria-label="Close Manager" title="Close and clear conversation" disabled={sending} onclick={() => dialog.close()}><X /></Button>
    </div>

    <div class="relative min-h-0 flex-1">
      <div bind:this={transcript} data-manager-transcript onscroll={trackScroll}
        class="h-full overflow-y-auto overscroll-contain px-4 pt-3 pb-2 sm:px-5">
        <div class="flex min-h-full flex-col gap-6">
          {#if form}
            <ChangeForm kind={form} {suggested} bind:sending {finish} />
          {:else if review}
            <SkillReview {skills} suggested={review.suggested} confirm={confirmSkill} cancel={cancelReview} />
          {:else}
            {#if options}
              {#if !turns.length && summary}
                <section aria-live="polite" class="text-[13px] text-muted-foreground">
                  <h3 class="font-medium text-foreground">{summary.title}</h3>
                  <p>{summary.details}</p>
                </section>
              {/if}
              <Providers provider={link?.provider} {pairing} signIn={browserLogin ? signInButton : undefined}
                busy={!!pending} {prepare} {connect} cancel={cancelPairing} />
            {:else if !turns.length && !closeLogin}
              {@render introduction()}
            {/if}
            <div hidden={options} role="log" aria-label="Conversation" aria-live="polite" class="space-y-6 text-[15px] leading-6 empty:hidden">
              {#each turns as turn}
                {#if turn.role === 'user'}
                  {#if 'topics' in turn}
                    <details class="group ml-auto w-fit max-w-[92%] rounded-2xl bg-muted">
                      <summary class="flex min-h-11 cursor-pointer list-none items-center gap-2 rounded-2xl px-3.5 py-2 text-sm focus-visible:outline-ring [&::-webkit-details-marker]:hidden">
                        {#if turn.provider === 'ChatGPT'}<span class="text-black dark:text-white"><ChatGPT /></span>{/if}
                        {turn.action ?? 'Topics for ' + turn.provider}
                        <ChevronDown class="size-3.5 shrink-0 text-muted-foreground group-open:rotate-180" aria-hidden="true" />
                      </summary>
                      <div class="px-3.5 pb-3 text-[13px] leading-5">
                        {#if turn.action}<p class="text-muted-foreground">Topics for {turn.provider}</p>{/if}
                        {turn.topics.join(', ')}
                      </div>
                    </details>
                  {:else}
                    <p class="ml-auto w-fit max-w-[88%] rounded-[18px] bg-muted px-4 py-2.5 whitespace-pre-wrap"><span class="sr-only">You: </span>{turn.content}</p>
                  {/if}
                {:else}
                  {#if 'summary' in turn}
                    <ToolResult result={turn.summary} {waiting}
                      next={turn.summary.next && turn.summary === summary && !retryRead ? () => {
                        read('invitations', turn.summary.next); field?.focus();
                      } : undefined} />
                  {:else}
                    <div class="grid min-w-0 gap-2">
                      <div class="flex items-center gap-2 text-sm font-semibold">
                        <PixelArt icon="squid" class="w-4 shrink-0 text-primary-ink" />Manager
                      </div>
                      <div class="min-w-0 overflow-x-auto">
                        <Markdown text={turn.content} />
                      </div>
                    </div>
                  {/if}
                {/if}
              {/each}
            </div>
            {#if offered && !pending}
              <Button variant="outline" class="max-xl:min-h-11" onclick={() => reviewSkill(offered)}>Review {offered} skill</Button>
            {/if}
            {#if message}
              <div role="status" class="flex flex-wrap items-center justify-between gap-2 rounded-xl bg-muted/60 px-3 py-2 text-sm">
                <span>{message}</span>
                {#if turns.length && reconnect && browserLogin && !link && !options && !pending}
                  <Button size="sm" variant="link" class="px-0!" onclick={signIn}>Continue with ChatGPT</Button>
                {/if}
              </div>
            {/if}
            {#if retryRead && !pending}
              {@const retry = retryRead}
              <Button size="sm" variant="outline" onclick={() => { read(retry.kind, retry.after); field?.focus(); }}>Retry summary</Button>
            {/if}
            {#if pending}
              <div role="status" class="flex items-center justify-between gap-2 text-muted-foreground">
                <span class="flex items-center gap-2">
                  <LoaderCircle class="size-4 shrink-0 motion-safe:animate-spin" aria-hidden="true" />
                  {closeLogin ? 'Finish signing in with ChatGPT in the other tab.' : reading === 'invitations' ? 'Checking invitations…'
                    : reading === 'workspaces' ? 'Listing workspaces…' : reading ? 'Reading workspace overview…' : 'Working…'}
                </span>
                {#if closeLogin}
                  <Button size="sm" variant="ghost" onclick={cancelLogin}>Cancel</Button>
                {:else if !options}
                  <Button size="sm" variant="ghost" onclick={() => { stop(); message = 'Cancelled.'; field?.focus(); }}>
                    <Square class="size-3" aria-hidden="true" /> Cancel
                  </Button>
                {/if}
              </div>
            {/if}
          {/if}
        </div>
      </div>
      {#if latestBelow && turns.length && !options && !review && !form}
        <Button variant="outline" size="icon" aria-label="Jump to latest" title="Jump to latest"
          class="absolute bottom-1 left-1/2 -translate-x-1/2 rounded-full! shadow-md max-xl:size-11 dark:bg-popover"
          onclick={() => { void scrollToLatest(); field?.focus({preventScroll: true}); }}>
          <ArrowDown aria-hidden="true" />
        </Button>
      {/if}
    </div>

    {#if !form && !review && !options && !closeLogin}
      <div class="grid max-h-[min(55dvh,calc(100dvh-9.5rem))] shrink-0 gap-2 overflow-y-auto overscroll-contain px-4 pt-2 pb-[max(1rem,env(safe-area-inset-bottom))] sm:px-5 [@media(max-height:32rem)]:pb-2">
        <Composer compact={compact.current} chatgpt={link?.provider === 'chatgpt'} workspace={!!workspace}
          bind:field bind:question bind:preferences {localModel} selectedModel={model.label}
          provider={providerName} {topics} {modelQuestion} {waiting} empty={!turns.length}
          {shortcuts} onsend={ask} onmode={changeMode} />
      </div>
    {/if}
  </div>
</dialog>

<Dialog bind:open={welcome} title="You’re using your ChatGPT plan" size="sm" onclose={() => field?.focus()}
  description="When you send a task, Manager uses your ChatGPT plan or credits. Only the topics you preview and a fixed task list go to ChatGPT.">
  {#snippet footer()}
    <div class="flex w-full items-center justify-between gap-2 text-sm">
      {@render usage()}
      <Button class="max-xl:min-h-11" onclick={() => welcome = false}>Got it</Button>
    </div>
  {/snippet}
</Dialog>
