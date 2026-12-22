<script lang="ts">
  import {onMount} from 'svelte';
  import {ArrowUpRight, Link2} from '@lucide/svelte';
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

<div class="max-w-4xl space-y-7 [overflow-wrap:anywhere]">
  <PageHeader title={app.instanceScope ? 'Sign-in providers' : 'Linked accounts'}
    description="A linked account uses the permissions of this exact key. Keep your key for recovery." />
  {#if failed}
    <Alert tone="destructive" title="Could not load sign-in options" live>Refresh to try again.</Alert>
  {:else if !account}
    <p role="status">Loading sign-in options…</p>
  {:else}
    {#if !account.direct}
      <Alert title="Sign in with your admin key to make changes">Sign out first, then enter the same key to manage sign-in methods.</Alert>
    {/if}
    <section class="space-y-3">
      <h2 class="font-semibold">Accounts for <bdi>{app.session?.identity.key_name}</bdi></h2>
      <div class="divide-y rounded-xl border bg-card px-5 text-sm">
        {#each links as item (item.provider)}
          {@const name = providers[item.provider]}
          <div class="flex flex-wrap items-center justify-between gap-3 py-4">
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
          <p class="py-4 text-muted-foreground">No sign-in providers enabled at this address.</p>
        {/each}
      </div>
    </section>

    {#if app.instanceScope && account.direct}
      <section class="space-y-3">
        <h2 class="font-semibold">Instance setup</h2>
        {#if !account.supported}
          <Alert title="Private credential storage unavailable">Provider setup requires a Unix server.</Alert>
        {:else}
          <p class="text-sm text-muted-foreground">Register the callback with the provider, save the app credentials, then test and enable sign-in. Testing leaves CCP and returns here.</p>
          <div class="grid items-start gap-4 md:grid-cols-2">
            {#each names as provider}
              {@const item = account.providers.find(p => p.provider === provider)}
              {@const config = item?.configuration}
              <article class="min-w-0 space-y-4 rounded-xl border bg-card p-5 text-sm">
                <div class="flex items-center justify-between gap-2">
                  <h3 class="text-base font-semibold">{providers[provider]}</h3>
                  <span class={['rounded-full px-2 py-1 text-xs', item?.enabled ? 'bg-primary/10 text-primary' : 'bg-muted text-muted-foreground']}>
                    {item?.enabled ? 'Enabled' : config ? 'Saved · off' : 'Off'}
                  </span>
                </div>
                <div>
                  <p class="text-muted-foreground">Callback URL</p>
                  <code class="mt-1 block rounded-md bg-muted p-2 text-xs select-all">{config?.callback ?? location.origin + oauthPath + 'callback/' + provider}</code>
                </div>
                {#if config}
                  <div>
                    <p>Client ID {config.client_id}</p>
                    <p>{provider === 'discord' ? 'Server' : 'Workspace'} {item?.tenant || 'unrestricted'}</p>
                    {#if !config.here}<p class="mt-2 text-muted-foreground">Open the registered panel address to test or enable.</p>{/if}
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
                {:else}
                  <Button variant="outline" disabled={app.busy} aria-expanded={expanded === provider}
                    onclick={() => expanded = expanded === provider ? null : provider}>{expanded === provider ? 'Cancel' : 'Set up ' + providers[provider]}</Button>
                  {#if expanded === provider}
                    <ProviderForm {provider} busy={app.busy} save={data => change(provider, 'configure', data)} />
                  {/if}
                {/if}
              </article>
            {/each}
          </div>
        {/if}
      </section>
    {/if}
  {/if}
</div>
