<script lang="ts">
  // The workspace's one initial group phase: last read state and permanent closure.
  import {ChevronDown, LockKeyhole, RefreshCw, UsersRound} from '@lucide/svelte';
  import PixelArt from '../../components/PixelArt.svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Skeleton from '../../lib/ui/Skeleton.svelte';
  import Delayed from '../../lib/ui/Delayed.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {stamp} from '../../lib/notify.svelte';
  import {changeEnrollment, type Enrollment, type Report} from './actions';

  const app = mountedView(panelApp);
  const {confirmAction} = app;

  let {enrollment, error, onread, onconfigure, onoutcome}: {
    enrollment: Enrollment | null; error: string; onread: () => Promise<void>; onconfigure: () => void; onoutcome: Report;
  } = $props();

  const phaseTone = {unused: 'outline', open: 'success', closed: 'neutral'} as const;

  function close(current: Enrollment) {
    void app.run(async () => {
      if (!app.mayLeave()) return;
      const name = app.workspace!.name;
      await changeEnrollment(app, onoutcome, current, 'close', {workspace_id: current.workspace_id}, true, () => confirmAction({
        title: 'Close initial enrollment permanently?', confirm: 'Close permanently', destructive: true,
        body: `Permanently close initial enrollment in ${name}? It cannot reopen. Existing client grants and individual invitations are preserved.`,
      }));
    }, 'enrollment-close');
  }
</script>

<section class="@container/enrollment max-w-3xl space-y-5 [overflow-wrap:anywhere]" aria-labelledby="enrollment-title">
  <div class="flex items-center justify-between gap-2">
    <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
      <h2 id="enrollment-title" class="text-base font-semibold tracking-tight">Initial group enrollment</h2>
      {#if enrollment && !error}
        <Badge tone={phaseTone[enrollment.phase]}>{enrollment.phase === 'unused' ? 'Unused' : enrollment.phase === 'open' ? 'Open' : 'Closed'}</Badge>
      {/if}
    </div>
    <Button variant="ghost" size="icon-sm" aria-label="Read current state" title="Read current state"
      busy={app.working('enrollment-read')} onclick={() => app.run(onread, 'enrollment-read')}><RefreshCw aria-hidden="true" /></Button>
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
    <div class="flex items-start gap-4">
      <div class="grid size-10 shrink-0 place-items-center rounded-xl bg-primary/[0.08] text-primary">
        <PixelArt icon="letter" class="size-5" />
      </div>
      <div class="min-w-0 max-w-prose space-y-2 text-sm leading-relaxed text-muted-foreground [&_strong]:font-semibold [&_strong]:text-foreground">
        {#if current.phase === 'unused'}
          {#if current.has_admission_history}
            <p>Past admissions, including revoked grants, prevent opening an initial group. Use <strong>individual invitations</strong> instead.</p>
          {:else}
            <p>Share one link with your first clients. Each workspace gets <strong>one initial group</strong>.</p>
          {/if}
          <p>Creating an individual invitation <strong>permanently closes</strong> group enrollment, even before anyone joins.</p>
        {:else if current.phase === 'open'}
          <p>While the group is open, individual invitations and readmissions are paused. Closing the group is <strong>permanent</strong>.</p>
          <p>Lost the link? You can’t retrieve it. Revoke it in <strong>Invitations</strong> or close the group.</p>
        {:else}
          <p>This group <strong>can’t reopen</strong>. {current.invitation ? 'Existing client access is unchanged.' : 'No group invitation was issued.'}</p>
          {#if !current.workspace_archived}<p>Use <strong>Invitations</strong> to invite individual clients.</p>{/if}
        {/if}
        {#if current.workspace_archived}
          <p>New admissions are paused while <strong>archived</strong>. {current.phase !== 'closed' ? 'You can still close enrollment.' : ''}</p>
        {/if}
      </div>
    </div>
    {#if current.invitation || current.closed_at !== null}
      <dl class="grid grid-cols-1 gap-4 text-sm @min-[30rem]/enrollment:grid-cols-2 [&_dt]:mb-1 [&_dt]:text-xs [&_dt]:text-muted-foreground">
        {#if current.invitation}
          <div><dt>Admissions</dt><dd class="tabular">{current.invitation.uses}{current.invitation.max_uses === null ? ' (no count limit)' : ' of ' + current.invitation.max_uses}</dd></div>
          <div><dt>Deadline</dt><dd>{current.invitation.expires_at === null ? 'No expiry' : stamp(current.invitation.expires_at)}</dd></div>
          <div><dt>Group invitation ID</dt><dd class="font-mono text-[11px] break-all">{current.invitation.invitation_id}</dd></div>
        {/if}
        {#if current.closed_at !== null}<div><dt>Closed</dt><dd>{stamp(current.closed_at)}</dd></div>{/if}
      </dl>
    {/if}
    {#if current.can_open}
      <Button onclick={onconfigure}><UsersRound aria-hidden="true" /> Configure initial group</Button>
    {/if}
    {#if current.phase !== 'closed'}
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
    {/if}
  {/if}
</section>
