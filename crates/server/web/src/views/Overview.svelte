<script lang="ts">
  import {onMount, untrack} from 'svelte';
  import {ArrowRight, Clock3, RefreshCw, ScrollText, UserPlus} from '@lucide/svelte';
  import StageShader from '../components/StageShader.svelte';
  import Alert from '../lib/ui/Alert.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Delayed from '../lib/ui/Delayed.svelte';
  import Tabs from '../lib/ui/Tabs.svelte';
  import OverviewSkeleton from './overview/OverviewSkeleton.svelte';
  import ActionBreakdown from './overview/ActionBreakdown.svelte';
  import ActivityCard from './overview/ActivityCard.svelte';
  import WritersCard from './overview/WritersCard.svelte';
  import AttentionCard from './overview/AttentionCard.svelte';
  import WorkspaceCounts from './overview/WorkspaceCounts.svelte';
  import Reports from './overview/Reports.svelte';
  import QuietClients from './overview/QuietClients.svelte';
  import {priorDays, summarize, total, type Measure, type Overview, type ReportPage} from './overview/types';
  import {app as panelApp} from '../lib/app.svelte';
  import {mountedView, reloadView} from '../lib/viewLifecycle.js';
  import {ReadTask} from '../lib/readTask.js';
  import {canManageInvitations, hasPermission, reportedWorkPage} from '../lib/model.js';
  import {stamp} from '../lib/notify.svelte';
  import type {View} from '../lib/types';

  const app = mountedView(panelApp);
  const workspace = $derived(app.workspace);
  const manager = $derived(Boolean(app.session && canManageInvitations(app.session, workspace)));
  const canInvite = $derived(manager && app.writable() && (hasPermission(app.session, workspace, 'invite_read')
    || hasPermission(app.session, workspace, 'invite_write')));
  const canPublish = $derived(app.writable() && hasPermission(app.session, workspace, 'publish_guidance'));
  type Range = '7' | '30' | '90';
  let range = $state<Range>('30');
  let measure = $state<Measure>('all');
  let compare = $state(true);
  let table = $state(false);
  let current = $state.raw<Overview | null>(null);
  let wider = $state.raw<Overview | null>(null);
  let overviewError = $state(false);
  let comparing = $state(false);
  let reports = $state.raw<ReportPage | null>(null);
  let reportsError = $state(false);
  const days = $derived(Number(range));
  const overview = $derived(current?.days === days ? current : null);
  const previous = $derived(overview ? priorDays(overview, wider) : null);
  const writes = $derived(overview?.activity.reduce((sum, day) => sum + total(day), 0) ?? 0);
  const currentMetric = $derived(summarize(overview?.activity ?? [], measure));
  const quiet = $derived(Boolean(overview && writes === 0));
  const showReports = $derived(!reports || reports.items.length > 0);
  const first = $derived(overview && !workspace?.archived && !writes && !overview.access.active_clients
    && !overview.access.pending_invitations && !Object.values(overview.totals).some(Boolean)
    && reports && !reports.items.length && app.writable() && hasPermission(app.session, workspace, 'create_shelf'));

  // Current activity, prior activity and reports can finish or fail independently.
  const overviewRead = new ReadTask(app), comparisonRead = new ReadTask(app), reportsRead = new ReadTask(app);
  async function loadOverview() {
    const id = workspace?.id;
    if (!id) return;
    const period = days;
    const path = '/api/v1/admin/workspaces/overview';
    const read = async (api: typeof app, count: number) => {
      const result = await api.read<Overview>(path, {workspace_id: id, days: count});
      if (result.workspace_id !== id || result.days !== count || result.activity.length !== count) {
        throw new Error('The activity period or workspace changed. Try again.');
      }
      return result;
    };
    overviewError = false;
    wider = null;
    comparing = period * 2 <= 90;
    comparisonRead.invalidate();
    await Promise.all([
      overviewRead.run(api => read(api, period), {
        receive: result => { current = result; },
        error: () => {
          current = null;
          if (!app.locked) overviewError = true;
        },
      }),
      comparing && comparisonRead.run(api => read(api, period * 2), {
        receive: result => { wider = result; },
        finish: () => { comparing = false; },
      }),
    ]);
  }

  async function loadReports() {
    const id = workspace?.id;
    if (!id) return;
    reportsError = false;
    await reportsRead.run(async api => reportedWorkPage(await api.read('/api/v1/work/status/list',
      {workspace_id: id, after: null, limit: 32}), id) as ReportPage, {
      receive: data => { reports = data; },
      error: () => {
        reports = null;
        if (!app.locked) reportsError = true;
      },
    });
  }
  reloadView(app, async () => { await Promise.all([loadOverview(), loadReports()]); });
  $effect(() => { void range; untrack(() => void loadOverview()); });
  onMount(() => void loadReports());

  function open(view: View | 'invitations') {
    if (view === 'invitations') void app.requestView('access', 'invitations');
    else void app.requestView(view);
  }
</script>

<div class="@container page-stack">
  <div class="flex min-h-9 flex-wrap items-center justify-between gap-x-5 gap-y-3">
    <div class="flex min-h-9 flex-wrap items-center gap-x-4 gap-y-1 @max-[34rem]:basis-full">
      <h1 id="page-title" tabindex="-1" class="rounded-sm page-heading outline-none focus-visible:ring-2 focus-visible:ring-ring">Overview</h1>
      {#if overview}
        <time class="flex items-center gap-1.5 text-xs text-muted-foreground" datetime={new Date(overview.generated_at * 1000).toISOString()} title={stamp(overview.generated_at)}>
          <Clock3 class="size-3.5" aria-hidden="true" />
          Updated {new Date(overview.generated_at * 1000).toLocaleTimeString(undefined, {hour: 'numeric', minute: '2-digit'})}
        </time>
      {/if}
    </div>
    {#if !first}
      <Tabs label="Time range" bind:value={range}
        items={[{value: '7', label: '7 days'}, {value: '30', label: '30 days'}, {value: '90', label: '90 days'}]} />
    {/if}
  </div>

  {#if first}
    <section class={['grid items-center gap-6 @min-[44rem]:gap-x-10 @min-[60rem]:gap-x-12', (canInvite || canPublish) && '@min-[44rem]:grid-cols-[minmax(0,1fr)_minmax(16rem,30%)]']}>
      <div class="relative isolate overflow-hidden rounded-2xl bg-muted/60 p-6 dark:bg-foreground/[0.065] @min-[56rem]:py-12">
        <div class="pointer-events-none absolute inset-y-0 -right-[3%] -z-10 hidden w-[46%] [mask-image:radial-gradient(ellipse,black_10%,transparent_70%)] @min-[56rem]:block">
          <StageShader class="absolute inset-0" />
        </div>
        <div class="@min-[56rem]:max-w-[62%]">
          <h2 class="text-xl font-semibold tracking-tight">Start with a shelf</h2>
          <p class="mt-2 max-w-xs text-sm leading-relaxed text-pretty text-muted-foreground">
            {#if hasPermission(app.session, workspace, 'create_book')}
              Create a shelf in Context, then add a book for your first entries.
            {:else}
              Create a shelf in Context to organize this workspace.
            {/if}
          </p>
          <Button class="mt-6" onclick={() => open('context')}>Open Context <ArrowRight /></Button>
        </div>
      </div>
      <div class="grid min-w-0 gap-3 empty:hidden">
        {#each [
          {name: 'Invite a client', hint: 'Share access to this workspace.', view: 'invitations' as const, icon: UserPlus},
          {name: 'Add guidance', hint: 'Set instructions for your clients.', view: 'guidance' as const, icon: ScrollText}
        ] as step (step.view)}
          {#if step.view === 'invitations' ? canInvite : canPublish}
            <button type="button" class="group -mx-2 flex min-w-0 cursor-pointer items-center gap-3 rounded-xl px-2 py-3 text-left outline-none hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring" onclick={() => open(step.view)}>
              <step.icon class="size-5 shrink-0 text-primary-ink" aria-hidden="true" />
              <span class="min-w-0 flex-1 text-sm"><span class="block font-medium">{step.name}</span><span class="text-muted-foreground">{step.hint}</span></span>
              <ArrowRight class="size-4 shrink-0 text-muted-foreground group-hover:text-foreground" aria-hidden="true" />
            </button>
          {/if}
        {/each}
      </div>
    </section>
  {:else}
    <!-- When review tasks move above activity, keep keyboard navigation in visual order. -->
    <div class="grid grid-cols-1 gap-6 @max-[44rem]:[reading-flow:grid-rows] @min-[44rem]:grid-cols-[minmax(0,1fr)_minmax(16rem,30%)] @min-[44rem]:gap-x-8 @min-[44rem]:px-5">
      {#if overview}
        <div class="contents @min-[44rem]:col-span-full @min-[44rem]:grid @min-[44rem]:grid-cols-subgrid @min-[44rem]:rounded-2xl @min-[44rem]:bg-muted/60 @min-[44rem]:p-5 @min-[44rem]:dark:bg-foreground/[0.065] @min-[44rem]:-mx-5">
          <ActivityCard days={overview.activity} current={currentMetric} {previous} {comparing} {quiet} bind:table bind:measure bind:compare
            onextend={() => { measure = 'all'; range = range === '7' ? '30' : '90'; }} oncontext={() => open('context')} />
          <aside class="contents @min-[44rem]:flex @min-[44rem]:min-w-0 @min-[44rem]:flex-col @min-[44rem]:justify-between @min-[44rem]:gap-6" aria-label="Workspace now">
            <AttentionCard {overview} {reports} archived={Boolean(workspace?.archived)}
              unowned={app.instanceScope && app.inspection?.workspace.id === workspace?.id && app.inspection?.owner_id === null}
              manager={overview.access.pending_invitations ? manager : canInvite} onopen={open} />
            <WorkspaceCounts {overview} onopen={open} />
          </aside>
        </div>
      {:else if overviewError}
        <Alert tone="destructive" class="col-span-full" title="Couldn’t load workspace activity" live>
          {#snippet action()}<Button variant="outline" size="sm" onclick={() => void loadOverview()}><RefreshCw /> Retry</Button>{/snippet}
        </Alert>
      {:else}
        <div class="col-span-full grid grid-cols-subgrid"><Delayed><OverviewSkeleton /></Delayed></div>
      {/if}
      {#if overview && !showReports && !quiet}
        <ActionBreakdown days={overview.activity} bind:measure stacked={overview.writers.length > 2} />
      {/if}
      {#if showReports}
        <Reports {reports} error={reportsError} onopen={() => open('reported')} onretry={() => void loadReports()} />
      {/if}
      {#if quiet && overview?.access.active_clients && !workspace?.archived}
        <QuietClients wide={!showReports} onopen={() => open('access')} />
      {:else if overview && !quiet}
        <WritersCard writers={overview.writers} range={overview.days} {writes} />
      {/if}
    </div>
  {/if}
</div>
