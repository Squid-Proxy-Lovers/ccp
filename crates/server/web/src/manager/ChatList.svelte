<script lang="ts">
  import {onMount, tick} from 'svelte';
  import {ArrowLeft, LoaderCircle, MessageCircleDashed, Pencil, Search, SquarePen, Trash2} from '@lucide/svelte';
  import {relative, stamp} from '../lib/notify.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Delayed from '../lib/ui/Delayed.svelte';
  import Empty from '../lib/ui/Empty.svelte';
  import Input from '../lib/ui/Input.svelte';
  import type {ChatMeta} from './chatHistory';
  import {chatSafe} from './manager';

  let {current, list, select, rename, remove, back, create, temporary}: {
    current: string | null;
    list: (query: string) => Promise<ChatMeta[]>;
    select: (id: string) => Promise<void>;
    rename: (chat: ChatMeta, title: string) => Promise<ChatMeta>;
    remove: (chat: ChatMeta) => Promise<void>;
    back: () => void;
    create: () => void;
    temporary: () => void;
  } = $props();

  let search: HTMLInputElement | null = $state(null);
  let editor: HTMLInputElement | null = $state(null);
  let cancel: HTMLButtonElement | null = $state(null);
  let heading: HTMLHeadingElement;
  let results: HTMLDivElement;
  let query = $state('');
  let chats = $state.raw<ChatMeta[]>([]);
  let loading = $state(true);
  let failed = $state(false);
  let edit = $state.raw<{id: string; mode: 'rename' | 'delete'} | null>(null);
  let title = $state('');
  let busy = $state<string | null>(null);
  let error = $state.raw<{id: string; text: string} | null>(null);
  const queryError = $derived(query.trim() && invalid(query.trim()));
  const titleError = $derived(invalid(title.trim()));
  const id = $props.id();
  let timer: ReturnType<typeof setTimeout>;
  let request = 0;

  function invalid(text: string) {
    if (!text) return 'Enter a chat title.';
    if (new TextEncoder().encode(text).length > 160) return 'Use 160 bytes or fewer.';
    if (!chatSafe(text) || /\p{Cc}/u.test(text)) return 'Use plain text without links, private codes or markup.';
    return '';
  }

  function load(value: string, delay = 0) {
    // Retire the old response immediately, even during the debounce interval.
    const next = ++request;
    clearTimeout(timer);
    query = value;
    edit = error = null;
    failed = false;
    loading = !queryError;
    if (!loading) return;
    timer = setTimeout(async () => {
      try {
        const rows = await list(value.trim());
        if (next === request) {
          chats = rows;
          results.scrollTop = 0;
        }
      } catch {
        if (next === request) failed = true;
      } finally {
        if (next === request) loading = false;
      }
    }, delay);
  }

  onMount(() => {
    load('');
    // Leave the keyboard closed on touch screens until the user wants to type.
    (matchMedia('(pointer: fine)').matches ? search : heading)?.focus();
    return () => { request++; clearTimeout(timer); };
  });

  function restart(value: string) {
    load(value);
    search?.focus();
  }

  async function begin(chat: ChatMeta, mode: 'rename' | 'delete') {
    error = null;
    edit = {id: chat.id, mode};
    title = chat.title;
    await tick();
    if (mode === 'rename') {
      editor?.focus();
      editor?.select();
    } else cancel?.focus();
  }

  async function finish(index: number) {
    edit = error = null;
    await tick();
    const rows = results?.querySelectorAll<HTMLButtonElement>('[data-chat]');
    (rows?.[index] ?? rows?.[index - 1] ?? search)?.focus();
  }

  async function act(chat: ChatMeta, action: 'open' | 'rename' | 'delete') {
    if (busy || loading || (action === 'rename' && titleError)) return;
    const index = chats.indexOf(chat);
    if (action === 'rename' && title.trim() === chat.title) return finish(index);
    const next = request;
    busy = chat.id;
    error = null;
    try {
      if (action === 'open') {
        await select(chat.id);
        return;
      }
      if (action === 'rename') {
        const updated = await rename(chat, title.trim());
        if (next !== request) return;
        chats = chats.map(row => row.id === chat.id ? updated : row);
      } else {
        await remove(chat);
        if (next !== request) return;
        chats = chats.filter(row => row.id !== chat.id);
      }
      // A renamed chat might no longer match the active search.
      if (query.trim()) restart(query);
      else void finish(index);
    } catch {
      if (next === request) error = {id: chat.id, text: `Couldn’t ${action} this chat.`};
    } finally {
      busy = null;
    }
  }

  function move(event: KeyboardEvent, index: number) {
    if (loading || busy || edit || event.isComposing || event.altKey || event.ctrlKey || event.metaKey) return;
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
    const next = index + (event.key === 'ArrowDown' ? 1 : -1);
    const target = next === -1 ? search : results.querySelectorAll<HTMLButtonElement>('[data-chat]')[next];
    if (target) {
      event.preventDefault();
      target.focus();
    }
  }

  function escape(event: KeyboardEvent) {
    if (event.key !== 'Escape' || event.defaultPrevented || event.isComposing) return;
    event.preventDefault();
    if (busy) return;
    if (edit) void finish(chats.findIndex(chat => chat.id === edit?.id));
    else if (query) restart('');
    else back();
  }
</script>

<div role="presentation" onkeydown={escape} class="flex min-h-0 min-w-0 flex-1 flex-col pb-[max(.5rem,env(safe-area-inset-bottom))]">
  <div class="-ml-2 flex shrink-0 items-center gap-1 pt-1 pb-3">
    <Button variant="ghost" size="icon" aria-label="Back to chat" title="Back to chat"
      class="rounded-full! max-xl:size-11" disabled={!!busy} onclick={back}><ArrowLeft aria-hidden="true" /></Button>
    <h3 bind:this={heading} tabindex="-1" class="mr-auto text-lg font-medium tracking-tight outline-none">Chat history</h3>
    <Button size="sm" class="rounded-full! max-xl:min-h-11" disabled={!!busy} onclick={create}>
      <SquarePen aria-hidden="true" /> New chat
    </Button>
  </div>
  <div class="relative shrink-0">
    <Search aria-hidden="true" class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
    <Input bind:ref={search} type="search" value={query} placeholder="Search chats" aria-label="Search chats"
      class="h-10 rounded-xl pl-9 max-xl:h-11" spellcheck={false} autocomplete="off" readonly={!!busy}
      aria-invalid={!!queryError} aria-describedby={queryError ? id + '-query' : undefined}
      onkeydown={event => move(event, -1)}
      oninput={event => load(event.currentTarget.value, event.currentTarget.value.trim() ? 200 : 0)} />
  </div>

  <div bind:this={results} class="-mx-2 mt-2 min-h-0 flex-1 overflow-y-auto overscroll-contain px-0.5 py-1" aria-busy={loading}>
    {#if queryError}
      <p role="alert" id={id + '-query'} class="px-2 py-1 text-sm text-destructive">{queryError}</p>
    {:else if failed}
      <div role="alert" class="flex flex-wrap items-center justify-between gap-2 px-2 py-3">
        <p>Couldn’t load chats.</p>
        <Button variant="outline" size="sm" class="max-xl:min-h-11" onclick={() => restart(query)}>Retry</Button>
      </div>
    {:else if !chats.length}
      {#if loading}
        <Delayed>
          <span role="status" class="flex items-center justify-center gap-2 py-8 text-muted-foreground">
            <LoaderCircle aria-hidden="true" class="size-4 motion-safe:animate-spin" /> Loading chats…
          </span>
        </Delayed>
      {:else}
        <div role="status" class="grid min-h-full content-center">
          {#if query.trim()}
            <Empty art="search" title="No matching chats">
              <Button size="sm" variant="outline" class="max-xl:min-h-11" onclick={() => restart('')}>Clear search</Button>
            </Empty>
          {:else}
            <Empty art="message" title="No saved chats yet" />
          {/if}
        </div>
      {/if}
    {:else}
      <span role="status" class="sr-only">{loading ? 'Loading chats…' : chats.length === 1 ? '1 chat' : chats.length + ' chats'}</span>
      <ul aria-label="Saved chats" inert={loading} class={['grid grid-cols-1 gap-1', loading && 'opacity-60']}>
        {#each chats as chat, index (chat.id)}
          {@const active = chat.id === current}
          <li class={['group min-w-0 rounded-xl', active ? 'bg-primary/8' : 'hover:bg-muted/65']}>
            {#if edit?.id === chat.id}
              {@const renaming = edit.mode === 'rename'}
              <form class="grid gap-2 p-2" onsubmit={event => { event.preventDefault(); void act(chat, renaming ? 'rename' : 'delete'); }}>
                {#if renaming}
                  <Input bind:ref={editor} bind:value={title} aria-label="Chat title" placeholder="Chat title"
                    autocomplete="off" readonly={!!busy} class="rounded-lg bg-background max-xl:h-11"
                    aria-invalid={!!titleError} aria-describedby={titleError ? id + '-title' : undefined} />
                  {#if titleError}<p id={id + '-title'} role="alert" class="text-destructive">{titleError}</p>{/if}
                {:else}
                  <p id={id + '-confirm'} class="text-[15px]">Permanently delete “<bdi class="font-medium">{chat.title}</bdi>”?</p>
                {/if}
                <div class="flex flex-wrap justify-end gap-1">
                  <Button bind:ref={cancel} variant="ghost" size="sm" class="max-xl:min-h-11" disabled={!!busy}
                    aria-describedby={renaming ? undefined : id + '-confirm'} onclick={() => finish(index)}>Cancel</Button>
                  <Button type="submit" variant={renaming ? 'default' : 'destructive'} size="sm" class="max-xl:min-h-11"
                    aria-describedby={renaming ? undefined : id + '-confirm'}
                    disabled={!!busy || (renaming && !!titleError)} busy={busy === chat.id}>
                    {renaming ? 'Save' : 'Delete chat'}
                  </Button>
                </div>
              </form>
            {:else}
              <div class="flex items-center">
                <button type="button" data-chat aria-label={'Open ' + chat.title} aria-current={active ? 'true' : undefined}
                  aria-describedby={id + '-time-' + index} disabled={!!busy && busy !== chat.id} aria-busy={busy === chat.id}
                  class="min-w-0 flex-1 cursor-pointer rounded-xl py-2.5 pl-2 text-left focus-visible:outline-offset-0"
                  onkeydown={event => move(event, index)} onclick={() => act(chat, 'open')}>
                  <bdi class="block truncate text-[15px] font-medium" title={chat.title}>{chat.title}</bdi>
                  <span id={id + '-time-' + index} class="mt-0.5 flex flex-wrap items-center gap-x-2 text-xs text-muted-foreground">
                    {#if busy === chat.id}
                      <Delayed><LoaderCircle aria-hidden="true" class="size-3.5 motion-safe:animate-spin" /></Delayed>
                    {/if}
                    {#if active}<span class="font-medium text-primary-ink">Current</span>{/if}
                    <time datetime={new Date(chat.updated_at * 1000).toISOString()} title={stamp(chat.updated_at)}>{relative(chat.updated_at)}</time>
                  </span>
                </button>
                <div class="flex items-center text-muted-foreground group-focus-within:opacity-100 group-hover:opacity-100 pointer-fine:opacity-0">
                  <Button size="icon-sm" variant="ghost" class="max-xl:size-11" disabled={!!busy}
                    aria-label={'Rename ' + chat.title} title="Rename" onclick={() => begin(chat, 'rename')}>
                    <Pencil aria-hidden="true" />
                  </Button>
                  <Button size="icon-sm" variant="ghost" class="hover:text-destructive max-xl:size-11" disabled={!!busy}
                    aria-label={'Delete ' + chat.title} title="Delete" onclick={() => begin(chat, 'delete')}>
                    <Trash2 aria-hidden="true" />
                  </Button>
                </div>
              </div>
            {/if}
            {#if error?.id === chat.id}
              <div role="alert" class="flex flex-wrap items-center justify-between gap-2 px-2 pb-2">
                <p class="text-destructive">{error.text}</p>
                <Button size="sm" variant="outline" class="max-xl:min-h-11" onclick={() => restart(query)}>Reload chats</Button>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <Button variant="ghost" class="-ml-2 mt-1 self-start px-2 text-muted-foreground max-xl:min-h-11"
    disabled={!!busy} onclick={temporary}><MessageCircleDashed aria-hidden="true" /> Temporary chat</Button>
</div>
