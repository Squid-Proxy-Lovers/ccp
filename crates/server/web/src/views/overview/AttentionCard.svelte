<script lang="ts">
  import {Archive, ArrowUpRight, BookOpen, ChevronRight, CircleCheck, Clock3, Files, KeyRound, Library, Mail, Users} from '@lucide/svelte';
  import {whole, type Overview, type ReportPage} from './types';
  import type {View} from '../../lib/types';

  let {overview, reports, archived, manager, onopen}: {
    overview: Overview; reports: ReportPage | null; archived: boolean; manager: boolean;
    onopen: (view: View | 'invitations') => void;
  } = $props();

  const access = $derived(overview.access);
  const totals = $derived(overview.totals);
  const stale = $derived(reports?.items.filter(report => report.stale).length ?? 0);
  const needsReview = $derived(archived || access.credentials_expiring_within_7d || stale
    || access.pending_invitations || !access.active_clients);
  const inventory = $derived([
    {icon: Files, label: 'Entries', count: totals.entries},
    {icon: Archive, label: 'Archived entries', count: totals.archived_entries},
    {icon: BookOpen, label: 'Books', count: totals.books},
    {icon: Library, label: 'Active shelves', count: totals.shelves},
  ]);
  const link = 'group -mx-2 flex min-h-10 items-center gap-2.5 rounded-lg px-2 text-left text-sm outline-none hover:bg-foreground/5 focus-visible:ring-2 focus-visible:ring-ring';
</script>

{#snippet task(Icon: typeof Clock3, text: string, target?: View | 'invitations', urgent = false)}
  {#if target}
    <button type="button" class={[link, 'cursor-pointer']} onclick={() => onopen(target)}>
      <Icon class={['size-4 shrink-0', urgent ? 'text-warning-text' : 'text-muted-foreground']} aria-hidden="true" />
      <span class="min-w-0 flex-1">{text}</span>
      <ChevronRight class="size-4 shrink-0 text-muted-foreground group-hover:text-foreground" aria-hidden="true" />
    </button>
  {:else}
    <p class="flex min-h-10 items-center gap-2.5 text-sm" title="A workspace owner or admin can manage invitations.">
      <Icon class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />{text}
    </p>
  {/if}
{/snippet}

<aside class="flex min-w-0 flex-col justify-between gap-6 @min-[44rem]:pt-5" aria-label="Workspace now">
  <section class="grid">
    <h2 class="mb-1 flex min-h-9 items-center text-base font-semibold tracking-tight">{needsReview ? 'Needs review' : 'Status'}</h2>
    {#if archived}{@render task(Archive, 'Workspace archived', 'settings', true)}{/if}
    {#if access.credentials_expiring_within_7d}
      {@const n = access.credentials_expiring_within_7d}
      {@render task(KeyRound, `${whole.format(n)} ${n === 1 ? 'credential' : 'credentials'} expiring within 7 days`, 'access', true)}
    {/if}
    {#if stale}
      {@render task(Clock3, `${stale}${reports?.next_cursor ? '+' : ''} stale ${stale === 1 && !reports?.next_cursor ? 'report' : 'reports'}`, 'reported')}
    {/if}
    {#if access.pending_invitations}
      {@const n = access.pending_invitations}
      {@render task(Mail, `${whole.format(n)} pending ${n === 1 ? 'invitation' : 'invitations'}`, manager ? 'invitations' : undefined)}
    {:else if !archived && !access.active_clients}
      {@render task(Users, manager ? 'Invite a client' : 'No clients with access', manager ? 'invitations' : 'access')}
    {/if}
    {#if !needsReview}
      {#if reports && !reports.next_cursor}
        <p class="flex min-h-10 items-center gap-2.5 text-sm text-muted-foreground"><CircleCheck aria-hidden="true" class="size-4 text-success-text" />Nothing to review</p>
      {:else}
        <p class="py-2 text-sm text-muted-foreground">No access alerts</p>
      {/if}
    {/if}
  </section>
  <section>
    <div class="mb-1 flex min-h-9 items-center justify-between">
      <h2 class="text-base font-semibold tracking-tight">Workspace</h2>
      <button type="button" onclick={() => onopen('context')} class="inline-flex min-h-9 cursor-pointer items-center gap-1 rounded text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
        Context <ArrowUpRight aria-hidden="true" class="size-4" />
      </button>
    </div>
    <dl class="grid gap-0.5">
      {#each inventory as item (item.label)}
        <div class="flex min-h-8 items-center justify-between gap-2 text-sm">
          <dt class="flex items-center gap-2.5 text-muted-foreground"><item.icon aria-hidden="true" class="size-4" /> {item.label}</dt>
          <dd class="tabular font-medium">{whole.format(item.count)}</dd>
        </div>
      {/each}
    </dl>
    <div class="mt-1 grid">
      <button type="button" class={[link, 'cursor-pointer']} onclick={() => onopen('access')}>
        <Users class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        <span class="flex-1 text-muted-foreground group-hover:text-foreground">Clients with access <ArrowUpRight class="inline size-3.5" aria-hidden="true" /></span>
        <span class="tabular font-medium">{whole.format(access.active_clients)}</span>
      </button>
    </div>
  </section>
</aside>
