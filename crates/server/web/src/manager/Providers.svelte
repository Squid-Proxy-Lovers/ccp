<script lang="ts">
  import {tick} from 'svelte';
  import {ChevronRight} from '@lucide/svelte';
  import Button from '../lib/ui/Button.svelte';
  import {native, providers, type Provider} from './manager';

  let {provider, pairing, chatgpt, busy, prepare, connect, cancel}: {
    provider?: Provider; pairing: string; chatgpt: boolean; busy: boolean;
    prepare: (provider: Provider, chatgpt?: boolean) => void;
    connect: () => void; cancel: () => void;
  } = $props();

  const choices: {id: Provider; name: string; detail: string; chatgpt?: boolean}[] = [
    {id: 'claude_code', name: providers.claude_code, detail: 'Personal Anthropic API key, API billing only'},
    {id: 'codex_cli', name: providers.codex_cli, detail: 'Fresh device sign-in on the host'},
    {id: 'claude', name: 'Claude API', detail: 'Anthropic API billing'},
    {id: 'codex', name: 'OpenAI API', detail: 'OpenAI API billing'},
    {id: 'codex', name: 'Continue with ChatGPT', detail: 'Plan or credits on eligible local installs', chatgpt: true},
  ];
  let panel: HTMLDivElement;
  $effect(() => {
    const target = pairing ? 'h3' : 'button';
    void tick().then(() => panel?.querySelector<HTMLElement>(target)?.focus());
  });
</script>

<div bind:this={panel} class="grid min-w-0 gap-3 text-[13px] leading-5">
  {#if pairing && provider}
    {#if native(provider)}
      <h3 tabindex="-1" class="text-sm font-semibold">Connect {providers[provider]}</h3>
      <p>Run this in your private terminal on the CCP host. Replace both paths.</p>
      <code class="rounded-md bg-muted p-2 text-xs select-all">python3 -I -S connector.py {provider} /absolute/private/directory /absolute/path/to/{provider === 'claude_code' ? 'claude' : 'codex'}</code>
      <p>For CLI skills add <code>--skills</code> and configure read-only access at the terminal.</p>
      <p>Enter this full code at the private prompt.
        {#if provider === 'claude_code'}
          Use your personal Anthropic API key. Claude Code runs with <code>--bare</code> and uses API billing only.
        {:else}
          Complete a fresh Codex device sign-in on the host.
        {/if}
      </p>
    {:else if chatgpt}
      <h3 tabindex="-1" class="text-sm font-semibold">Sign in with ChatGPT</h3>
      <p>Run the <code>chatgpt</code> connector on your own CCP host. Enter the full pairing code in its private prompt. Open the sign-in link on that machine.</p>
    {:else}
      <h3 tabindex="-1" class="text-sm font-semibold">Connect {providers[provider]} via API key</h3>
      <p>Run the {provider} connector on the CCP host. Enter this pairing code and your provider key in its private prompts.</p>
    {/if}
    <code class="rounded-md bg-muted p-2 text-xs break-all select-all">{pairing}</code>
    <p class="text-xs text-muted-foreground">Wait for Ready before connecting. Keep credentials in your own terminal.
      {#if native(provider)}Connect sends a fixed verification request that may be billable.{:else}Connect checks model availability.{/if}
    </p>
    <div class="flex flex-wrap justify-end gap-2">
      <Button class="max-xl:min-h-11" variant="ghost" onclick={cancel}>Cancel</Button>
      <Button class="max-xl:min-h-11" {busy} onclick={connect}>Connect</Button>
    </div>
  {:else}
    <h3 class="text-sm font-semibold">Connect a provider</h3>
    <p class="text-muted-foreground">Requires a private connector on the CCP host. Only previewed topics and a fixed task list go to the provider for routing.</p>
    <div class="grid gap-1">
      {#each choices as choice, index}
        <button type="button" aria-label={choice.name} aria-describedby={'provider-detail-' + index} disabled={busy}
          class="flex min-h-11 cursor-pointer items-center justify-between gap-2 rounded-lg bg-muted/50 px-3 py-2.5 text-left hover:bg-foreground/10 focus-visible:outline-ring disabled:opacity-50"
          onclick={() => prepare(choice.id, choice.chatgpt)}>
          <span><span class="block font-medium">{choice.name}</span>
            <span id={'provider-detail-' + index} class="block text-xs text-muted-foreground">{choice.detail}</span></span>
          <ChevronRight class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        </button>
      {/each}
    </div>
    <Button class="justify-self-end max-xl:min-h-11" variant="ghost" onclick={cancel}>Cancel</Button>
  {/if}
</div>
