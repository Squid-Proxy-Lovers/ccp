<script lang="ts">
  import Dialog from './Dialog.svelte';
  import Button from './Button.svelte';
  import {confirmState} from './confirm.svelte';
  let open = $state(false);
  let opener: Element | null = null;
  $effect(() => {
    if (confirmState.current && !open) { opener = document.activeElement; open = true; }
  });
  function settle(ok: boolean) {
    const request = confirmState.current;
    confirmState.current = null;
    open = false;
    request?.resolve(ok);
    if (opener instanceof HTMLElement && opener.isConnected) opener.focus();
  }
</script>
<Dialog bind:open title={confirmState.current?.title ?? ''} onclose={() => { if (confirmState.current) settle(false); }}>
  <p class="text-sm leading-relaxed text-pretty text-muted-foreground">{confirmState.current?.body}</p>
  {#if confirmState.current?.details}
    <dl class="grid min-w-0 gap-3 text-sm">
      {#each confirmState.current.details as item (item.label)}
        <div>
          <dt class="text-xs text-muted-foreground">{item.label}</dt>
          <dd class={item.identifier ? 'font-mono text-[11px] leading-5 select-all sm:text-xs' : 'font-emphasis'}><bdi>{item.value}</bdi></dd>
        </div>
      {/each}
    </dl>
  {/if}
  {#snippet footer()}
    <Button variant="outline" onclick={() => settle(false)}>Cancel</Button>
    <Button variant={confirmState.current?.destructive ? 'destructive' : 'default'} onclick={() => settle(true)}>{confirmState.current?.confirm}</Button>
  {/snippet}
</Dialog>
