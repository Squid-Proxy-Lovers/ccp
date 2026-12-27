<script lang="ts">
  import {onDestroy, onMount, tick} from 'svelte';
  import {ArrowUpRight, Check, ChevronDown, Copy, Link2, Settings2} from '@lucide/svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import DiscordMark from '../components/DiscordMark.svelte';
  import PixelArt from '../components/PixelArt.svelte';
  import Alert from '../lib/ui/Alert.svelte';
  import Button from '../lib/ui/Button.svelte';
  import {app as panelApp} from '../lib/app.svelte';
  import {mountedView, reloadView} from '../lib/viewLifecycle.js';
  import {ReadTask} from '../lib/readTask.js';
  import {oauthPath, providers, startProvider} from '../lib/oauth.js';
  import RoleRules from './identity/RoleRules.svelte';
  import type {Settings} from './identity/roles';
  import ProviderForm from './identity/ProviderForm.svelte';

  type Provider = keyof typeof providers;
  interface Signup {provider_id: string; open: boolean; invitation: string | null}
  interface AccountProvider {
    signup?: Signup | null;
    provider: Provider;
    tenant: string;
    available: boolean;
    enabled: boolean;
    configuration: {id: string; callback: string; client_id: string; here: boolean; roles?: Settings | null} | null;
    link: {id: string; subject: string} | null;
  }
  interface Account {direct: boolean; supported: boolean; providers: AccountProvider[]}
  const app = mountedView(panelApp);
  const reader = new ReadTask(app);
  const names = Object.keys(providers) as Provider[];
  let account = $state.raw<Account | null>(null);
  let failed = $state(false);
  let managed = $state<Provider | null>(null);
  let expanded = $state<Provider | null>(null);
  // Workspace responses omit providers that are unavailable at this address.
  const rows = $derived(names.map(provider => ({provider, item: account?.providers.find(p => p.provider === provider)})));
  const setup = $derived(app.instanceScope && account?.direct);
  const discord = $derived(rows.find(row => row.provider === 'discord')?.item);
  const member = $derived(app.session?.discord?.member);
  const links = $derived(setup || member ? rows.filter(({item}) => item?.available || item?.link) : rows);

  let copied = $state('');
  let copyTimer = 0;
  onDestroy(() => clearTimeout(copyTimer));

  async function copyCallback(callback: string) {
    try {
      await navigator.clipboard.writeText(callback);
      app.effect(() => {
        clearTimeout(copyTimer);
        copied = callback;
        copyTimer = window.setTimeout(() => { copied = ''; }, 1600);
      });
    } catch {
      copied = '';
      app.notice('Clipboard unavailable. Select the callback URL and copy it manually.', 'warning');
    }
  }

  async function toggleSetup(provider: Provider) {
    if (app.busy) return;
    expanded = expanded === provider ? null : provider;
    const target = provider + (expanded ? '-client' : '-setup');
    await tick();
    app.effect(() => document.getElementById(target)?.focus());
  }

  async function load() {
    await reader.run(scope => scope.read<Account>(oauthPath + 'account'), {
      receive: result => { account = result; failed = false; },
      error: () => { failed = true; account = null; },
    });
  }
  reloadView(app, load);
  onMount(() => { void load(); });

  async function saveRoles(body: Record<string, unknown>) {
    let error = 'Save unconfirmed. Refresh the provider settings before trying again.';
    await app.run(async () => {
      try {
        await app.request(oauthPath + 'roles', body);
      } catch (cause) {
        if ((cause as {status?: number})?.status === 409) error = 'Another admin changed these rules. Close and refresh before editing.';
        return;
      }
      error = '';
      app.notice('Discord role rules saved.', 'success');
      await load();
    }, 'identity-change');
    return error;
  }

  function registration(signup: Signup, tenant: string) {
    const scope = app.session?.identity.scope;
    const workspace = app.workspace;
    if (!workspace || workspace.id !== scope?.workspace_id || scope.role !== 'owner' || !account?.direct) return;
    const close = signup.invitation;
    void app.run(async () => {
      const approved = await app.confirmAction({
        title: close ? 'Close Discord registration?' : 'Open Discord registration?',
        body: close ? 'Existing members can still sign in. New accounts will no longer be created automatically.'
          : 'Eligible members of this Discord server will be able to read workspace content and access details. You can change their permissions in Clients & access.',
        details: [{label: 'Workspace', value: workspace.name}, {label: 'Server ID', value: tenant, identifier: true}],
        confirm: close ? 'Close registration' : 'Open registration',
      });
      if (!approved) return;
      try {
        await app.request(oauthPath + 'signup', {provider_id: signup.provider_id, workspace_id: workspace.id, tenant, close});
        app.notice(close ? 'Discord registration closed.' : 'Discord registration open.', 'success');
      } catch {
        app.notice('Registration change unconfirmed. Check the current setting before trying again.', 'warning');
      }
      await load();
    }, 'identity-change');
  }

  function change(provider: Provider, action: 'configure' | 'enable' | 'unlink' | 'remove', body: Record<string, string>) {
    void app.run(async () => {
      const name = providers[provider];
      if (action === 'unlink' || action === 'remove') {
        const all = action === 'remove';
        const approved = await app.confirmAction({
          title: all ? 'Remove ' + name + ' sign-in?' : 'Unlink ' + name + '?',
          body: all ? 'This closes registration and removes the provider setup and every ' + name + ' link on this instance. All sessions using it will end. Admin keys remain valid.'
            : 'This ends sessions using this link. Keep your admin key to sign in again.',
          confirm: all ? 'Remove provider' : 'Unlink account', destructive: true,
        });
        if (!approved) return;
      }
      try {
        await app.request(oauthPath + action, body);
        expanded = null;
        managed = null;
        app.notice(name + ' ' + ({configure: 'saved. Test the connection before enabling sign-in.', enable: 'sign-in enabled.',
          unlink: 'account unlinked.', remove: 'sign-in removed.'})[action], 'success');
      } catch {
        app.notice('Change unconfirmed. Check the setup and current links before trying again.', 'warning');
      }
      await load();
    }, 'identity-change');
  }

  function start(provider: Provider, intent: 'link' | 'test') {
    void app.run(() => startProvider(app, provider, intent), 'identity-' + provider);
  }
</script>

{#snippet providerMark(provider: Provider)}
  <span class={['grid size-9 shrink-0 place-items-center rounded-xl', provider === 'discord'
    ? 'bg-indigo-500/10 text-indigo-600 dark:text-indigo-300' : 'bg-emerald-500/10 text-emerald-700 dark:text-emerald-300']}>
    {#if provider === 'discord'}<DiscordMark />{:else}<PixelArt icon="channel" class="w-4" />{/if}
  </span>
{/snippet}

<div class="@container/providers max-w-2xl page-stack [overflow-wrap:anywhere]">
  <PageHeader title={app.instanceScope ? 'Sign-in providers' : 'Linked accounts'}
    description={app.instanceScope ? 'Sign-in applies to all workspaces. Keep your admin key for recovery.'
      : member ? 'You sign in with Discord. Your workspace owner manages access.' : 'Your key sets the access limit. Keep it for recovery.'} />
  {#if failed}
    <Alert tone="destructive" title="Could not load sign-in options" live>
      {#snippet action()}<Button variant="outline" size="sm" busy={app.working('identity-retry')} onclick={() => app.run(load, 'identity-retry')}>Retry</Button>{/snippet}
    </Alert>
  {:else if !account}
    <p role="status">Loading sign-in options…</p>
  {:else}
    {#if !account.direct && !member}
      <Alert title="Sign in with your admin key to make changes">Sign out first, then enter the same key to manage sign-in methods.</Alert>
    {/if}
    {#if setup}
      <section class="space-y-4">
        <h2 class="sr-only">Instance setup</h2>
        {#if !account.supported}
          <Alert title="Private credential storage unavailable">Provider setup requires a Unix server.</Alert>
        {:else}
          <div class="grid gap-5">
            {#each rows as {provider, item} (provider)}
              {@const config = item?.configuration}
              {@const callback = config?.callback ?? location.origin + oauthPath + 'callback/' + provider}
              {@const details = config ? managed === provider : expanded === provider}
              {@const manageLabel = item?.enabled ? 'Manage' : 'Finish setup'}
              <article class="min-w-0 space-y-4 text-sm">
                <div class="grid grid-cols-[auto_minmax(0,1fr)_auto_auto] items-center gap-2 @min-[25rem]/providers:gap-3">
                  {@render providerMark(provider)}
                  <div>
                    <h3 class="text-base font-semibold tracking-tight">{providers[provider]}</h3>
                    <p class={['text-[13px] leading-5', item?.enabled ? 'text-success-text' : 'text-muted-foreground']}>
                      {item?.enabled ? 'Enabled' : config ? 'Saved but off' : 'Not configured'}
                    </p>
                  </div>
                  {#if config}
                    {#if provider === 'discord' && config.here && item && config.roles}
                      <div class="col-start-3">
                        {#key config.id + config.roles.revision}
                          <RoleRules settings={config.roles} guild={item.tenant} busy={app.busy}
                            save={(policy, tenant) => saveRoles({id: config.id, revision: config.roles?.revision, tenant, policy})} />
                        {/key}
                      </div>
                    {/if}
                    <Button size="sm" class="col-start-4 min-h-10" variant="ghost"
                      aria-expanded={details} title={manageLabel} disabled={app.busy}
                      aria-label={manageLabel + (item?.enabled ? ' ' : ' for ') + providers[provider]}
                      onclick={() => managed = details ? null : provider}>
                      <Settings2 class="@min-[22rem]/providers:hidden" aria-hidden="true" />
                      <span class="hidden @min-[22rem]/providers:inline">{manageLabel}</span>
                      <ChevronDown class={['hidden @min-[22rem]/providers:inline', details && 'rotate-180']} aria-hidden="true" />
                    </Button>
                  {:else if !details}
                    <Button id={provider + '-setup'} variant="outline" size="sm" class="col-start-4 min-h-10" disabled={app.busy}
                      onclick={() => toggleSetup(provider)}>Set up {providers[provider]}</Button>
                  {/if}
                </div>
                {#if details}
                  <div class="min-w-0 space-y-4 @min-[25rem]/providers:pl-12">
                    <div class="space-y-2">
                      <p class="font-medium">Callback URL</p>
                      <div class="flex min-h-10 items-center gap-2 rounded-lg bg-muted/60 pr-1 pl-3">
                        <code class="min-w-0 flex-1 text-[13px] leading-5 select-all">
                          {#each callback.split('/') as segment, i}{#if i > 0}/{/if}{#if i > 2}<wbr />{/if}{segment}{/each}
                        </code>
                        <Button variant="ghost" size="sm" aria-label={'Copy ' + providers[provider] + ' callback URL'}
                          onclick={() => copyCallback(callback)}>
                          {#if copied === callback}<Check aria-hidden="true" />{:else}<Copy aria-hidden="true" />{/if}
                          <span class="hidden sm:inline">{copied === callback ? 'Copied' : 'Copy'}</span>
                        </Button>
                      </div>
                      <span role="status" class="sr-only">{copied === callback ? providers[provider] + ' callback URL copied.' : ''}</span>
                      {#if !config}
                        <p class="text-[13px] text-muted-foreground">Add this URL to your {providers[provider]} app before saving.</p>
                      {/if}
                    </div>
                  {#if config}
                    <dl class="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-2 tabular-nums">
                      <dt class="text-muted-foreground">Client ID</dt><dd class="select-all">{config.client_id}</dd>
                      <dt class="text-muted-foreground">{provider === 'discord' ? 'Server' : 'Workspace'}</dt>
                      <dd class="select-all">{item?.tenant || 'Unrestricted'}</dd>
                      {#if config.roles?.revision}
                        <dt class="text-muted-foreground">Session length</dt>
                        <dd>{config.roles.policy.minutes} {config.roles.policy.minutes === 1 ? 'minute' : 'minutes'}</dd>
                      {/if}
                    </dl>
                    {#if !config.here}
                      <p class="text-muted-foreground">Open the registered panel address to test or enable sign-in.</p>
                    {:else if !item?.enabled}
                      <p class="text-muted-foreground">Test the connection before enabling sign-in.</p>
                    {/if}
                    <div class="flex flex-wrap items-center gap-2">
                      {#if config.here}
                        <Button variant="outline" disabled={app.busy} onclick={() => start(provider, 'test')}>Test connection <ArrowUpRight /></Button>
                        {#if !item?.enabled}
                          <Button disabled={app.busy} onclick={() => change(provider, 'enable', {id: config.id})}>Enable</Button>
                        {/if}
                      {/if}
                      <Button variant="ghost" class="ml-auto text-destructive" disabled={app.busy}
                        onclick={() => change(provider, 'remove', {id: config.id})}>Remove</Button>
                    </div>
                  {:else}
                    <ProviderForm {provider} busy={app.busy} cancel={() => toggleSetup(provider)}
                      save={data => change(provider, 'configure', data)} />
                  {/if}
                  </div>
                {/if}
              </article>
            {/each}
          </div>
        {/if}
      </section>
    {/if}
    {#if discord?.signup}
      {@const signup = discord.signup}
      <section class="grid gap-2 text-sm">
        <h2 class="section-heading">Discord registration</h2>
        {#if setup}
          <p class="text-muted-foreground">{signup.open ? 'Open for one workspace. Members join with read-only access.'
            : 'To let server members join without a key, open Linked accounts with the workspace owner key.'}</p>
        {:else if signup.open && !signup.invitation}
          <p class="text-muted-foreground">Registration is open for another workspace.</p>
        {:else}
          <p class="max-w-lg text-muted-foreground">
            {signup.open ? 'New members join with read-only access. Discord role rules apply.'
              : 'Let Discord members join this workspace with read-only access.'}
          </p>
          <Button variant="outline" class="mt-1 min-h-10 justify-self-start" disabled={app.busy || !app.workspace || app.workspace.archived}
            onclick={() => registration(signup, discord!.tenant)}>
            {signup.open ? 'Close registration' : 'Open registration'}
          </Button>
        {/if}
      </section>
    {/if}
    {#if links.length}
      <section class="grid gap-4 text-sm" class:pt-4={setup}>
        <div class="space-y-1">
          <h2 class="section-heading">{#if member}<bdi>{app.session?.discord?.name}</bdi>{:else}Accounts for <bdi>{app.session?.identity.key_name}</bdi>{/if}</h2>
          {#if app.instanceScope}
            <p class="text-muted-foreground">This key limits what linked accounts can do.</p>
          {/if}
        </div>
        {#each links as {provider, item} (provider)}
          {@const name = providers[provider]}
          <div class="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-2 @min-[25rem]/providers:grid-cols-[auto_minmax(0,1fr)_auto] @min-[25rem]/providers:gap-3">
            {@render providerMark(provider)}
            <div class="min-w-0 grow">
              <h3 class="text-base font-semibold tracking-tight">{name}</h3>
              {#if item?.link}
                <p class="text-muted-foreground">Linked to user ID {item.link.subject}</p>
              {/if}
              {#if !item?.available}
                <p class="text-muted-foreground">Off at this address</p>
              {:else if !item?.link}
                <p class="text-muted-foreground">{account.direct ? 'Available to link' : 'No linked account'}</p>
              {/if}
              {#if item?.tenant}<p class="text-muted-foreground">{provider === 'discord' ? 'Server' : 'Workspace'} {item.tenant}</p>{/if}
            </div>
            {#if account.direct && item?.link}
              {@const id = item.link.id}
              <Button size="sm" class="col-start-2 min-h-10 justify-self-start @min-[25rem]/providers:col-start-3" variant="outline" disabled={app.busy} onclick={() => change(provider, 'unlink', {id})}>Unlink {name}</Button>
            {:else if account.direct && item?.available}
              <Button size="sm" class="col-start-2 min-h-10 justify-self-start @min-[25rem]/providers:col-start-3" variant="outline" disabled={app.busy} onclick={() => start(provider, 'link')}><Link2 aria-hidden="true" />Link {name}</Button>
            {/if}
          </div>
        {/each}
        {#if !app.instanceScope && links.some(({item}) => !item?.available)}
          <p class="max-w-prose leading-relaxed text-muted-foreground">
            {#if account.supported}
              Ask an instance admin to enable sign-in for this address under <strong class="font-medium text-foreground">Instance → Sign-in providers</strong>.
            {:else}
              Provider setup requires a Unix server. Contact your instance admin.
            {/if}
          </p>
        {/if}
      </section>
    {/if}
  {/if}
</div>
