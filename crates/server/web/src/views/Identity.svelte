<script lang="ts">
  import {onDestroy, onMount, tick} from 'svelte';
  import {ArrowUpRight, Check, Copy, Link2} from '@lucide/svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Alert from '../lib/ui/Alert.svelte';
  import Button from '../lib/ui/Button.svelte';
  import {app as panelApp} from '../lib/app.svelte';
  import {mountedView, reloadView} from '../lib/viewLifecycle.js';
  import {ReadTask} from '../lib/readTask.js';
  import {oauthPath, providers, startProvider} from '../lib/oauth.js';
  import ProviderForm from './identity/ProviderForm.svelte';

  type Provider = keyof typeof providers;
  interface AccountProvider {
    provider: Provider;
    tenant: string;
    available: boolean;
    enabled: boolean;
    configuration: {id: string; callback: string; client_id: string; here: boolean} | null;
    link: {id: string; subject: string} | null;
  }
  interface Account {direct: boolean; supported: boolean; providers: AccountProvider[]}
  const app = mountedView(panelApp);
  const reader = new ReadTask(app);
  const names = Object.keys(providers) as Provider[];
  let account = $state.raw<Account | null>(null);
  let failed = $state(false);
  let expanded = $state<Provider | null>(null);
  const links = $derived(account?.providers.filter(p => p.available || p.link) ?? []);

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

<div class="max-w-5xl space-y-8 [overflow-wrap:anywhere]">
  <PageHeader title={app.instanceScope ? 'Sign-in providers' : 'Linked accounts'}
    description="Linked accounts inherit this key’s permissions. Keep your key for recovery." />
  {#if failed}
    <Alert tone="destructive" title="Could not load sign-in options" live>Refresh to try again.</Alert>
  {:else if !account}
    <p role="status">Loading sign-in options…</p>
  {:else}
    {#if !account.direct}
      <Alert title="Sign in with your admin key to make changes">Sign out first, then enter the same key to manage sign-in methods.</Alert>
    {/if}
    <section class="space-y-2">
      <h2 class="text-lg font-semibold tracking-tight">Accounts for <bdi>{app.session?.identity.key_name}</bdi></h2>
      <div class="grid gap-4 text-sm">
        {#each links as item (item.provider)}
          {@const name = providers[item.provider]}
          <div class="flex flex-wrap items-center justify-between gap-3">
            <div class="min-w-0">
              <p class="font-medium">{name}</p>
              <p class="text-muted-foreground">{item.link ? 'User ID ' + item.link.subject : 'No linked account'}</p>
              {#if item.tenant}<p class="text-muted-foreground">{item.provider === 'discord' ? 'Server' : 'Workspace'} {item.tenant}</p>{/if}
            </div>
            {#if account.direct && item.link}
              {@const id = item.link.id}
              <Button variant="outline" disabled={app.busy} onclick={() => change(item.provider, 'unlink', {id})}>Unlink {name}</Button>
            {:else if account.direct && item.available}
              <Button variant="outline" disabled={app.busy} onclick={() => start(item.provider, 'link')}><Link2 />Link {name}</Button>
            {/if}
          </div>
        {:else}
          <p class="text-muted-foreground">No sign-in providers enabled at this address.</p>
        {/each}
      </div>
    </section>

    {#if app.instanceScope && account.direct}
      <section class="space-y-3">
        <h2 class="text-lg font-semibold tracking-tight">Instance setup</h2>
        {#if !account.supported}
          <Alert title="Private credential storage unavailable">Provider setup requires a Unix server.</Alert>
        {:else}
          <p class="text-sm text-muted-foreground">Register the callback URL with your provider, then save the app credentials. Test the connection before enabling sign-in.</p>
          <div class="grid gap-4">
            {#each names as provider}
              {@const item = account.providers.find(p => p.provider === provider)}
              {@const config = item?.configuration}
              {@const callback = config?.callback ?? location.origin + oauthPath + 'callback/' + provider}
              <article class="min-w-0 space-y-4 rounded-xl bg-card p-4 text-sm ring-1 ring-border sm:p-5">
                <div class="flex flex-wrap items-center gap-3">
                  <h3 class="text-lg font-semibold tracking-tight">{providers[provider]}</h3>
                  <span class={['rounded-full px-2 py-1 text-xs font-medium', item?.enabled ? 'bg-primary/10 text-primary' : 'bg-muted text-muted-foreground']}>
                    {item?.enabled ? 'Enabled' : config ? 'Saved, off' : 'Off'}
                  </span>
                  {#if !config && expanded !== provider}
                    <Button id={provider + '-setup'} variant="outline" class="ml-auto" disabled={app.busy}
                      onclick={() => toggleSetup(provider)}>Set up {providers[provider]}</Button>
                  {/if}
                </div>
                <div>
                  <p class="mb-1.5 font-medium">Callback URL</p>
                  <div class="flex items-center gap-2 rounded-lg bg-muted py-1.5 pr-1.5 pl-3">
                    <code class="min-w-0 flex-1 text-[13px] leading-5 select-all sm:text-sm">
                      {#each callback.split('/') as segment, i}{#if i > 0}/{/if}{#if i > 2}<wbr />{/if}{segment}{/each}
                    </code>
                    <Button variant="ghost" size="sm" aria-label={'Copy ' + providers[provider] + ' callback URL'}
                      onclick={() => copyCallback(callback)}>
                      {#if copied === callback}<Check aria-hidden="true" />{:else}<Copy aria-hidden="true" />{/if}
                      <span class="hidden sm:inline">{copied === callback ? 'Copied' : 'Copy'}</span>
                    </Button>
                  </div>
                  <span role="status" class="sr-only">{copied === callback ? providers[provider] + ' callback URL copied.' : ''}</span>
                </div>
                {#if config}
                  <div>
                    <p>Client ID {config.client_id}</p>
                    <p>{provider === 'discord' ? 'Server' : 'Workspace'} {item?.tenant || 'unrestricted'}</p>
                    <p class="mt-2 text-muted-foreground">{config.here ? 'Testing opens the provider and returns you to CCP.' : 'Open the registered panel address to test or enable.'}</p>
                  </div>
                  <div class="flex flex-wrap gap-2">
                    {#if config.here}
                      <Button variant="outline" disabled={app.busy} onclick={() => start(provider, 'test')}>Test connection <ArrowUpRight /></Button>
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
  {/if}
</div>
