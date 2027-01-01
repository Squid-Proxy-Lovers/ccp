<script lang="ts">
  import {tick} from 'svelte';
  import {MediaQuery} from 'svelte/reactivity';
  import AppSidebar from './components/AppSidebar.svelte';
  import SiteHeader from './components/SiteHeader.svelte';
  import Toaster from './components/Toaster.svelte';
  import UpdateNotice from './components/UpdateNotice.svelte';
  import LoginView from './components/LoginView.svelte';
  import RetainedAccess from './components/RetainedAccess.svelte';
  import SavedDrafts from './components/SavedDrafts.svelte';
  import LockedView from './components/LockedView.svelte';
  import ShellSkeleton from './components/ShellSkeleton.svelte';
  import ConfirmHost from './lib/ui/ConfirmHost.svelte';
  import Overview from './views/Overview.svelte';
  import Context from './views/Context.svelte';
  import Access from './views/Access.svelte';
  import Reported from './views/Reported.svelte';
  import Guidance from './views/Guidance.svelte';
  import Settings from './views/Settings.svelte';
  import ServerDetails from './views/ServerDetails.svelte';
  import Updates from './views/Updates.svelte';
  import Identity from './views/Identity.svelte';
  import Workspaces from './views/Workspaces.svelte';
  import NoWorkspace from './views/NoWorkspace.svelte';
  import DeletionTracker from './views/DeletionTracker.svelte';
  import {app} from './lib/app.svelte';
  import {theme} from './lib/theme.svelte';
  import {watchActivity} from './lib/sessionActivity.js';
  import {focusHandoffKey} from './lib/focusHandoff.js';

  // Initial and pointer navigation hand focus to the title for screen readers.
  // Only keyboard navigation needs a visual indicator around that heading.
  let keyboard = $state(false);
  let drawer = $state(false);
  let drawerDialog: HTMLDialogElement | undefined = $state();
  const desktop = new MediaQuery('(min-width: 64rem)');
  let compact = $state(false);
  let pixelLogo = $state(false);
  void theme;
  void app.boot();

  $effect(() => {
    const session = app.session;
    if (!session?.idle_timeout_seconds || app.locked) return;
    return watchActivity(window, document, () => app.reportActivity(session));
  });

  $effect(() => {
    const session = app.session;
    if (!session || app.locked || !Number.isSafeInteger(session.expires_at)) return;
    // Another tab may have moved the deadline. Only the server can confirm expiry.
    const delay = Math.max(0, session.expires_at * 1000 - Date.now() + 1000);
    const timer = setTimeout(() => {
      if (app.session === session && !app.locked) void app.verify().catch(() => {});
    }, delay);
    return () => clearTimeout(timer);
  });

  // Focus handoff: after any view, workspace, sign-in or lock change, move
  // focus to the new view's title so keyboard users keep their place. Tracking
  // `activating` means the run that lands when ShellSkeleton gives way to the
  // real shell (it has no #page-title) also refocuses, instead of only the run
  // that entered the activating state.
  let previous = '';
  $effect(() => {
    const key = focusHandoffKey(app.session, app.locked, app.activating, app.workspace?.id, app.view, app.sessionEpoch);
    if (key === previous || !app.booted) return;
    const first = previous === '';
    previous = key;
    if (first && !app.session) return;
    if (app.activating) return;
    // A mobile drawer left open from a prior session would otherwise still be
    // modal here, and an inert #page-title cannot take focus.
    drawer = false;
    void tick().then(() => document.getElementById('page-title')?.focus({preventScroll: false}));
  });
  $effect(() => {
    if (desktop.current) drawer = false;
    if (!drawerDialog) return;
    if (drawer && !drawerDialog.open) drawerDialog.showModal();
    else if (!drawer && drawerDialog.open) drawerDialog.close();
  });

  function refresh() {
    void app.run(() => app.refreshView(), 'refresh');
  }

</script>

<svelte:window onkeydown={() => keyboard = true} onpointerdown={() => keyboard = false} />

{#if app.locked}
  <LockedView />
{:else if app.activating}
  <ShellSkeleton {compact} />
{:else if !app.booted && !app.session}
  <div class="min-h-svh" role="status" aria-busy="true"><span class="sr-only">Loading</span></div>
{:else if !app.session}
  <LoginView />
{:else}
  <a href="#page-title" class="sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-50 focus:rounded-md focus:bg-background focus:px-3 focus:py-2 focus:ring-2 focus:ring-ring">Skip to content</a>
  <div class="flex min-h-svh bg-background">
    <aside class={['sticky top-0 z-40 hidden h-dvh shrink-0 lg:block', compact ? 'w-[4.5rem]' : 'w-60']}>
      <AppSidebar {compact} bind:pixelLogo ontoggle={() => (compact = !compact)} />
    </aside>
    <dialog bind:this={drawerDialog} onclose={() => (drawer = false)} aria-label="Navigation" closedby="any"
      class="m-0 h-dvh max-h-dvh w-72 max-w-[88vw] bg-sidebar p-0 text-foreground backdrop:bg-black/50 lg:hidden">
      {#if drawer}<AppSidebar bind:pixelLogo onclose={() => (drawer = false)} />{/if}
    </dialog>
    <div class="panel-column flex min-w-0 flex-1 flex-col" data-keyboard={keyboard || undefined}>
      <SiteHeader onmenu={() => (drawer = true)} onrefresh={refresh} />
      <main class="panel-frame flex-1 py-4 md:py-6 lg:pb-8">
        <RetainedAccess class="mb-6" />
        <DeletionTracker class="mb-6" />
        <SavedDrafts />
        {#key `${app.workspace?.id ?? ''}:${app.view}:${app.refreshTick}`}
          {#if app.view === 'workspaces'}<Workspaces />
          {:else if app.view === 'global-guidance'}<Guidance global />
          {:else if app.view === 'updates'}<Updates />
          {:else if app.view === 'server' && app.instanceScope}<ServerDetails />
          {:else if app.view === 'identity'}<Identity />
          {:else if !app.workspace}<NoWorkspace />
          {:else if app.view === 'overview'}<Overview />
          {:else if app.view === 'context'}<Context />
          {:else if app.view === 'access'}<Access />
          {:else if app.view === 'reported'}<Reported />
          {:else if app.view === 'guidance'}<Guidance />
          {:else if app.view === 'settings'}<Settings />{/if}
        {/key}
      </main>
    </div>
  </div>
  {#if app.instanceScope}
    {#key app.sessionEpoch}<UpdateNotice {drawer} />{/key}
  {/if}
{/if}
<Toaster />
<ConfirmHost />
