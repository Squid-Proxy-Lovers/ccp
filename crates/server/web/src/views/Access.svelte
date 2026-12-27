<script lang="ts">
  // Clients & access. Sections follow the key's authority: every key sees client
  // grants; owner/admin keys of this workspace also manage invitations and the
  // initial group window; only its owner manages administrators and keys.
  // After a write, the outcome replaces the sections until the user reads
  // current state again, so nothing else can be sent while it is unresolved.
  import {onMount, tick} from 'svelte';
  import {CircleHelp} from '@lucide/svelte';
  import Badge from '../lib/ui/Badge.svelte';
  import Popover from '../lib/ui/Popover.svelte';
  import Tabs from '../lib/ui/Tabs.svelte';
  import {app as panelApp} from '../lib/app.svelte';
  import {mountedView, reloadView} from '../lib/viewLifecycle.js';
  import {ReadTask} from '../lib/readTask.js';
  import {canManageInvitations, canManageTeam} from '../lib/model.js';
  import ClientsTab from './access/ClientsTab.svelte';
  import InvitationsTab from './access/InvitationsTab.svelte';
  import EnrollmentTab from './access/EnrollmentTab.svelte';
  import TeamTab from './access/TeamTab.svelte';
  import Outcome from './access/Outcome.svelte';
  import {readEnrollment, type Enrollment, type GrantPage, type Outcome as Result} from './access/actions';

  const app = mountedView(panelApp);
  const {notice, confirmAction} = app;

  type Section = 'clients' | 'invitations' | 'enrollment' | 'team';

  const workspace = $derived(app.workspace!);
  const manager = $derived(canManageInvitations(app.session, app.workspace));
  const owner = $derived(canManageTeam(app.session, app.workspace));
  const sections = $derived([
    {value: 'clients' as Section, label: 'Clients'},
    ...(manager ? [{value: 'invitations' as Section, label: 'Invitations'}, {value: 'enrollment' as Section, label: 'Enrollment'}] : []),
    ...(owner ? [{value: 'team' as Section, label: 'Team'}] : []),
  ]);
  let chosen = $state<Section>(app.accessStart);
  const section = $derived(sections.some(item => item.value === chosen) ? chosen : 'clients');

  let outcome = $state.raw<Result | null>(null);
  let generation = $state(0);
  let configuring = $state(false);
  let composing = $state(false);

  function invite() {
    if (!manager || workspace.archived || enrollment?.phase === 'open' || !app.mayLeave()) return;
    configuring = false;
    composing = true;
    chosen = 'invitations';
  }

  let grants = $state.raw<GrantPage | null>(null);
  let grantsAfter = $state<string | null>(null);
  let grantsError = $state('');
  let enrollment = $state.raw<Enrollment | null>(null);
  let enrollmentError = $state('');

  const grantsRead = new ReadTask(app), windowRead = new ReadTask(app);
  async function readGrants(after: string | null) {
    await grantsRead.run(readApp => readApp.read<GrantPage>('/api/v1/admin/workspaces/grants', {workspace_id: workspace.id, after, limit: 32}), {
      receive: data => { grants = data; grantsAfter = after; grantsError = ''; },
      error: error => { if (!app.locked) grantsError = (error as Error).message; },
    });
  }
  async function readWindow() {
    if (!manager) { enrollment = null; return; }
    await windowRead.run(readApp => readEnrollment(readApp, workspace.id), {
      receive: data => { enrollment = data; enrollmentError = ''; },
      error: error => { if (!app.locked) { enrollment = null; enrollmentError = (error as Error).message; } },
    });
  }
  reloadView(app, async () => { await Promise.all([readGrants(grantsAfter), readWindow()]); });

  onMount(() => { void readGrants(null); void readWindow(); });

  /** "Read current …" after an outcome: re-inspect the workspace and remount the sections. */
  async function reread() {
    if (app.pending) {
      notice('Read the current metadata in the pending action, then explicitly forget it before reloading.', 'warning');
      return;
    }
    if (!await app.approveAccessNavigation('Read current access')) return;
    if (app.dirty && !await confirmAction({title: 'Discard local work?', confirm: 'Discard and read', destructive: true,
      body: 'Discard local security work and read current administrator and key metadata? Forgotten server requests are not cancelled.'})) return;
    await app.inspectWorkspace();
    app.clean();
    outcome = null;
    configuring = false;
    composing = false;
    generation += 1;
    await Promise.all([readGrants(grantsAfter), readWindow()]);
    // The button that asked for this read was removed with the outcome.
    await tick();
    app.effect(() => document.getElementById('page-title')?.focus());
  }

  const report = (next: Result) => app.effect(() => { outcome = next; });
</script>

<div class="@container space-y-6 [overflow-wrap:anywhere]">
  <div class="flex items-center justify-between gap-3">
    <div class="flex flex-wrap items-center gap-x-4 gap-y-1">
      <h1 id="page-title" tabindex="-1" class="scroll-mt-20 rounded-sm text-2xl font-semibold tracking-tight outline-none focus-visible:ring-2 focus-visible:ring-ring">Clients &amp; access</h1>
      {#if workspace.archived}<Badge tone="warning">Archived</Badge>{/if}
    </div>
    <Popover label="How access works" class="max-h-[65dvh] w-80 max-w-[calc(100vw-2rem)] overflow-y-auto"
      triggerClass="grid size-8 place-items-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground">
      {#snippet trigger()}<CircleHelp class="size-4" aria-hidden="true" />{/snippet}
      {#snippet children()}
        <div class="space-y-3 text-sm leading-relaxed [&_strong]:font-semibold">
          <h2 class="font-semibold">How access works</h2>
          <p>Each grant connects a client to <strong>one workspace</strong>. It doesn’t show whether the client is online.</p>
          {#if app.instanceScope}
            <p>Disabling a client affects <strong>every workspace</strong>. Use a workspace owner or admin key to manage invitations or revoke a single grant.</p>
          {:else}
            <p><strong>Invitations</strong> let individual clients join. <strong>Enrollment</strong> is for the first group of clients.</p>
            <p>Only the <strong>workspace owner</strong> can manage administrators and keys in Team.</p>
          {/if}
          {#if workspace.archived}<p>New clients can join after the workspace is <strong>reactivated</strong>.</p>{/if}
        </div>
      {/snippet}
    </Popover>
  </div>

  {#if outcome}
    <Outcome bind:outcome={() => outcome as Result, value => (outcome = value)} onreread={reread} />
  {:else}
    {#if sections.length > 1}
      <Tabs label="Access sections" items={sections} bind:value={() => section, value => (chosen = value)}
        class="@max-[22rem]:[&_[role=tab]]:px-2 @max-[22rem]:[&_[role=tab]]:text-[13px]" />
    {/if}
    {#key generation}
      <div role={sections.length > 1 ? 'tabpanel' : undefined} aria-label={sections.find(item => item.value === section)?.label} class="space-y-6">
        {#if section === 'clients'}
          <ClientsTab page={grants} after={grantsAfter} error={grantsError} onpage={readGrants} onoutcome={report}
            oninvite={manager && !workspace.archived && enrollment && enrollment.phase !== 'open' ? invite : undefined} />
        {:else if section === 'invitations'}
          <InvitationsTab {enrollment} grants={grants?.grants ?? []} bind:configuring bind:composing onoutcome={report} />
        {:else if section === 'enrollment'}
          <EnrollmentTab {enrollment} error={enrollmentError} onread={readWindow} oninvite={invite}
            onconfigure={() => { configuring = true; chosen = 'invitations'; }} onoutcome={report} />
        {:else}
          <TeamTab onoutcome={report} />
        {/if}
      </div>
    {/key}
  {/if}
</div>
