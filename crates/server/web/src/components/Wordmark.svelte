<script lang="ts">
  const NAME = [{initial: 'C', rest: 'ephalopod '}, {initial: 'C', rest: 'oordination '}, {initial: 'P', rest: 'rotocol'}];
</script>

<span class="sr-only">Cephalopod Coordination Protocol</span>
  <span aria-hidden="true" class="inline-flex flex-wrap">{#each NAME as {initial, rest} (rest)}<span class="whitespace-nowrap"><span class="font-semibold">{initial}</span><span class="unfold text-muted-foreground"><span>{rest}</span></span></span>{/each}</span>
