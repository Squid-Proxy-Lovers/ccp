<script lang="ts">
  // Minimal disclosure menu: button + list, Escape/outside click close, arrow keys move.
  import type {Snippet} from 'svelte';
  import {cn} from './cn';
  let {trigger, children, label, description, align = 'start', side = 'bottom', class: className = '', open = $bindable(false), triggerClass = ''}: {
    trigger: Snippet; children: Snippet<[() => void]>; label: string; align?: 'start' | 'end'; side?: 'bottom' | 'top';
    class?: string; open?: boolean; triggerClass?: string; description?: string;
  } = $props();
  let root: HTMLDivElement;
  let button: HTMLButtonElement;
  const hintId = $props.id();
  const items = () => [...root.querySelectorAll<HTMLElement>('[role=menuitem], [role=menuitemradio]')]
    .filter(item => item.getAttribute('aria-disabled') !== 'true');
  function focus(item?: HTMLElement) {
    if (!open) return;
    (item ?? button).focus({preventScroll: true});
    item?.scrollIntoView({block: 'nearest'});
  }
  export function focusFirst() { focus(items()[0]); }
  const close = () => { open = false; button?.focus(); };
  function outside(event: PointerEvent) { if (open && !root.contains(event.target as Node)) open = false; }
  function focusout(event: FocusEvent) {
    if (open && event.relatedTarget instanceof Node && !root.contains(event.relatedTarget)) open = false;
  }
  let fromEnd = false;
  function keydown(event: KeyboardEvent) {
    if (!open && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
      event.preventDefault();
      fromEnd = event.key === 'ArrowUp';
      open = true;
      return;
    }
    if (!open) return;
    if (event.key === 'Escape') { event.preventDefault(); close(); return; }
    if (event.key === 'Tab') { close(); return; }
    if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    const list = items();
    const index = list.indexOf(document.activeElement as HTMLElement);
    if (event.key === 'Home') focus(list[0]);
    else if (event.key === 'End') focus(list.at(-1));
    else if (event.key === 'ArrowDown') focus(list[index + 1] ?? list[0]);
    else focus(index > 0 ? list[index - 1] : list.at(-1));
  }
  $effect(() => {
    if (open) queueMicrotask(() => {
      if (!open) return;
      const list = items();
      focus(fromEnd ? list.at(-1) : list[0]);
      fromEnd = false;
    });
  });
</script>
<svelte:window onpointerdown={outside} />
<div bind:this={root} class="relative min-w-0" role="presentation" onkeydown={keydown} onfocusout={focusout}>
  {#if description}<span id={hintId} hidden>{description}</span>{/if}
  <button bind:this={button} type="button" aria-haspopup="menu" aria-expanded={open} aria-label={label} aria-describedby={description ? hintId : undefined}
    class={cn('cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-ring', triggerClass)} onclick={() => (open = !open)}>
    {@render trigger()}
  </button>
  {#if open}
    <div role="menu" aria-label={label}
      class={cn('absolute z-50 max-h-[calc(100dvh-5.5rem)] overflow-y-auto overscroll-contain rounded-lg border bg-popover p-1 text-popover-foreground shadow-md',
        align === 'end' ? 'right-0' : 'left-0', side === 'top' ? 'bottom-full mb-1.5' : 'top-full mt-1.5', className)}>
      {@render children(close)}
    </div>
  {/if}
</div>
