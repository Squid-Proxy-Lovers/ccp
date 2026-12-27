<script lang="ts">
  import {Bell, RefreshCw, Send} from '@lucide/svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {stamp} from '../../lib/notify.svelte';
  import {ReadTask} from '../../lib/readTask.js';
  import {mountedView, reloadView} from '../../lib/viewLifecycle.js';
  import type {Workspace} from '../../lib/types';
  import SettingRow from './SettingRow.svelte';
  import {choices, editor, labels, readRoutes, selection, validWebhook, type Route} from './discord';

  let {workspace, frozen}: {workspace: Workspace; frozen: boolean} = $props();
  const app = mountedView(panelApp);
  const path = '/api/v1/admin/discord';
  const task = new ReadTask(app);
  let routes = $state.raw<Route[] | null>(null);
  let loading = $state(false);
  let error = $state('');
  let open = $state(false);
  let form = $state(editor());
  let webhook = $state('');
  let needsURL = $state(true);
  let invalidURL = $state(false);
  const blocked = $derived(frozen || app.busy || app.dirty || !!app.pending || loading || !routes);

  async function load() {
    const workspace_id = workspace.id;
    await task.run(async scope => readRoutes(await scope.read(path, {workspace_id, command: {action: 'list'}}), workspace_id), {
      start: () => { loading = true; },
      receive: values => { routes = values; error = ''; },
      error: () => { error = 'Could not load Discord settings. Refresh to try again.'; routes = null; },
      finish: () => { loading = false; },
    });
  }
  reloadView(app, load);
  void load();

  // Follow queued tests through the first delivery. Avoid background reads
  // while editing, during other actions, or throughout long retry windows.
  $effect(() => {
    if (blocked || open || !routes?.some(r => r.pending && !['retrying', 'rate_limited'].includes(r.status))) return;
    const timer = setTimeout(() => void load(), 3000);
    return () => clearTimeout(timer);
  });

  function edit(route?: Route) {
    if (blocked) return;
    form = editor(route);
    needsURL = !route?.enabled;
    invalidURL = false;
    webhook = '';
    open = true;
  }

  async function write(command: Record<string, unknown>, notice: string) {
    const workspace_id = workspace.id;
    task.invalidate();
    try {
      const next = readRoutes(await app.request(path, {workspace_id, command}), workspace_id);
      app.effect(() => { routes = next; error = ''; app.notice(notice, 'success'); });
    } catch (failure) {
      const status = (failure as {status?: number}).status;
      app.effect(() => {
        routes = null;
        error = status === 400 ? 'Check the webhook URL, channel ID and panel address. Refresh to edit.'
          : status === 409 ? 'Settings changed or this channel already exists. Refresh to review it.'
          : 'Change unconfirmed. Refresh and check Discord before trying again.';
      });
    }
  }

  function save(event: SubmitEvent) {
    event.preventDefault();
    if (blocked) return;
    if ((needsURL || webhook.length) && !validWebhook(webhook.trim())) {
      invalidURL = true;
      return;
    }
    // Never add the URL to a draft, pending request, notice or browser storage.
    const command = {action: 'save', ...form, webhook_url: webhook.trim() || null};
    webhook = '';
    open = false;
    void app.run(() => write(command, 'Discord settings saved.'), 'discord-save');
  }

  async function disconnect(route: Route) {
    if (await app.confirmAction({title: 'Disconnect Discord?', destructive: true, confirm: 'Disconnect',
      body: 'Remove channel ' + route.channel_id + ' and discard queued notifications? Delete the webhook in Discord to revoke its URL.'})) {
      await write({action: 'disconnect', revision: route.revision}, 'Discord channel disconnected.');
    }
  }
</script>

<SettingRow icon={Bell} title="Discord notifications">
  {#snippet description()}
    {#if error}<span role="alert" class="text-warning-text">{error}</span>
    {:else if !routes}<span role="status">Loading channels…</span>
    {:else if !routes.length}Send workspace activity summaries to a Discord channel using a webhook.
    {:else}Each channel receives only its selected events. Archiving, transferring ownership or losing key access disconnects it.{/if}
  {/snippet}
  {#snippet action()}
    {#if routes?.length || error}
      <Button size="icon-sm" variant="ghost" aria-label="Refresh Discord status" busy={loading} disabled={app.busy} onclick={load}>
        <RefreshCw aria-hidden="true" />
      </Button>
    {/if}
    {#if routes && routes.length < 8}
      <Button size="sm" variant="outline" class="min-h-9" disabled={blocked} busy={app.working('discord-save')} onclick={() => edit()}>
        {routes.length ? 'Add channel' : 'Connect channel'}
      </Button>
    {/if}
  {/snippet}
  {#each routes ?? [] as route (route.revision)}
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="min-w-0 flex-1 basis-60 space-y-1">
        <h3 class="font-medium">Channel {route.channel_id}</h3>
        <p class="text-xs text-muted-foreground">{selection(route.events)}{route.include_panel ? ', Panel link' : ''}</p>
        <p role="status" class={['text-xs', !route.enabled || ['failed','unconfirmed'].includes(route.status) ? 'text-warning-text' : 'text-muted-foreground']}>
          {labels[route.status]} <span class="ml-1 text-muted-foreground">{stamp(route.status_at)}</span>
          {#if route.pending}
            <span class="block">{route.pending} queued
              {#if route.status === 'rate_limited' || route.status === 'retrying'} (next attempt {stamp(route.next_at)}){/if}
            </span>
          {/if}
        </p>
      </div>
      <div class="flex flex-wrap gap-1">
        {#if route.enabled}
          <Button size="sm" variant="outline" disabled={blocked || !!route.pending} busy={app.working('discord-test-' + route.revision)}
            onclick={() => app.run(() => write({action: 'test', revision: route.revision, request_id: crypto.randomUUID()},
              'Test queued. Check the delivery status here.'), 'discord-test-' + route.revision)}>
            <Send aria-hidden="true" /> Send test
          </Button>
        {/if}
        <Button size="sm" variant="ghost" disabled={blocked} onclick={() => edit(route)}>{route.enabled ? 'Edit' : 'Reconnect'}</Button>
        <Button size="sm" variant="ghost" class="text-destructive" disabled={blocked}
          onclick={() => app.run(() => disconnect(route), 'discord-disconnect')}>Disconnect</Button>
      </div>
    </div>
  {/each}
</SettingRow>

<Dialog bind:open title={form.revision ? 'Edit Discord channel' : 'Connect Discord channel'} onclose={() => { webhook = ''; }}
  description="Create an incoming webhook in Discord’s channel integrations. Anyone in that channel can see these summaries.">
  <form class="grid min-w-0 gap-4 text-sm" onsubmit={save} autocomplete="off">
    <Field id="discord-channel" label="Channel ID" hint="Enable Developer Mode in Discord, then choose Copy Channel ID.">
      <Input id="discord-channel" required inputmode="numeric" pattern={'[1-9][0-9]{14,19}'} maxlength={20}
        aria-describedby="discord-channel-hint" readonly={!!form.revision} bind:value={form.channel_id} />
    </Field>
    <Field id="discord-hook" label={needsURL ? 'Webhook URL' : 'Replacement webhook URL'}
      error={invalidURL ? 'Paste the complete discord.com webhook URL, without a query or thread.' : ''}
      hint={needsURL ? 'Use the HTTPS URL from discord.com with no query or thread.' : 'Leave blank to keep the saved webhook.'}>
      <Input id="discord-hook" type="password" autocomplete="new-password" spellcheck={false} required={needsURL}
        aria-invalid={invalidURL} aria-describedby={invalidURL ? 'discord-hook-error' : 'discord-hook-hint'}
        oninput={() => { invalidURL = false; }} maxlength={300} bind:value={webhook} />
    </Field>
    <fieldset class="grid gap-2">
      <legend class="mb-2 font-medium">Events</legend>
      {#each choices as [key, label]}
        <label class="flex items-center gap-2">
          <input type="checkbox" class="size-4 accent-primary" bind:checked={form.events[key]} /> {label}
        </label>
      {/each}
    </fieldset>
    <label class="flex items-start gap-2">
      <input type="checkbox" class="mt-0.5 size-4 shrink-0 accent-primary" bind:checked={form.include_panel} />
      <span>Include a link to {location.origin}/admin/</span>
    </label>
    <p class="text-xs leading-relaxed text-muted-foreground">
      Messages omit names, private content and mentions. Leave events unchecked to test first.
      {#if form.revision}Saving discards queued messages for this channel.{/if}
    </p>
    <div class="flex flex-wrap justify-end gap-2">
      <Button variant="ghost" onclick={() => { open = false; }}>Cancel</Button>
      <Button type="submit" disabled={blocked}>{form.revision ? 'Save changes' : 'Connect channel'}</Button>
    </div>
  </form>
</Dialog>
