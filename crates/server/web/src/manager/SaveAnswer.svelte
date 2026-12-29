<script lang="ts">
  import {onDestroy, onMount, tick, untrack} from 'svelte';
  import {app as panel} from '../lib/app.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Field from '../lib/ui/Field.svelte';
  import Input from '../lib/ui/Input.svelte';
  import Select from '../lib/ui/Select.svelte';
  import Textarea from '../lib/ui/Textarea.svelte';
  import {focusId, type Book, type Shelf} from '../views/context/content';
  import {Pager} from '../views/context/pager.svelte';
  import PendingWrite from '../views/context/PendingWrite.svelte';
  import {visit} from './manager';
  import {canSaveAnswer, destinations, draftError, reviewAnswer} from './saveAnswer';

  let {answer, title, sending = $bindable(), finish}: {
    answer: string; title: string; sending: boolean; finish: (message: string) => void;
  } = $props();

  const task = visit(panel);
  const app = panel.forView(task.current);
  const owner = panel.forSession();
  const shelves = new Pager<Shelf>(app, (after, limit, read) => destinations<Shelf>(read, after, limit));
  const books = new Pager<Book>(app, (after, limit, read) => destinations<Book>(read, after, limit, shelfId));
  let shelfId = $state(''), bookId = $state('');
  const shelf = $derived(shelves.items.find(item => item.id === shelfId));
  const book = $derived(books.items.find(item => item.id === bookId));
  let name = $state(untrack(() => title)), text = $state(untrack(() => answer));
  let error = $state('');
  let review = $state.raw<ReturnType<typeof reviewAnswer>>(null);
  let unconfirmed = $state(false);
  const available = $derived(app.isCurrent() && canSaveAnswer(app));
  let heading: HTMLHeadingElement;

  onMount(() => {
    heading.focus();
    load(shelves);
  });
  onDestroy(() => {
    task.cancel();
    app.dispose();
    if (unconfirmed) recover();
  });

  // A permissions change can unmount Manager while the browser still owns a
  // pending operation. Keep it reachable through the panel's recovery screen.
  function recover() {
    if (review && owner.isCurrent() && !owner.locked && owner.pending === review.intent) {
      owner.lock('The entry save was not confirmed. Keep the original operation and check the book before saving again.');
    }
  }

  function selectShelf(id: string) {
    shelfId = id;
    bookId = '';
    books.clear();
    if (id) load(books);
  }

  function load(list: Pager<Shelf> | Pager<Book>, next = false) {
    if (list === shelves) selectShelf('');
    else bookId = '';
    void (next ? list.forward() : list.first()).catch(() => { /* The pager retains its error. */ });
  }

  async function preview(event: SubmitEvent) {
    event.preventDefault();
    if (!shelf || !book || !available || app.busy || sending) return;
    error = draftError(name, text);
    if (error) return;
    review = reviewAnswer(app, shelf, book, name, text);
    if (!review) { error = 'Choose a current shelf and book.'; return; }
    await tick();
    heading.focus();
  }

  function save(retry = false) {
    const entry = review;
    if (!entry || app.busy || retry !== unconfirmed || (!retry && (sending || !available))) return;
    void app.run(async () => {
      sending = true;
      const saved = await (retry ? entry.retry() : entry.confirm()).catch(() => false);
      if (!app.isCurrent()) { recover(); return; }
      unconfirmed = owner.pending === entry.intent;
      if (unconfirmed) {
        void focusId(app, 'manager-entry-pending');
        return;
      }
      sending = false;
      if (saved === 'conflict') {
        review = null;
        error = 'The title or destination changed. Check the book and choose a different title.';
        await tick();
        document.getElementById('manager-entry-title')?.focus();
        return;
      }
      finish(saved ? 'Saved to book.' : 'Couldn’t verify this destination. Nothing was sent.');
    }, retry ? 'manager-entry-pending-retry' : 'manager-save-answer');
  }

  async function forget() {
    if (!review || app.busy || app.pending !== review.intent) return;
    const ok = await app.confirmAction({
      title: 'Forget the local attempt?', body: 'The entry may already be saved. Forgetting the request cannot cancel it.',
      confirm: 'Forget attempt', destructive: true,
    });
    if (!ok || app.busy || app.pending !== review.intent) return;
    app.pending = null;
    unconfirmed = sending = false;
    finish('Save unconfirmed. Check the book before saving again.');
  }
</script>

{#snippet pages(list: Pager<Shelf> | Pager<Book>, label: string)}
  {#if list.error}
    <div class="flex items-center justify-between gap-2">
      <span role="alert" class="text-destructive">Couldn’t load {label}.</span>
      <Button size="sm" variant="link" onclick={() => load(list)}>Try again</Button>
    </div>
  {:else if list.after || list.next}
    <div class="flex items-center justify-between text-[13px] text-muted-foreground">
      <span>Page {list.page}</span>
      <div class="flex gap-2">
        <Button variant="link" size="sm" disabled={list.loading || !list.after} onclick={() => load(list)}>First</Button>
        <Button variant="link" size="sm" disabled={list.loading || !list.next} onclick={() => load(list, true)}>Next {label}</Button>
      </div>
    </div>
  {/if}
{/snippet}

<div class="grid min-w-0 grid-cols-1 gap-4">
  <h3 bind:this={heading} tabindex="-1" class="text-lg font-semibold tracking-tight outline-none">
    {unconfirmed ? 'Check your save' : review ? 'Review entry' : 'Save to book'}
  </h3>
  {#if review && unconfirmed}
    <PendingWrite id="manager-entry-pending" intent={review.intent} error="CCP couldn’t verify the save."
      onretry={() => save(true)} onforget={forget} />
  {:else if review}
    <div class="grid gap-1">
      <p class="text-muted-foreground"><bdi>{app.workspace?.name}</bdi> / <bdi>{review.shelfName}</bdi> / <bdi>{review.bookName}</bdi></p>
      <p>Anyone who can read this book can read the new entry.</p>
    </div>
    <div class="grid gap-2 rounded-xl bg-muted/60 p-4">
      <h4 class="font-semibold" dir="auto">{review.name}</h4>
      <p class="leading-6 whitespace-pre-wrap" dir="auto">{review.text}</p>
    </div>
    {#if !available && !sending}<p role="status" class="text-muted-foreground">Finish pending work before saving.</p>{/if}
    <div class="flex flex-wrap justify-end gap-2 max-xl:[&>button]:min-h-11">
      <Button variant="ghost" disabled={sending} onclick={() => finish('Cancelled.')}>Cancel</Button>
      <Button variant="outline" disabled={sending} onclick={() => { review = null; heading.focus(); }}>Edit</Button>
      <Button disabled={app.busy || !available} busy={sending} onclick={() => save()}>Confirm save</Button>
    </div>
  {:else}
    <form class="grid grid-cols-1 gap-4" onsubmit={preview} autocomplete="off">
      <Field id="manager-shelf" label="Shelf" class="grid-cols-1">
        <Select id="manager-shelf" required bind:value={() => shelfId, selectShelf} class="max-xl:[&>select]:h-11"
          disabled={!available || shelves.loading || !!shelves.error || !shelves.items.length}
          placeholder={shelves.loading ? 'Loading shelves…' : shelves.loaded && !shelves.items.length ? 'No shelves available' : 'Choose a shelf'}
          options={shelves.items.map(item => ({value: item.id, label: item.name}))} />
        {@render pages(shelves, 'shelves')}
      </Field>
      <Field id="manager-book" label="Book" class="grid-cols-1">
        <Select id="manager-book" required bind:value={bookId} class="max-xl:[&>select]:h-11"
          disabled={!available || books.loading || !!books.error || !books.items.length}
          placeholder={books.loading ? 'Loading books…' : books.loaded && !books.items.length ? 'No books on this shelf' : 'Choose a book'}
          options={books.items.map(item => ({value: item.id, label: item.name}))} />
        {@render pages(books, 'books')}
      </Field>
      <Field id="manager-entry-title" label="Entry title">
        <Input id="manager-entry-title" bind:value={name} class="max-xl:h-11" required />
      </Field>
      <Field id="manager-entry-text" label="Entry text">
        <Textarea id="manager-entry-text" bind:value={text} required rows={7} class="leading-6" />
      </Field>
      {#if error}<p role="alert" class="text-destructive">{error}</p>{/if}
      {#if !available}<p role="status" class="text-muted-foreground">Finish pending work before saving.</p>{/if}
      <div class="flex flex-wrap justify-end gap-2 max-xl:[&>button]:min-h-11">
        <Button variant="ghost" onclick={() => finish('Cancelled.')}>Cancel</Button>
        <Button type="submit" disabled={!available || app.busy || !book || !shelf}>Review entry</Button>
      </div>
    </form>
  {/if}
</div>
