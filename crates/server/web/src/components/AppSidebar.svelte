<script lang="ts">
  import AccountDetails from './AccountDetails.svelte';
  import {Server, IdCard, LayoutDashboard, BookOpen, KeyRound, ListChecks, ScrollText, Settings, Globe, Building2,
    LogOut, Ellipsis, Copy, Check, X, PanelLeftClose, PanelLeftOpen, ArrowUpCircle, UserRoundKey} from '@lucide/svelte';
  import Menu from '../lib/ui/Menu.svelte';
  import MenuItem from '../lib/ui/MenuItem.svelte';
  import Logo from './Logo.svelte';
  import PixelArt from './PixelArt.svelte';
  import {app} from '../lib/app.svelte';
  import {isInstanceView} from '../lib/instanceViews.js';
  import {viewLifetime} from '../lib/viewLifecycle.js';
  import {stamp, relative} from '../lib/notify.svelte';
  import type {View} from '../lib/types';

  let {compact = false, pixelLogo = $bindable(false), ontoggle, onclose}: {
    compact?: boolean; pixelLogo?: boolean; ontoggle?: () => void; onclose?: () => void;
  } = $props();
  const scoped = viewLifetime(app);
  const workspaceNav: {view: View; label: string; icon: typeof LayoutDashboard}[] = [
    {view: 'overview', label: 'Overview', icon: LayoutDashboard},
    {view: 'context', label: 'Context', icon: BookOpen},
    {view: 'guidance', label: 'Guidance', icon: ScrollText},
    {view: 'reported', label: 'Reported work', icon: ListChecks},
    {view: 'access', label: 'Clients & access', icon: KeyRound},
    {view: 'settings', label: 'Settings', icon: Settings},
  ];
  const identity = $derived(app.session?.identity);
  const discord = $derived(app.session?.discord);
  const displayName = $derived(discord?.name || identity?.principal_name || '');
  let failedAvatar = $state(false);
  $effect(() => { if (!discord?.avatar) failedAvatar = false; });
  let accountOpen = $state(false);
  let detailsOpen = $state(false);
  let copied = $state<boolean | undefined>();
  $effect(() => { if (!accountOpen) copied = undefined; });
  const role = $derived(discord?.member ? 'Workspace member' : identity?.scope.kind === 'instance' ? 'Instance admin' : `Workspace ${identity?.scope.role ?? ''}`);
  const initials = $derived((displayName.trim() || '?').split(/\s+/).slice(0, 2).map(part => Array.from(part)[0]).join('').toUpperCase());
  const control = 'grid size-9 shrink-0 cursor-pointer place-items-center rounded-lg text-muted-foreground outline-none hover:bg-sidebar-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring';

  function go(view: View) {
    // Close the modal first so the editor's guard or a confirmation is visible.
    onclose?.();
    void app.requestView(view);
  }

  function signOut(close: () => void) {
    close();
    onclose?.();
    void app.run(() => app.signOut(), 'signout');
  }

  async function copyId(id: string) {
    const visit = scoped();
    const ok = await visit.copyText(id);
    visit.effect(() => { if (accountOpen) copied = ok; });
  }
</script>

{#snippet destination(view: View, label: string, Icon: typeof LayoutDashboard)}
  <button type="button" aria-current={app.view === view ? 'page' : undefined} onclick={() => go(view)}
    title={compact ? label : undefined}
    class={['group flex min-h-10 w-full cursor-pointer items-center gap-3.5 rounded-lg text-left text-sm text-sidebar-foreground/80 outline-none hover:bg-sidebar-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-[current=page]:bg-primary/10 aria-[current=page]:font-semibold aria-[current=page]:text-foreground max-lg:min-h-11',
      compact ? 'justify-center' : 'px-3']}>
    <Icon class="size-5 shrink-0 text-muted-foreground group-aria-[current=page]:text-primary-ink" aria-hidden="true" />
    <span class={compact ? 'sr-only' : ''}>{label}</span>
  </button>
{/snippet}

<div class="flex h-full flex-col bg-sidebar px-3 text-sidebar-foreground dark:bg-card">
  <div class={['flex h-14 shrink-0 items-center', compact ? 'justify-center' : 'justify-between pl-2']}>
    {#if !compact}
      <div class="flex items-center gap-2">
        <button type="button" class="relative grid size-8 cursor-pointer place-items-center rounded-md outline-none hover:text-primary-ink focus-visible:ring-2 focus-visible:ring-ring"
          aria-label="Pixel squid" aria-pressed={pixelLogo} onclick={() => pixelLogo = !pixelLogo}>
          {#if pixelLogo}
            <PixelArt class="pixel-squid size-6 text-primary-ink" />
            <svg class="bubbles pointer-events-none absolute -top-0.5 -right-0.5 size-3 text-primary-ink" aria-hidden="true" viewBox="0 0 12 12" fill="currentColor">
              <path d="M0 8h2v2H0zM5 4h3v3H5zM10 0h2v2h-2z"/>
            </svg>
          {:else}
            <Logo bare class="size-8" />
          {/if}
        </button>
        <span class="text-xl font-semibold tracking-tight">CCP</span>
      </div>
    {/if}
    {#if onclose}
      <button type="button" class={control} onclick={onclose} aria-label="Close navigation"><X class="size-5" /></button>
    {:else}
      {@const label = compact ? 'Expand sidebar' : 'Collapse sidebar'}
      <button type="button" class={control} onclick={ontoggle} aria-label={label} title={label}>
        {#if compact}<PanelLeftOpen class="size-[18px]" />{:else}<PanelLeftClose class="size-[18px]" />{/if}
      </button>
    {/if}
  </div>

  <nav aria-label="Main" class="min-h-0 flex-1 space-y-8 overflow-y-auto px-0.5 pt-6 pb-3">
    {#if app.workspace}
      <div role="group" aria-label="Workspace" class="grid gap-1">
        {#if !compact}
          <p class="truncate px-3 text-xs leading-9 font-medium text-muted-foreground" dir="auto">
            {onclose || isInstanceView(app.view) ? app.workspace.name : 'Workspace'}
          </p>
        {/if}
        {#each workspaceNav as item (item.view)}
          {@render destination(item.view, item.label, item.icon)}
        {/each}
        {#if !app.instanceScope}{@render destination('identity', 'Linked accounts', UserRoundKey)}{/if}
      </div>
    {/if}
    <div role="group" aria-label="Instance" class="grid gap-1">
      {#if !compact}<p class="flex min-h-9 items-center px-3 text-xs font-medium text-muted-foreground">Instance</p>{/if}
      {#if app.instanceScope}{@render destination('workspaces', 'Workspaces', Building2)}{/if}
      {@render destination('global-guidance', 'Global guidance', Globe)}
      {#if app.instanceScope}{@render destination('identity', 'Sign-in providers', UserRoundKey)}{/if}
      {#if app.instanceScope}{@render destination('server', 'Server details', Server)}{/if}
      {#if app.instanceScope && (app.serverUpdates || app.view === 'updates')}
        {@render destination('updates', 'Server updates', ArrowUpCircle)}
      {/if}
    </div>
  </nav>

  {#if identity}
    <div class="shrink-0 py-3">
      <Menu label="Account" bind:open={accountOpen} description={`${displayName}, ${role}`} side="top" class="w-64 max-w-[calc(100vw-3rem)]"
        triggerClass={`flex w-full items-center gap-2 rounded-lg py-2 text-left hover:bg-sidebar-accent aria-expanded:bg-sidebar-accent ${compact ? 'justify-center' : 'px-2'}`}>
        {#snippet trigger()}
          {#if discord?.avatar && !failedAvatar}
            <img alt="" src="/api/v1/admin/oauth/avatar" width="32" height="32" class="size-8 shrink-0 rounded-full" onerror={() => { failedAvatar = true; }} />
          {:else}
            <span class="flex size-8 shrink-0 items-center justify-center rounded-full bg-foreground/10 text-xs font-semibold">{initials}</span>
          {/if}
          {#if !compact}
            <span class="grid min-w-0 flex-1 gap-0.5 leading-tight">
              <bdi class="truncate text-sm font-medium">{displayName}</bdi>
              <span class="truncate text-xs text-muted-foreground">{role}</span>
            </span>
            <Ellipsis class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
          {/if}
        {/snippet}
        {#snippet children(close)}
          <div class="px-3 pt-2 pb-3 [overflow-wrap:anywhere]">
            <p class="text-sm font-medium"><bdi>{displayName}</bdi></p>
            <p class="mt-0.5 text-xs text-muted-foreground">{role}</p>
          </div>
          <dl class="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-3 gap-y-2 px-3 pb-3 text-xs">
            {#if identity.permissions}
              <dt class="text-muted-foreground">Access</dt>
              <dd class="text-right">{identity.permissions.length === 1 ? '1 action' : identity.permissions.length ? `${identity.permissions.length} actions` : 'Read only'}</dd>
            {/if}
            {#if discord?.member}
              <dt class="text-muted-foreground">Signed in with</dt><dd class="text-right">Discord</dd>
            {:else}
            <dt class="text-muted-foreground">Key</dt>
            <dd class="truncate text-right" title={identity.key_name}><bdi>{identity.key_name}</bdi>{identity.key_restricted ? ' (limited)' : ''}</dd>
            <dt class="text-muted-foreground">Key ID</dt>
            <dd class="flex justify-end">
              <button type="button" role="menuitem" tabindex="-1" title="Copy key ID. A shared key can be used by more than one person."
                aria-label={`Copy key ID ${identity.key_id}`} onclick={() => void copyId(identity.key_id)}
                class="-my-1 -mr-1 flex cursor-pointer items-center gap-1.5 rounded p-1 font-mono text-[11px] outline-none hover:bg-accent focus-visible:bg-accent">
                {identity.key_id.slice(0, 8)}…{identity.key_id.slice(-4)}
                {#if copied}<Check class="size-3 text-success-text" aria-hidden="true" />{:else}<Copy class="size-3 text-muted-foreground" aria-hidden="true" />{/if}
              </button>
            </dd>
            {/if}
            {#if app.session}
              <dt class="text-muted-foreground">{app.session.idle_timeout_seconds ? 'Idle timeout' : 'Session'}</dt>
              <dd class="text-right">
                <time datetime={new Date(app.session.expires_at * 1000).toISOString()} title={stamp(app.session.expires_at)}>
                  {#if app.session.idle_timeout_seconds}{app.session.idle_timeout_seconds / 3600} hours{:else}Ends {relative(app.session.expires_at)}{/if}
                </time>
              </dd>
            {/if}
          </dl>
          {#if copied === false}
            <p role="status" class="px-3 pb-2 text-xs">Copy manually <code class="block font-mono break-all select-all">{identity.key_id}</code></p>
          {:else if copied}
            <span role="status" class="sr-only">Key ID copied</span>
          {/if}
          <MenuItem onselect={() => { close(); detailsOpen = true; }}><IdCard /> Account details</MenuItem>
          <MenuItem onselect={() => { close(); go('identity'); }}><UserRoundKey /> Linked accounts</MenuItem>
          <MenuItem onselect={() => signOut(close)}><LogOut /> Sign out</MenuItem>
        {/snippet}
      </Menu>
      {#if app.session && detailsOpen}
        <AccountDetails bind:open={detailsOpen} session={app.session} />
      {/if}
    </div>
  {/if}
</div>

<style>
  .bubbles { opacity: 0; }
  @media (prefers-reduced-motion: no-preference) {
    :global(.pixel-squid) { animation: pop 420ms steps(6) both; }
    .bubbles { animation: bubbles 750ms steps(9) both; }
    @keyframes pop {
      0% { transform: translateY(3px); }
      45% { transform: translateY(-4px); }
      100% { transform: translateY(0); }
    }
    @keyframes bubbles {
      0% { opacity: 0; transform: translate(-4px, 8px); }
      25%, 65% { opacity: 1; }
      100% { opacity: 0; transform: translate(3px, -9px); }
    }
  }
</style>
