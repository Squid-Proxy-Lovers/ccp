<script lang="ts">
  // First-run setup. Only an explicit submission can claim the server.
  import {onMount, tick} from 'svelte';
  import {ArrowRight, Check, ChevronDown, CircleAlert, CircleCheck, LogIn, Server} from '@lucide/svelte';
  import SetupTemplates, {starters, type Selection, type Starter} from './SetupTemplates.svelte';
  import PixelArt from './PixelArt.svelte';
  import GettingStarted from './GettingStarted.svelte';
  import StageFrame from './StageFrame.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Menu from '../lib/ui/Menu.svelte';
  import Input from '../lib/ui/Input.svelte';
  import SecretField from '../lib/ui/SecretField.svelte';
  import {setupRequest, setupKeys, setupNameError, SetupError} from '../lib/setup.js';

  let error = $state('');
  let step = $state<'details' | 'keys' | 'uncertain' | 'complete'>('details');
  let busy = $state(false);
  let operator = $state('');
  let workspace = $state('');
  let starter = $state<Starter>();
  let menuOpen = $state(false);
  let selection = $state<Selection | null>(null);
  let invalidField = $state<'workspace' | 'operator' | null>(null);
  let acknowledged = $state(false);
  let copied = $state('');
  let keys = $state<{instance_admin_key: {secret: string}; workspace_owner_key: {secret: string}} | null>(null);
  const titles = {
    details: 'Your first workspace',
    keys: 'Save both keys',
    uncertain: 'Check setup status',
    complete: 'CCP is already set up',
  };
  const host = location.host;

  function show(next: typeof step) {
    step = next;
    error = '';
    invalidField = null;
    void tick().then(() => document.getElementById('setup-title')?.focus());
  }

  function choose(item: Starter) {
    invalidField = null;
    error = '';
    if (item.fields.length) starter = item;
    else selection = null;
  }

  async function closePicker(next: Selection) {
    selection = next;
    starter = undefined;
    await tick();
    document.getElementById('setup-template')?.focus();
  }

  function failure(value: unknown) {
    if (value instanceof SetupError) {
      if (value.status === 409) return show('complete');
      if (value.uncertain) return show('uncertain');
    }
    error = value instanceof Error ? value.message : 'Setup could not be verified.';
  }

  async function checkStatus() {
    if (busy) return;
    busy = true;
    error = '';
    try {
      await setupRequest('status');
      show('details');
    } catch (value) { failure(value); }
    finally { busy = false; }
  }

  async function claim() {
    if (busy) return;
    for (const field of ['workspace', 'operator'] as const) {
      const issue = setupNameError(field === 'workspace' ? workspace : operator);
      if (issue) {
        invalidField = field;
        error = issue;
        document.getElementById(`setup-${field}`)?.focus();
        return;
      }
    }
    busy = true;
    error = '';
    try {
      const result = await setupRequest('claim', {
        operator: operator.trim(), workspace: workspace.trim(), template: selection?.template,
      });
      keys = setupKeys(result);
      show('keys');
    } catch (value) { failure(value); }
    finally { busy = false; }
  }

  function keyCopied(ok: boolean) {
    error = ok ? '' : 'Clipboard unavailable. Copy the selected key manually.';
    copied = ok ? 'Key copied.' : '';
  }

  function open(role: 'workspace_owner_key' | 'instance_admin_key') {
    if (!acknowledged || !keys || busy) return;
    location.replace('/admin#key=' + encodeURIComponent(keys[role].secret));
  }

  onMount(() => {
    // A bookmarked setup URL may already be claimed. Let the form work even
    // when this advisory check is delayed, and never replace a key receipt.
    void setupRequest('status').catch(value => {
      if (value instanceof SetupError && value.status === 409 && step === 'details' && !busy) show('complete');
    });
    const warn = (event: BeforeUnloadEvent) => {
      if (keys && !acknowledged) { event.preventDefault(); event.returnValue = ''; }
    };
    window.addEventListener('beforeunload', warn);
    return () => window.removeEventListener('beforeunload', warn);
  });
</script>

{#snippet alert()}
  {#if error}
    <p id="setup-error" role="alert" class="flex items-start gap-2 text-sm text-destructive">
      <CircleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />{error}
    </p>
  {/if}
{/snippet}

{#snippet recovery()}
  <details class="text-sm text-muted-foreground">
    <summary class="group flex w-fit cursor-pointer list-none items-center gap-1 rounded outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
      Lost a key? <ChevronDown class="size-3.5 group-open:rotate-180" aria-hidden="true" />
    </summary>
    <p class="mt-2 leading-relaxed [overflow-wrap:anywhere]">
      Stop the server and run <code>ccp-server reset-owner-key</code> or <code>ccp-server reset-instance-key</code> on the host.
      If the admin roles are missing or damaged, restore a matching backup.
    </p>
  </details>
{/snippet}

<StageFrame {busy}>
  <main class="mx-auto my-auto w-full max-w-[26rem] py-10 sm:py-14">
    {#if step === 'details' && starter}
      <SetupTemplates selected={starter} current={selection} onchoose={closePicker}
        onback={() => { starter = undefined; menuOpen = true; }} oncomplete={() => show('complete')} />
    {:else}
      <h1 id="setup-title" tabindex="-1" class="stage-heading outline-none">
        {titles[step]}
      </h1>

      {#if step === 'details'}
        <form class="mt-8 grid grid-cols-1 gap-4" onsubmit={event => { event.preventDefault(); void claim(); }}
          oninput={() => { invalidField = null; error = ''; }}>
          <div class="grid gap-2">
            <label for="setup-workspace" class="text-sm font-medium">Workspace name</label>
            <Input id="setup-workspace" bind:value={workspace} required maxlength={256} disabled={busy} autocomplete="off" placeholder="Research" class="h-11 text-base"
              aria-invalid={invalidField === 'workspace' || undefined} aria-describedby={invalidField === 'workspace' ? 'setup-error' : undefined} />
            {#if invalidField === 'workspace'}{@render alert()}{/if}
          </div>
          <div class="grid gap-2">
            <label for="setup-operator" class="text-sm font-medium">Your name</label>
            <Input id="setup-operator" bind:value={operator} required maxlength={256} disabled={busy} autocomplete="name" class="h-11 text-base"
              aria-invalid={invalidField === 'operator' || undefined} aria-describedby={invalidField === 'operator' ? 'setup-error' : undefined} />
            {#if invalidField === 'operator'}{@render alert()}{/if}
          </div>
          <div class="grid gap-2">
            <label class="text-sm font-medium" for="setup-template">Workspace template</label>
            <Menu triggerId="setup-template" label="Workspace template" side="top" bind:open={menuOpen}
              description={selection?.label ?? 'Blank workspace'} disabled={busy} class="w-full rounded-xl p-1.5"
              triggerClass="flex min-h-11 w-full min-w-0 items-center gap-3 rounded-md border border-input px-3 py-2 text-left shadow-xs hover:bg-accent disabled:opacity-60 dark:bg-input/30">
              {#snippet trigger()}
                <PixelArt icon={selection?.icon ?? 'squid'} class={'w-5 shrink-0 starter-' + (selection?.icon ?? 'squid')} />
                <span class="min-w-0 flex-1">
                  {selection?.label ?? 'Blank workspace'}
                  {#if selection}<span class="block truncate text-sm text-muted-foreground">{selection.shelf}</span>{/if}
                </span>
                <ChevronDown class={['size-4 shrink-0 text-muted-foreground', menuOpen && 'rotate-180']} aria-hidden="true" />
              {/snippet}
              {#snippet children(close)}
                {#each starters as item (item.name)}
                  {@const active = item.name === (selection?.template.name ?? 'empty')}
                  <button id={'template-' + item.name} type="button" role="menuitemradio" tabindex="-1" aria-checked={active}
                    class="flex min-h-12 w-full cursor-pointer items-center gap-3 rounded-lg px-2.5 py-2.5 text-left outline-none hover:bg-accent focus-visible:bg-accent focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
                    onclick={() => { close(); choose(item); }}>
                    <PixelArt icon={item.icon} class={'w-6 shrink-0 starter-' + item.icon} />
                    <span class="min-w-0 flex-1">
                      <span class="block font-medium">{item.label}</span>
                      <span class="mt-0.5 block text-sm leading-snug text-muted-foreground">{item.description}</span>
                    </span>
                    {#if active}<Check class="size-4 shrink-0 text-primary-ink" aria-hidden="true" />{/if}
                  </button>
                {/each}
              {/snippet}
            </Menu>
          </div>
          {#if !invalidField}{@render alert()}{/if}
          <Button type="submit" class="mt-2 h-11 w-full" {busy}>
            {busy ? 'Creating…' : 'Create workspace'} {#if !busy}<ArrowRight aria-hidden="true" />{/if}
          </Button>
        </form>
        <div class="mt-4"><GettingStarted topic="server" /></div>
      {:else if step === 'keys' && keys}
        <p role="status" class="mt-3 flex items-center gap-2 text-sm font-medium text-success-text">
          <CircleCheck class="size-4 shrink-0" aria-hidden="true" />
          Workspace created{selection ? ' with ' + selection.label : ''}.
        </p>
        <p class="mt-2 text-muted-foreground">Shown once. Keep both keys private.</p>
        <div class="mt-8 grid grid-cols-1 gap-6">
          <SecretField id="setup-owner-key" label="Workspace owner key" note={workspace.trim()} prefix="ccp_admin_" value={keys.workspace_owner_key.secret} oncopy={keyCopied}
            hint="Edit context and manage access to this workspace." />
          <SecretField id="setup-instance-key" label="Instance admin key" prefix="ccp_admin_" value={keys.instance_admin_key.secret} oncopy={keyCopied}
            hint="Manage the server and create workspaces. Can’t edit workspace content." />
          <p role="status" class="sr-only">{copied}</p>
          {@render alert()}
          <label class="flex cursor-pointer items-center gap-2 py-1 text-sm">
            <input type="checkbox" bind:checked={acknowledged} class="size-4 accent-primary" /> I’ve saved both keys.
          </label>
          <div class="grid gap-2">
            <Button class="h-11" disabled={!acknowledged} onclick={() => open('workspace_owner_key')}>
              Open workspace <ArrowRight aria-hidden="true" />
            </Button>
            <Button variant="ghost" class="h-11" disabled={!acknowledged} onclick={() => open('instance_admin_key')}>Open instance administration</Button>
          </div>
        </div>
      {:else if step === 'uncertain'}
        <div class="mt-2 grid gap-6">
          <p class="text-muted-foreground">The server didn’t confirm workspace creation. Check before trying again.</p>
          {@render alert()}
          <Button class="h-11" {busy} onclick={() => void checkStatus()}>{busy ? 'Checking…' : 'Check status'}</Button>
        </div>
      {:else if step === 'complete'}
        <p class="mt-2 text-muted-foreground">Sign in with a saved admin key.</p>
        <a href="/admin" class="mt-8 flex h-11 items-center justify-center gap-2 rounded-md bg-primary text-sm font-medium text-primary-foreground outline-none hover:bg-primary/90 focus-visible:ring-2 focus-visible:ring-ring">
          Sign in <ArrowRight class="size-4" aria-hidden="true" />
        </a>
      {/if}
    {/if}
  </main>

  <footer class="flex flex-wrap items-center justify-between gap-3 text-sm text-muted-foreground">
    <span class="flex min-w-0 items-center gap-2 font-mono text-xs [overflow-wrap:anywhere]"><Server class="size-4 shrink-0" aria-hidden="true" />{host}</span>
    {#if step === 'details'}
      <a href="/admin" class="-my-3 -mr-3 inline-flex min-h-11 items-center gap-2 rounded-md px-3 font-medium text-foreground outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring">
        Sign in <LogIn class="size-4" aria-hidden="true" />
      </a>
    {:else if step === 'keys' || step === 'complete'}
      {@render recovery()}
    {/if}
  </footer>
</StageFrame>
