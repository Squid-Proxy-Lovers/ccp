<script lang="ts">
  import {onMount} from 'svelte';
  import {ArrowUpRight} from '@lucide/svelte';
  import Button from '../lib/ui/Button.svelte';
  import {app as panelApp} from '../lib/app.svelte';
  import {mountedView} from '../lib/viewLifecycle.js';
  import {enabledProviders, oauthPath, providers, startProvider} from '../lib/oauth.js';

  const app = mountedView(panelApp);
  let enabled = $state<(keyof typeof providers)[]>([]);
  onMount(() => {
    void app.wire(oauthPath + 'providers').then(result => {
      enabled = enabledProviders(result) as (keyof typeof providers)[];
    }).catch(() => { enabled = []; });
  });
</script>

{#if enabled.length}
  <div class="mt-5 grid gap-2 border-t pt-5">
    <p class="mb-1 text-sm text-muted-foreground">Or use a linked account</p>
    {#each enabled as provider}
      <Button variant="outline" size="lg" disabled={app.busy} busy={app.working(provider)}
        onclick={() => app.run(() => startProvider(app, provider, 'login'), provider)}>
        Continue with {providers[provider]} <ArrowUpRight aria-hidden="true" />
      </Button>
    {/each}
  </div>
{/if}
