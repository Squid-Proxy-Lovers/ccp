<script lang="ts">
  // The workspace's one initial group phase: last read state and permanent closure.
  import {ChevronDown, LockKeyhole, RefreshCw, UserPlus, UsersRound} from '@lucide/svelte';
  import PixelArt from '../../components/PixelArt.svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Skeleton from '../../lib/ui/Skeleton.svelte';
  import Delayed from '../../lib/ui/Delayed.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {stamp} from '../../lib/notify.svelte';
  import {hasPermission} from '../../lib/model.js';
  import {invitationRoles} from './InviteForm.svelte';
  import {changeEnrollment, type Enrollment, type Report} from './actions';

  const app = mountedView(panelApp);
  const {confirmAction} = app;

  let {enrollment, error, onread, onconfigure, oninvite, onoutcome}: {
    enrollment: Enrollment | null; error: string; onread: () => Promise<void>;
    onconfigure: () => void; oninvite: () => void; onoutcome: Report;
  } = $props();

  const phaseTone = {unused: 'outline', open: 'success', closed: 'neutral'} as const;
  const canInvite = $derived(invitationRoles(app).length > 0);
  const canOpen = $derived(invitationRoles(app, 'open_enrollment').length > 0);
  const canClose = $derived(hasPermission(app.session, app.workspace, 'close_enrollment'));

  function close(current: Enrollment) {
    void app.run(async () => {
      if (!canClose || current.phase === 'closed' || !app.mayLeave()) return;
      const name = app.workspace!.name;
      await changeEnrollment(app, onoutcome, current, 'close', {workspace_id: current.workspace_id}, true, async () => await confirmAction({
        title: 'Close initial enrollment permanently?', confirm: 'Close permanently', destructive: true,
        body: 'The group cannot reopen. Existing client grants and individual invitations stay in place.',
        details: [{label: 'Workspace', value: name}],
      }) && canClose);
    }, 'enrollment-close');
  }
</script>

<section class="@container/enrollment space-y-6 [overflow-wrap:anywhere]" aria-labelledby="enrollment-title">
  <div class="flex items-center justify-between gap-2">
    <div class="flex items-center gap-3">
      <div class="grid size-9 shrink-0 place-items-center rounded-lg bg-primary/[0.08] text-primary">
        <PixelArt icon="letter" class="size-5" />
      </div>
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
        <h2 id="enrollment-title" class="text-base font-semibold tracking-tight">Initial group enrollment</h2>
        {#if enrollment && !error}
          <Badge tone={phaseTone[enrollment.phase]}>{enrollment.phase === 'unused' ? 'Unused' : enrollment.phase === 'open' ? 'Open' : 'Closed'}</Badge>
        {/if}
      </div>
    </div>
    <Button variant="ghost" size="icon-sm" class="text-muted-foreground" aria-label="Read current state" title="Read current state"
      busy={app.working('enrollment-read')} onclick={() => app.run(onread, 'enrollment-read')}>
      {#if !app.working('enrollment-read')}<RefreshCw aria-hidden="true" />{/if}
    </Button>
  </div>
  {#if error}
    <Alert tone="destructive" title="Couldn’t load enrollment" live>
      <p>{error}</p>
      <Button class="mt-2" size="sm" variant="outline" busy={app.working('enrollment-read')} onclick={() => app.run(onread, 'enrollment-read')}>Try again</Button>
    </Alert>
  {:else if !enrollment}
    <Delayed>
      <div class="grid gap-3" role="status" aria-busy="true">
        <span class="sr-only">Loading enrollment state</span>
        <Skeleton class="h-4 w-2/3" /><Skeleton class="h-4 w-1/2" /><Skeleton class="mt-2 h-9 w-40" />
      </div>
    </Delayed>
  {:else}
    {@const current = enrollment}
    {@const invitation = current.invitation}
    {@const individualOnly = current.phase === 'closed' || (current.phase === 'unused' && current.has_admission_history)}
    <div class="grid min-w-0 grid-cols-1 items-start gap-6 @min-[42rem]/enrollment:grid-cols-2 @min-[42rem]/enrollment:gap-x-12">
      <div class="min-w-0 space-y-4">
        {#if invitation}
          <div class="space-y-3">
            <p class="text-sm text-muted-foreground">
              <span class="mr-1 text-2xl font-semibold tracking-tight text-foreground tabular">{invitation.uses}</span>
              {#if invitation.max_uses !== null}
                of {invitation.max_uses} admitted
              {:else}
                admitted, no limit
              {/if}
            </p>
            {#if invitation.max_uses !== null}
              <!-- One segment per admission for small groups. The server also
                   accepts capacities in the billions, so bound the markup. -->
              {#if invitation.max_uses <= 24}
                <div class="flex gap-1" aria-hidden="true">
                  {#each Array(invitation.max_uses) as _, i}
                    <span class={['h-2 flex-1 rounded-xs', i < invitation.uses ? 'bg-primary' : 'bg-foreground/10']}></span>
                  {/each}
                </div>
              {:else}
                <svg class="h-2 w-full rounded-xs bg-foreground/10 text-primary" aria-hidden="true">
                  <rect width={`${100 * invitation.uses / invitation.max_uses}%`} height="100%" fill="currentColor" />
                </svg>
              {/if}
            {/if}
          </div>
        {/if}
        <div class="max-w-prose space-y-2 text-sm leading-relaxed text-muted-foreground [&_strong]:font-semibold [&_strong]:text-foreground">
          {#if current.phase === 'unused'}
            {#if current.has_admission_history}
              <p>Previous admissions prevent opening a group, even after access is revoked.</p>
            {:else}
              <p>Share one link with your first clients. Each workspace gets <strong>one group</strong>.</p>
            {/if}
            <p>Creating an individual invitation <strong>permanently closes</strong> group enrollment, even if nobody joins.</p>
          {:else if current.phase === 'open'}
            <p>Individual invitations and readmissions are paused. Closing the group is <strong>permanent</strong>.</p>
            <p>Lost links can’t be recovered. {canClose ? 'Close the group to stop admissions.' : 'Ask an authorized admin to close the group.'}</p>
          {:else}
            <p>This group <strong>can’t reopen</strong>. {invitation ? 'Existing client access is unchanged.' : 'No group invitation was issued.'}</p>
          {/if}
          {#if current.workspace_archived}
            <p>New admissions are paused while <strong>archived</strong>. {canClose && current.phase !== 'closed' ? 'You can still close enrollment.' : ''}</p>
          {:else if current.phase !== 'open' && !canInvite}
            <p>You don’t have permission to invite clients.</p>
          {:else if current.can_open && !canOpen}
            <p>You don’t have permission to open group enrollment.</p>
          {/if}
        </div>
        {#if individualOnly && !current.workspace_archived && app.writable() && canInvite}
          <Button onclick={oninvite}><UserPlus aria-hidden="true" /> Invite client</Button>
        {/if}
      </div>
      {#if invitation || current.closed_at !== null}
        <dl class="grid min-w-0 grid-cols-1 gap-5 text-sm @min-[58rem]/enrollment:grid-cols-2 [&_dt]:mb-1 [&_dt]:text-xs [&_dt]:text-muted-foreground">
          {#if invitation}
            <div><dt>Deadline</dt><dd>{invitation.expires_at === null ? 'No expiry' : stamp(invitation.expires_at)}</dd></div>
          {/if}
          {#if current.closed_at !== null}<div><dt>Closed</dt><dd>{stamp(current.closed_at)}</dd></div>{/if}
          {#if invitation}
            <div class="col-span-full"><dt>Group invitation ID</dt><dd class="font-mono text-xs break-all select-all">{invitation.invitation_id}</dd></div>
          {/if}
        </dl>
      {:else if current.can_open && canOpen}
        <Button class="justify-self-start @min-[42rem]/enrollment:justify-self-end" onclick={onconfigure}><UsersRound aria-hidden="true" /> Configure initial group</Button>
      {/if}
    </div>
    {#if current.phase !== 'closed' && canClose}
      <details class="group">
        <summary class="flex min-h-9 w-fit cursor-pointer list-none items-center gap-2 rounded text-sm font-medium text-destructive outline-none focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
          <LockKeyhole class="size-4 shrink-0" aria-hidden="true" /> Close enrollment <ChevronDown class="size-4 group-open:rotate-180" aria-hidden="true" />
        </summary>
        <div class="max-w-prose space-y-3 pt-2">
          <p class="text-sm leading-relaxed">This closes the initial group <strong class="font-semibold">permanently</strong>. Existing client grants and individual invitations stay in place.</p>
          <Button variant="destructive" size="sm" busy={app.working('enrollment-close')} onclick={() => close(current)}>
            Close initial enrollment permanently
          </Button>
        </div>
      </details>
    {:else if current.phase === 'unused' && canOpen}
      <p class="text-sm text-muted-foreground">You can open enrollment. Closing it requires separate permission.</p>
    {/if}
  {/if}
</section>
