<script lang="ts">
  // Workspace settings. Sections appear only for the scope and role that can
  // use them: transfer for the workspace owner, the danger zone for the owner
  // or an instance key. Each write keeps the original panel's safety rules.
  import {ChevronRight, UserRoundKey} from '@lucide/svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Button from '../lib/ui/Button.svelte';
  import {app as panelApp} from '../lib/app.svelte';
  import {mountedView, reloadView} from '../lib/viewLifecycle.js';
  import {canChangeLifecycle} from '../lib/model.js';
  import DangerZone from './settings/DangerZone.svelte';
  import FirstOwner from './settings/FirstOwner.svelte';
  import Details from './settings/Details.svelte';
  import Discord from './settings/Discord.svelte';
  import Lifecycle from './settings/Lifecycle.svelte';
  import PendingRequest from './settings/PendingRequest.svelte';
  import Retention from './settings/Retention.svelte';
  import SettingRow from './settings/SettingRow.svelte';
  import Structure from './settings/Structure.svelte';
  import Transfer from './settings/Transfer.svelte';
  import {SettingsState} from './settings/state.svelte';

  const app = mountedView(panelApp);

  const ctl = new SettingsState();
  reloadView(app, () => ctl.reloadMounted());
  void ctl.init();
</script>

{#if app.workspace && app.session}
  {@const workspace = app.workspace}
  {@const session = app.session}
  <div class="page-stack [overflow-wrap:anywhere]">
    <PageHeader title="Settings" />

    <div class="@container grid max-w-5xl grid-cols-1 gap-8">
      {#if ctl.uncertain}<PendingRequest {ctl} uncertain={ctl.uncertain} />{/if}
      {#if ctl.frozen && !ctl.uncertain && !ctl.preview}
        <p class="text-sm text-muted-foreground" role="status">Use <strong class="font-semibold text-foreground">Refresh</strong> to check the latest settings before making another change.</p>
      {/if}
      <Details {workspace} {session} />
      {#if app.instanceScope}<FirstOwner {workspace} frozen={ctl.frozen} />{/if}
      {#if session.identity.scope.role === 'owner' && session.identity.key_restricted}
        <p class="text-sm text-muted-foreground">This key is restricted. Use an unrestricted owner key to manage Team, transfer ownership or change the workspace lifecycle.</p>
      {/if}
      <div role="group" aria-labelledby="settings-connections" class="grid min-w-0 grid-cols-1 gap-4">
        <h2 id="settings-connections" class="section-heading">Connections</h2>
        <SettingRow icon={UserRoundKey} title="Discord & Slack sign-in">
          {#snippet description()}
            {#if app.instanceScope}
              Configure providers for the whole instance or link an account to your admin key.
            {:else if session.discord?.member}
              You signed in through Discord.
            {:else if session.identity.scope.role === 'owner' && !session.identity.key_restricted}
              Manage Discord registration and linked accounts.
            {:else}
              Link an account to your admin key. An instance admin sets up the providers.
            {/if}
          {/snippet}
          {#snippet action()}
            <Button size="sm" variant="outline" class="min-h-9" disabled={app.busy} onclick={() => app.run(() => app.navigate('identity'), 'nav:identity')}>
              {app.instanceScope ? 'Sign-in providers' : 'Linked accounts'} <ChevronRight aria-hidden="true" />
            </Button>
          {/snippet}
        </SettingRow>
        {#if ctl.ownerTools && !workspace.archived}
          {#key workspace.id}<Discord {workspace} frozen={ctl.frozen} />{/key}
        {/if}
      </div>
      <div role="group" aria-labelledby="settings-management" class="grid min-w-0 grid-cols-1 gap-4">
        <h2 id="settings-management" class="section-heading">Workspace management</h2>
        {#if ctl.ownerTools && !workspace.archived}<Structure {ctl} />{/if}
        <Retention {ctl} {workspace} />
        {#if ctl.ownerTools}<Transfer {ctl} {workspace} {session} />{/if}
        <Lifecycle {ctl} {workspace} {session} />
        {#if canChangeLifecycle(session, workspace)}<DangerZone {ctl} {workspace} {session} />{/if}
      </div>
    </div>
  </div>
{/if}
