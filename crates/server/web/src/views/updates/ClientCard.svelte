<script lang="ts">
  import {ChevronDown, Monitor} from '@lucide/svelte';
  import Command from '../../lib/ui/Command.svelte';

  const disclosure = 'flex min-h-9 w-fit cursor-pointer list-none items-center gap-2 rounded font-semibold text-foreground outline-none hover:text-primary-ink focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden';
</script>

<section aria-labelledby="client-updates" class="grid min-w-0 grid-cols-[1.25rem_minmax(0,1fr)] gap-3">
  <Monitor aria-hidden="true" class="mt-0.5 size-5 text-muted-foreground" />
  <div class="min-w-0 text-[15px] leading-6 text-pretty text-foreground/80 [&_strong]:font-semibold [&_strong]:text-foreground">
    <h2 id="client-updates" class="text-lg leading-6 font-semibold tracking-tight text-foreground">Client updates</h2>
    <p class="mt-2">Run the command on each client machine.</p>
    <details class="group mt-4">
      <summary class={disclosure}>Standalone CLI <ChevronDown class="size-4 shrink-0 text-muted-foreground group-open:rotate-180" aria-hidden="true" /></summary>
      <div class="mt-2 mb-5 space-y-4">
        <p>Only for a standalone CLI install. On <strong>macOS and Linux</strong>, check for a newer release without installing it.</p>
        <Command command="ccp update --check" label="Copy CLI update check command" compact />
        <p>Install the update for your current release series.</p>
        <Command command="ccp update" label="Copy CLI update command" />
        <p class="text-sm">Rerun the <strong>installer</strong> for older clients, a new release series or an MCP bridge upgrade.</p>
        <p class="text-sm">Use PowerShell on <strong>Windows</strong> and the nightly installer for <strong>nightly builds</strong>.</p>
      </div>
    </details>
    <details class="group mt-1">
      <summary class={disclosure}>Managed client and MCP bridge <ChevronDown class="size-4 shrink-0 text-muted-foreground group-open:rotate-180" aria-hidden="true" /></summary>
      <div class="mt-2 space-y-4">
        <p>Update both components together. <strong>Do not run <code class="text-sm whitespace-nowrap">ccp update</code> here.</strong></p>
        <ol class="list-decimal space-y-1 pl-5 marker:text-muted-foreground">
          <li>Activate the bootstrap environment.</li>
          <li>Set <code class="text-sm text-foreground">STORE</code> to the absolute path of your configured store.</li>
        </ol>
        <Command command={'ccp-managed --store "$STORE" update'} label="Copy managed update command" compact />
      </div>
    </details>
  </div>
</section>
