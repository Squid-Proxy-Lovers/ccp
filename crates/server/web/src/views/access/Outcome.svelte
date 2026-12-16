<script lang="ts">
  // Replaces the access sections after a write: an unconfirmed outcome with its
  // original request, a local copy after "forget", or a confirmed acknowledgement.
  // While shown, no other access control is available (the old panel froze them).
  import {tick} from 'svelte';
  import {ArrowRight, CircleCheck, Copy, TriangleAlert} from '@lucide/svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Textarea from '../../lib/ui/Textarea.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import type {Outcome} from './actions';

  const app = mountedView(panelApp);
  const {copyText, confirmAction} = app;

  let {outcome = $bindable(), onreread}: {outcome: Outcome; onreread: () => Promise<void>} = $props();
  let heading: HTMLHeadingElement | undefined = $state();

  // Controls the user activated have just been removed; land on the new heading.
  const phase = $derived(outcome.phase);
  $effect(() => {
    void phase;
    void tick().then(() => app.effect(() => heading?.focus()));
  });

  function observe() {
    const current = outcome;
    if (current.phase !== 'pending') return;
    void app.run(async () => {
      const observation = await current.observe();
      if (outcome === current) outcome = {...current, observation};
    }, 'access-observe');
  }

  async function forget() {
    if (outcome.phase !== 'pending' || app.busy) return;
    const {wording, attempt} = outcome;
    if (!await confirmAction({title: 'Forget this action locally?', body: wording.forgetConfirm, confirm: 'Forget locally', destructive: true})) return;
    app.pending = null;
    app.setDraft(attempt.body);
    outcome = {phase: 'local', wording, attempt};
  }

  async function discard() {
    if (outcome.phase !== 'local' || app.busy) return;
    const {wording} = outcome;
    if (!await confirmAction({title: 'Discard local copy?', body: wording.discardConfirm, confirm: 'Discard copy', destructive: true})) return;
    app.clean();
    outcome = {phase: 'discarded', title: wording.discardedTitle, body: wording.discardedBody, reread: wording.reread};
  }

  const reread = () => app.run(onreread, 'access-reread');
</script>

<section aria-labelledby="access-outcome-title" class="max-w-2xl space-y-4 text-sm leading-relaxed [overflow-wrap:anywhere]">
  {#if outcome.phase === 'pending'}
    <h2 bind:this={heading} id="access-outcome-title" tabindex="-1" class="flex scroll-mt-24 items-center gap-2 text-base font-semibold tracking-tight outline-none">
      <TriangleAlert class="size-4 shrink-0 text-warning-text" aria-hidden="true" />{outcome.wording.pendingTitle}
    </h2>
    <p class="text-muted-foreground"><strong class="font-semibold text-foreground">Don’t repeat this request.</strong> {outcome.wording.pendingBody}</p>
    <div class="flex flex-wrap gap-2">
      <Button size="sm" busy={app.working('access-observe')} onclick={observe}>{outcome.wording.observe}</Button>
      <Button size="sm" variant="outline" onclick={() => copyText(outcome.phase === 'pending' ? outcome.attempt.body : '')}><Copy /> {outcome.wording.copyOriginal}</Button>
      <Button size="sm" variant="ghost" disabled={app.busy} onclick={forget}>{outcome.wording.forget}</Button>
    </div>
    <details class="space-y-3">
      <summary class="w-fit cursor-pointer rounded text-sm font-medium outline-none focus-visible:ring-2 focus-visible:ring-ring">Request details</summary>
      <p class="text-warning-text">{outcome.error}</p>
      <Field id="access-original" label={outcome.wording.original}>
        <Textarea id="access-original" readonly value={outcome.attempt.body} rows={5} class="font-mono text-xs" />
      </Field>
    </details>
    {#if outcome.observation}
      <div class="space-y-2" role="status">
        <p>{outcome.observation.note}</p>
        {#if outcome.observation.text}
          <pre class="max-h-80 overflow-auto rounded-xl bg-muted/65 p-4 font-mono text-xs whitespace-pre-wrap">{outcome.observation.text}</pre>
        {/if}
      </div>
    {/if}
  {:else if outcome.phase === 'local'}
    <h2 bind:this={heading} id="access-outcome-title" tabindex="-1" class="scroll-mt-24 text-base font-semibold tracking-tight outline-none">{outcome.wording.localTitle}</h2>
    <p>{outcome.wording.localBody}</p>
    <Field id="access-local-copy" label={outcome.wording.localLabel}>
      <Textarea id="access-local-copy" readonly value={outcome.attempt.body} rows={5} class="font-mono text-xs" />
    </Field>
    <div class="flex flex-wrap gap-2">
      <Button size="sm" variant="outline" onclick={() => copyText(outcome.phase === 'local' ? outcome.attempt.body : '')}><Copy /> {outcome.wording.copyLocal}</Button>
      {#if outcome.wording.rereadLocal}
        <Button size="sm" variant="outline" busy={app.working('access-reread')} onclick={reread}>{outcome.wording.rereadLocal}</Button>
      {/if}
      <Button size="sm" variant="ghost" disabled={app.busy} class="text-destructive hover:text-destructive" onclick={discard}>{outcome.wording.discardLocal}</Button>
    </div>
  {:else if outcome.phase === 'done'}
    <h2 bind:this={heading} id="access-outcome-title" tabindex="-1" class="flex scroll-mt-24 items-center gap-2 text-base font-semibold tracking-tight outline-none">
      <CircleCheck class="size-4 shrink-0 text-success-text" aria-hidden="true" />{outcome.title}
    </h2>
    {#if outcome.note}<p class="text-muted-foreground">{outcome.note}</p>{/if}
    <details class="space-y-2">
      <summary class="w-fit cursor-pointer rounded text-xs font-medium outline-none focus-visible:ring-2 focus-visible:ring-ring">Confirmation details</summary>
      <p class="text-muted-foreground">{outcome.message}</p>
    </details>
    <Button busy={app.working('access-reread')} onclick={reread}>{outcome.reread}<ArrowRight aria-hidden="true" /></Button>
  {:else}
    <h2 bind:this={heading} id="access-outcome-title" tabindex="-1" class="scroll-mt-24 text-base font-semibold tracking-tight outline-none">{outcome.title}</h2>
    <p class="text-muted-foreground">{outcome.body}</p>
    <Button busy={app.working('access-reread')} onclick={reread}>{outcome.reread}</Button>
  {/if}
</section>
