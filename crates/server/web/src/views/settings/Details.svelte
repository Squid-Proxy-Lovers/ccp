<script lang="ts">
  import {ChevronDown, Copy} from '@lucide/svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Skeleton from '../../lib/ui/Skeleton.svelte';
  import WorkspaceAvatar from '../../components/WorkspaceAvatar.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import type {Session, Workspace} from '../../lib/types';

  const app = mountedView(panelApp);
  const {copyText} = app;

  let {workspace, session}: {workspace: Workspace; session: Session} = $props();

  const owner = $derived(app.inspection?.owner_id ?? null);
  const ownSession = $derived(owner !== null && owner === session.identity.principal_id);
  const scope = $derived(session.identity.scope);
</script>

<details class="group rounded-2xl bg-muted/65 dark:bg-muted/50">
  <summary class="flex min-h-20 cursor-pointer list-none items-center gap-3 rounded-2xl p-4 outline-none focus-visible:ring-2 focus-visible:ring-ring @min-[39rem]:gap-4 @min-[39rem]:p-5 [&::-webkit-details-marker]:hidden">
    <WorkspaceAvatar id={workspace.id} class="size-11 @min-[39rem]:size-12" />
    <span class="min-w-0 flex-1 space-y-0.5">
      <span class="flex flex-wrap items-center gap-x-3 gap-y-1">
        <bdi class="text-lg font-semibold tracking-tight">{workspace.name}</bdi>
        {#if workspace.archived}<Badge tone="warning">Archived</Badge>{/if}
      </span>
      <span class="block text-sm text-muted-foreground">{scope.kind === 'instance' ? 'Instance admin' : `Workspace ${scope.role}`}</span>
    </span>
    <span class="flex shrink-0 items-center gap-1.5 text-sm font-medium text-muted-foreground group-hover:text-foreground">
      <span class="@max-[25rem]:sr-only">Workspace details</span>
      <ChevronDown aria-hidden="true" class="size-4 group-open:rotate-180" />
    </span>
  </summary>
  <dl class="grid min-w-0 grid-cols-1 gap-4 px-4 pb-4 text-sm @min-[39rem]:px-5 @min-[39rem]:pb-5 @min-[46rem]:grid-cols-[1fr_1fr_auto] [&_dt]:text-muted-foreground">
    <div class="min-w-0">
      <dt>Workspace ID</dt>
      <dd class="flex items-center gap-1">
        <code class="font-mono text-xs break-all">{workspace.id}</code>
        <Button variant="ghost" size="icon-sm" aria-label="Copy workspace ID" title="Copy workspace ID" onclick={() => copyText(workspace.id)}>
          <Copy aria-hidden="true" />
        </Button>
      </dd>
    </div>
    <div class="min-w-0">
      <dt>Owner ID{ownSession ? ' (you)' : ''}</dt>
      <dd class="flex min-h-8 items-center gap-1">
        {#if !app.inspection}
          <Skeleton class="h-4 w-full max-w-64" /><span class="sr-only">Loading owner</span>
        {:else if owner}
          <code class="font-mono text-xs break-all">{owner}</code>
          <Button variant="ghost" size="icon-sm" aria-label="Copy owner ID" title="Copy owner ID" onclick={() => copyText(owner)}>
            <Copy aria-hidden="true" />
          </Button>
        {:else}
          Not appointed
        {/if}
      </dd>
    </div>
    <div>
      <dt>Status</dt>
      <dd class="flex min-h-8 items-center">{workspace.archived ? 'Archived' : 'Active'}</dd>
    </div>
  </dl>
</details>
