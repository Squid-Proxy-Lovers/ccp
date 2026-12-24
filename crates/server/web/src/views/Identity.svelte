<script lang="ts">
  import {onDestroy, onMount, tick} from 'svelte';
  import {ArrowUpRight, Check, Copy, Link2} from '@lucide/svelte';
  import PageHeader from '../components/PageHeader.svelte';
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
  interface AccountProvider {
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
  let expanded = $state<Provider | null>(null);
  // Workspace responses omit providers that are unavailable at this address.
  const rows = $derived(names.map(provider => ({provider, item: account?.providers.find(p => p.provider === provider)})));
  const setup = $derived(app.instanceScope && account?.direct);
  const links = $derived(setup ? rows.filter(({item}) => item?.available || item?.link) : rows);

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

  function change(provider: Provider, action: 'configure' | 'enable' | 'unlink' | 'remove', body: Record<string, string>) {
    void app.run(async () => {
      const name = providers[provider];
      if (action === 'unlink' || action === 'remove') {
        const all = action === 'remove';
        const approved = await app.confirmAction({
          title: all ? 'Remove ' + name + ' sign-in?' : 'Unlink ' + name + '?',
          body: all ? 'This deletes the provider setup and every ' + name + ' link on this instance. All sessions using it will end. Admin keys remain valid.'
            : 'This ends sessions using this link. Keep your admin key to sign in again.',
          confirm: all ? 'Remove provider' : 'Unlink account', destructive: true,
        });
        if (!approved) return;
      }
      try {
        await app.request(oauthPath + action, body);
        expanded = null;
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
    <PixelArt icon={provider === 'discord' ? 'message' : 'channel'} class="w-4" />
  </span>
{/snippet}

<div class="max-w-2xl page-stack [overflow-wrap:anywhere]">
  <PageHeader title={app.instanceScope ? 'Sign-in providers' : 'Linked accounts'}
    description={app.instanceScope ? 'Test each provider before enabling sign-in. Keep your admin key for recovery.'
      : 'Linked accounts can use up to this key’s permissions. Keep your key for recovery.'} />
  {#if failed}
    <Alert tone="destructive" title="Could not load sign-in options" live>Refresh to try again.</Alert>
  {:else if !account}
    <p role="status">Loading sign-in options…</p>
  {:else}
    {#if !account.direct}
      <Alert title="Sign in with your admin key to make changes">Sign out first, then enter the same key to manage sign-in methods.</Alert>
    {/if}
    {#if setup}
      <section class="space-y-4">
        <div class="space-y-1">
          <h2 class="text-lg font-semibold tracking-tight">Instance setup</h2>
          <p class="text-sm text-muted-foreground">Sign-in applies to all workspaces. For Discord notifications, open workspace Settings.</p>
        </div>
        {#if !account.supported}
          <Alert title="Private credential storage unavailable">Provider setup requires a Unix server.</Alert>
        {:else}
          <div class={expanded || rows.some(row => row.item?.configuration) ? 'grid gap-8' : 'grid gap-4'}>
            {#each rows as {provider, item} (provider)}
              {@const config = item?.configuration}
              {@const callback = config?.callback ?? location.origin + oauthPath + 'callback/' + provider}
              <article class="min-w-0 space-y-4 text-sm">
                <div class="flex flex-wrap items-center gap-3">
                  {@render providerMark(provider)}
                  <div>
                    <h3 class="text-base font-semibold tracking-tight">{providers[provider]}</h3>
                    <p class={['text-[13px] leading-5', item?.enabled ? 'text-success-text' : 'text-muted-foreground']}>
                      {item?.enabled ? 'Enabled' : config ? 'Saved but off' : 'Not configured'}
                    </p>
                  </div>
                  {#if !config && expanded !== provider}
                    <Button id={provider + '-setup'} variant="outline" size="sm" class="ml-auto min-h-9" disabled={app.busy}
                      onclick={() => toggleSetup(provider)}>Set up {providers[provider]}</Button>
                  {/if}
                </div>
                {#if config || expanded === provider}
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
                {/if}
                {#if config}
                  <div>
                    <p>Client ID {config.client_id}</p>
                    <p>{provider === 'discord' ? 'Server' : 'Workspace'} {item?.tenant || 'unrestricted'}</p>
                    {#if provider === 'discord' && config.here && !item?.tenant}
                      <p class="mt-2 text-muted-foreground">Add a server ID under Role rules to require membership.</p>
                    {:else if config.roles?.revision}
                      <p class="mt-2 text-muted-foreground">Discord roles checked at sign-in. Session length is {config.roles.policy.minutes} {config.roles.policy.minutes === 1 ? 'minute' : 'minutes'}.</p>
                    {/if}
                    <p class="mt-2 text-muted-foreground">{config.here ? 'Testing opens the provider and returns you to CCP.' : 'Open the registered panel address to test or enable.'}</p>
                  </div>
                  <div class="flex flex-wrap gap-2">
                    {#if config.here}
                      <Button variant="outline" disabled={app.busy} onclick={() => start(provider, 'test')}>Test connection <ArrowUpRight /></Button>
                      {#if provider === 'discord' && item && config.roles}
                        {#key config.id + config.roles.revision}
                          <RoleRules settings={config.roles} guild={item.tenant} busy={app.busy}
                            save={(policy, tenant) => saveRoles({id: config.id, revision: config.roles?.revision, tenant, policy})} />
                        {/key}
                      {/if}
                      {#if !item?.enabled}
                        <Button disabled={app.busy} onclick={() => change(provider, 'enable', {id: config.id})}>Enable</Button>
                      {/if}
                    {/if}
                    <Button variant="ghost" class="text-destructive" disabled={app.busy}
                      onclick={() => change(provider, 'remove', {id: config.id})}>Remove</Button>
                  </div>
                {:else if expanded === provider}
                  <ProviderForm {provider} busy={app.busy} cancel={() => toggleSetup(provider)}
                    save={data => change(provider, 'configure', data)} />
                {/if}
              </article>
            {/each}
          </div>
        {/if}
      </section>
    {/if}
    {#if links.length}
      <section class="grid gap-4 text-sm" class:pt-2={setup}>
        <div class="space-y-1">
          <h2 class="flex items-center gap-2 text-lg font-semibold tracking-tight">
            <PixelArt icon="key" class="size-5 shrink-0 text-primary" />
            <span>Accounts for <bdi>{app.session?.identity.key_name}</bdi></span>
          </h2>
          {#if app.instanceScope}
            <p class="text-muted-foreground">Linked accounts can use up to this key’s permissions.</p>
          {/if}
        </div>
        {#each links as {provider, item} (provider)}
          {@const name = providers[provider]}
          <div class="flex flex-wrap items-center gap-3">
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
              <Button variant="outline" disabled={app.busy} onclick={() => change(provider, 'unlink', {id})}>Unlink {name}</Button>
            {:else if account.direct && item?.available}
              <Button variant="outline" disabled={app.busy} onclick={() => start(provider, 'link')}><Link2 aria-hidden="true" />Link {name}</Button>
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
