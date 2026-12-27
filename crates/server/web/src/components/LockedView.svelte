<script lang="ts">
  import {tick} from 'svelte';
  import {ChevronDown, CircleUserRound, Copy, LogIn} from '@lucide/svelte';
  import Button from '../lib/ui/Button.svelte';
  import LoginView from './LoginView.svelte';
  import Secret from '../lib/ui/Secret.svelte';
  import Textarea from '../lib/ui/Textarea.svelte';
  import RetainedAccess from './RetainedAccess.svelte';
  import SessionRecovery from './SessionRecovery.svelte';
  import Appearance from './Appearance.svelte';
  import StageShader from './StageShader.svelte';
  import Logo from './Logo.svelte';
  import Wordmark from './Wordmark.svelte';
  import Popover from '../lib/ui/Popover.svelte';
  import {deletionTitle, tracked} from '../views/settings/deletion';
  import WorkspaceAvatar from './WorkspaceAvatar.svelte';
  import DeletionTracker from '../views/DeletionTracker.svelte';
  import {app} from '../lib/app.svelte';
  import {draftReview} from '../lib/drafts.js';
  import {ownerKeyReminder} from '../lib/sessionRequests.js';
  import {viewLifetime} from '../lib/viewLifecycle.js';

  const scoped = viewLifetime(app);
  const recovery = $derived(app.canResumeDrafts ? draftReview(app.draft, app.drafts) : app.recoveryText());
  const ownerKey = $derived(app.createdWorkspace);
  const reason = $derived(!ownerKey && app.lockMessage === ownerKeyReminder ? 'Workspace created.' : app.lockMessage);
  const accessSecret = $derived(app.accessSecret);
  const identity = $derived(app.session?.identity);
  const role = $derived(app.session?.discord?.member ? 'Workspace member' : identity?.scope.kind === 'instance' ? 'Instance admin' : `Workspace ${identity?.scope.role ?? ''}`);
  const workspaceId = $derived(identity?.scope.kind === 'workspace' ? identity.scope.workspace_id : undefined);
  const workspace = $derived(app.workspace?.id === workspaceId ? app.workspace : null);
  const deletion = $derived(tracked(scoped()));
  const deletionOnly = $derived(Boolean(deletion && app.canSignInAgain));
  const title = $derived.by(() => {
    if (app.waitingForWorkspaceCreate) return 'Finishing up';
    if (app.canResumeDrafts) return 'Resume your draft';
    if (deletionOnly && deletion) return deletionTitle(deletion.receipt);
    if (ownerKey) return 'Save your owner key';
    if (accessSecret) return accessSecret.kind === 'enrollment_link' ? 'Save your link' : 'Save your key';
    if (app.recoveryRequest) return 'Check your request';
    return 'Sign in again';
  });

  async function dismissKey() {
    const visit = scoped();
    app.createdWorkspace = null;
    await tick();
    visit.effect(() => document.getElementById('page-title')?.focus());
  }

  async function copyRecovery() {
    const visit = scoped();
    if (!await visit.copyText(recovery)) {
      visit.effect(() => {
        const field = document.getElementById('recovery');
        if (field instanceof HTMLTextAreaElement) {
          field.focus();
          field.select();
        }
      });
    }
  }
</script>

{#snippet leave()}
  <LoginView inline placeholder="Instance admin key" />
{/snippet}

{#snippet localCopy()}
  <Textarea id="recovery" aria-label={app.recoveryRequest ? 'Local work and original request' : 'Saved draft'}
    readonly value={recovery} rows={5}
    class={['min-w-0 resize-none border-0! bg-transparent! px-0 leading-relaxed shadow-none!', app.recoveryRequest && 'font-mono text-xs']} />
  <Button variant="outline" class="h-10 w-full" onclick={copyRecovery}>
    <Copy aria-hidden="true" /> {app.canResumeDrafts ? 'Copy draft' : 'Copy local work'}
  </Button>
{/snippet}

<div class="relative isolate flex min-h-svh flex-col bg-background">
  <StageShader variant="tide" class="pointer-events-none absolute inset-x-0 bottom-0 -z-10" />
  <header class="flex items-center justify-between gap-3 px-6 py-4 sm:px-9 sm:py-6">
    <p class="min-w-0 text-sm leading-tight tracking-tight sm:text-base"><Wordmark /></p>
    <div class="flex items-center gap-1 sm:gap-2">
      {#if identity}
        <Popover label="Previous session" class="w-72 max-w-[calc(100vw-5rem)]"
          triggerClass="grid size-8 place-items-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground aria-expanded:bg-accent">
          {#snippet trigger()}<CircleUserRound class="size-4" aria-hidden="true" />{/snippet}
          {#snippet children()}
            <div class="space-y-3 text-sm text-muted-foreground [overflow-wrap:anywhere]">
              <div class="flex items-center gap-2">
                {#if workspaceId}<WorkspaceAvatar id={workspaceId} class="size-7" />{/if}
                <div class="min-w-0">
                  <p class="font-medium text-foreground"><bdi>{identity.principal_name}</bdi></p>
                  <p class="text-xs">{role}{#if workspace} in <bdi>{workspace.name}</bdi>{/if}</p>
                </div>
              </div>
              <p>{reason}</p>
              <p class="font-mono text-xs">{location.host}</p>
            </div>
          {/snippet}
        </Popover>
      {/if}
      <Appearance />
    </div>
  </header>
  <main class="mx-auto w-full max-w-[27rem] px-6 pt-[max(1.5rem,50svh-17rem)] pb-20 [overflow-wrap:anywhere]">
    <Logo bare closed class="mx-auto mb-6 size-16 text-foreground sm:size-20" />
    <h1 id="page-title" tabindex="-1" class="mx-auto w-fit rounded text-center text-[clamp(1.625rem,8.3vw,2.25rem)] leading-[1.12] font-medium tracking-[-0.032em] text-balance outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-4 focus-visible:ring-offset-background">
      {title}
    </h1>

    {#if app.waitingForWorkspaceCreate}
      <p role="status" class="mt-2 text-center text-sm text-muted-foreground">{app.accessWrites > 0 ? 'Waiting for the access action to finish.' : 'Waiting for the workspace create to finish.'}</p>
    {:else if app.canResumeDrafts}
      <SessionRecovery note="Saved until you close or reload this tab." label="Review draft">
        {#snippet action()}
          <LoginView inline placeholder="Your original admin key" />
        {/snippet}
        {@render localCopy()}
        <Button variant="ghost" class="h-11 w-full text-destructive hover:text-destructive"
          disabled={app.waitingForWorkspaceCreate} onclick={() => app.discardAndSignIn()}>
          Discard and sign in <LogIn aria-hidden="true" />
        </Button>
      </SessionRecovery>
      <DeletionTracker />
    {:else if deletionOnly}
      <DeletionTracker action={leave} />
    {:else if app.canSignInAgain}
      <p id="key-hint" role="alert" class="mt-2 text-center text-[15px] leading-6 text-balance text-muted-foreground">{reason}</p>
      {#if app.session?.discord}
        <Button class="mt-6 h-11 w-full" onclick={() => app.discardAndSignIn()}>Return to sign in <LogIn aria-hidden="true" /></Button>
      {:else}
        <LoginView inline placeholder="Admin key" />
      {/if}
    {:else}
      <div class="mt-6 grid min-w-0 grid-cols-1 gap-4 text-sm">
        <RetainedAccess />
        {#if ownerKey}
          <Secret title={`Workspace owner key for ${ownerKey.workspace_id}`} value={ownerKey.owner_key} ondismiss={dismissKey} plain />
        {/if}
        {#if recovery}
          {#if app.lockAdvice}<p class="text-center text-balance text-muted-foreground">{app.lockAdvice}</p>{/if}
          {#if app.recoveryRequest}
            <details class="group">
              <summary class="mx-auto flex min-h-10 w-fit cursor-pointer list-none items-center gap-2 rounded outline-none focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
                Original request <ChevronDown class="size-4 group-open:rotate-180" aria-hidden="true" />
              </summary>
              <div class="grid grid-cols-1 gap-2">{@render localCopy()}</div>
            </details>
          {:else}
            {@render localCopy()}
          {/if}
        {/if}
        <DeletionTracker />
        <Button variant="ghost" class="h-11 w-full text-destructive hover:text-destructive"
          disabled={app.waitingForWorkspaceCreate} onclick={() => app.discardAndSignIn()}>
          Discard and sign in <LogIn aria-hidden="true" />
        </Button>
      </div>
    {/if}
  </main>
</div>
