<script lang="ts">
  // The browser only prepares instructions. The client performs enrollment.
  import {onMount, tick, untrack} from 'svelte';
  import {ArrowRight, ChevronDown, CircleAlert, Download, Link2, X} from '@lucide/svelte';
  import GuideLink from './GuideLink.svelte';
  import StageFrame from './StageFrame.svelte';
  import WorkspaceAvatar from './WorkspaceAvatar.svelte';
  import EnrollmentLinkCard from './EnrollmentLinkCard.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Command from '../lib/ui/Command.svelte';
  import Input from '../lib/ui/Input.svelte';
  import {EnrollmentLinkError, enrollmentUri, parseEnrollmentLink, watchJoinLinks} from '../lib/enrollment_link.js';
  import {displayLinkName} from '../lib/link_issuance.js';

  type Invitation = ReturnType<typeof parseEnrollmentLink>;
  let {initialLink, initialError = ''}: {initialLink: Invitation | null; initialError?: string} = $props();
  let link = $state.raw(untrack(() => initialLink));
  let error = $state(untrack(() => initialError));
  let pasted = $state('');
  let field = $state<HTMLInputElement | null>(null);
  const name = $derived(link ? displayLinkName(link.workspace_name) : '');
  const action = 'inline-flex min-h-10 items-center gap-2 rounded outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring';
  const summary = 'group flex min-h-10 w-fit cursor-pointer list-none items-center gap-2 rounded text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden';

  async function show(next: Invitation | null, message = '') {
    pasted = '';
    link = next;
    error = message;
    await tick();
    if (next) document.getElementById('join-title')?.focus();
    else field?.focus();
  }

  function preview(event: SubmitEvent) {
    event.preventDefault();
    try {
      return show(parseEnrollmentLink(pasted));
    } catch (failure) {
      error = failure instanceof EnrollmentLinkError ? failure.message : 'Invalid enrollment link.';
      field?.focus();
      field?.select();
    }
  }

  onMount(() => watchJoinLinks(location, history, window, show));
</script>

<svelte:head><title>{link ? `Join ${name} · CCP` : 'Join a workspace · CCP'}</title></svelte:head>
<StageFrame>
  <main class="mx-auto my-auto w-full max-w-[26rem] py-10 sm:py-14">
    {#if link}
      {#key link}
        <div class="flex items-start justify-between gap-4">
          <h1 id="join-title" tabindex="-1" class="min-w-0 stage-heading outline-none [overflow-wrap:anywhere]">
            Join <bdi>{name}</bdi>
          </h1>
          <WorkspaceAvatar id={link.workspace_id} class="mt-0.5 size-9 sm:size-12" />
        </div>
        <details class="mt-1">
          <summary class={summary}>
            <span class="min-w-0 font-mono text-xs [overflow-wrap:anywhere]">{new URL(link.https_origin).host}</span>
            <ChevronDown class="size-3.5 shrink-0 group-open:rotate-180" aria-hidden="true" />
          </summary>
          <div class="grid gap-1 pb-2 text-sm text-muted-foreground">
            <p>Workspace ID from the invitation</p>
            <code class="select-all text-xs text-foreground [overflow-wrap:anywhere]">{link.workspace_id}</code>
          </div>
        </details>
        <div class="mt-6">
          <EnrollmentLinkCard variant="join" value={enrollmentUri(link)} />
        </div>
      {/key}
    {:else}
      <h1 id="join-title" tabindex="-1" class="stage-heading outline-none">Join a workspace</h1>
      <p id="join-hint" class="mt-2 text-pretty text-muted-foreground">Paste the full enrollment link from your workspace admin.</p>
      <form class="mt-8 grid grid-cols-1 gap-6" onsubmit={preview}>
        <div class="grid gap-2">
          <label for="join-link" class="sr-only">Enrollment link</label>
          <div class="relative">
            <Link2 class="pointer-events-none absolute top-1/2 left-3.5 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden="true" />
            <Input id="join-link" type="password" bind:value={pasted} bind:ref={field} required autocomplete="off" spellcheck={false}
              placeholder="https://…/join#…" class="h-12 pl-10 font-mono text-base placeholder:text-muted-foreground focus-visible:ring-1!"
              oninput={() => { error = ''; }} aria-invalid={error ? true : undefined} aria-describedby={error ? 'join-error' : 'join-hint'} />
          </div>
          {#if error}
            <p id="join-error" role="alert" class="flex items-start gap-2 text-sm text-destructive">
              <CircleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />{error}
            </p>
          {/if}
        </div>
        <Button type="submit" class="h-11 w-full">Get join command <ArrowRight aria-hidden="true" /></Button>
      </form>
    {/if}
    {#if !link}
      <details class="mt-4">
        <summary class={summary}>Use the terminal directly <ChevronDown class="size-3.5 group-open:rotate-180" aria-hidden="true" /></summary>
        <Command command="ccp enroll" />
        <p class="mt-2 text-sm text-muted-foreground">Paste the full link at the hidden prompt.</p>
      </details>
    {/if}
  </main>

  <footer class="flex flex-wrap items-center justify-between gap-x-3 text-sm text-muted-foreground">
    <a class={action} href="https://github.com/Squid-Proxy-Lovers/ccp/releases/latest" target="_blank" rel="noreferrer noopener">
      <Download class={['size-4', link && 'max-[23rem]:hidden']} aria-hidden="true" /> Download CCP
    </a>
    <div class="flex items-center gap-3 sm:gap-5">
      <GuideLink topic="join" />
      {#if link}
        <button type="button" class={[action, 'cursor-pointer']} onclick={() => void show(null)}>
          <X class="hidden size-4 min-[23rem]:block" aria-hidden="true" /> Clear link
        </button>
      {/if}
    </div>
  </footer>
</StageFrame>
