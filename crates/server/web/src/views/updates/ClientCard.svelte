<script lang="ts">
  // Clients update on their own machines; the server never changes them.
  import Card from '../../lib/ui/Card.svelte';
  import CardContent from '../../lib/ui/CardContent.svelte';
  import CardHeader from '../../lib/ui/CardHeader.svelte';
  import Command from '../../lib/ui/Command.svelte';
</script>

<Card>
  <CardHeader title="Client updates" description="Run on each client machine. Server updates don't change clients." />
  <CardContent class="grid gap-5 md:grid-cols-2">
    <div class="space-y-2">
      <p class="text-sm font-medium">Standalone CLI</p>
      <Command command="ccp update" label="Copy CLI update command" />
      <p class="text-[13px] text-muted-foreground">Only for a standalone CLI install. This updates the client within its release series. Older clients and MCP bridge upgrades need the installer.</p>
    </div>
    <div class="space-y-2">
      <p class="text-sm font-medium">Managed client and MCP bridge</p>
      <p class="text-[13px] text-muted-foreground">Activate your bootstrap environment and set <code class="font-mono">STORE</code> to the absolute path of your configured store first.</p>
      <Command command={'ccp-managed --store "$STORE" update'} label="Copy managed update command" />
      <p class="text-[13px] text-muted-foreground">Keeps the client and MCP bridge in step. Don't use <code class="font-mono">ccp update</code> here.</p>
    </div>
  </CardContent>
</Card>
