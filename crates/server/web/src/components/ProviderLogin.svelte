<script lang="ts">
  import {onMount} from 'svelte';
  import DiscordMark from './DiscordMark.svelte';
  import PixelArt from './PixelArt.svelte';
  import Button from '../lib/ui/Button.svelte';
  import {app as panelApp} from '../lib/app.svelte';
  import {mountedView} from '../lib/viewLifecycle.js';
  import {enabledProviders, oauthPath, providers, startProvider} from '../lib/oauth.js';

  let {available = $bindable(false), ready = $bindable(false)}: {available: boolean; ready: boolean} = $props();
  const app = mountedView(panelApp);
  let enabled = $state<(keyof typeof providers)[]>([]);
  onMount(() => {
    void app.wire(oauthPath + 'providers').then(result => {
      enabled = enabledProviders(result) as (keyof typeof providers)[];
      available = enabled.length > 0;
    }).catch(() => { enabled = []; }).finally(() => { ready = true; });
  });
</script>

{#if enabled.length}
  <div class="mt-7 grid gap-3">
    {#each enabled as provider}
      <Button variant={provider === 'discord' ? 'default' : 'outline'} size="lg" class="h-12 w-full gap-2.5"
        disabled={app.busy} busy={app.working(provider)}
        onclick={() => app.run(() => startProvider(app, provider, 'login'), provider)}>
        {#if provider === 'discord'}<DiscordMark />{:else}<PixelArt icon="channel" class="w-4" />{/if}
        Continue with {providers[provider]}
      </Button>
    {/each}
  </div>
{/if}
