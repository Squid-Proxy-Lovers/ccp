<script lang="ts">
  import {Archive, ChevronRight, CircleCheck, Clock3, KeyRound, Mail, UserPlus, Users} from '@lucide/svelte';
  import {whole, type Overview, type ReportPage} from './types';
  import type {View} from '../../lib/types';

  let {overview, reports, archived, unowned, manager, onopen}: {
    overview: Overview; reports: ReportPage | null; archived: boolean; unowned: boolean; manager: boolean;
    onopen: (view: View | 'invitations') => void;
  } = $props();

  const access = $derived(overview.access);
  const stale = $derived(reports?.items.filter(report => report.stale).length ?? 0);
  const needsReview = $derived(unowned || archived || access.credentials_expiring_within_7d || stale
    || access.pending_invitations || !access.active_clients);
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

<section class={['grid min-w-0 content-start', needsReview ? 'order-first @min-[44rem]:order-none' : 'order-last @min-[44rem]:order-none']}>
  <h2 class="mb-2 flex min-h-9 items-center section-heading">{needsReview ? 'Needs review' : 'Status'}</h2>
  {#if unowned}{@render task(UserPlus, 'Appoint a first owner', 'settings', true)}{/if}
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
      <p class="flex min-h-10 items-center gap-2.5 text-sm text-muted-foreground"><CircleCheck aria-hidden="true" class="size-4" />No access alerts</p>
    {/if}
  {/if}
</section>
