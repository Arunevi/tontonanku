<script lang="ts" generics="T extends string">
  let { options, value, onchange, size = "md" }: {
    options: { value: T; label: string }[];
    value: T;
    onchange: (v: T) => void;
    size?: "sm" | "md";
  } = $props();
</script>

<div class="inline-flex max-w-full flex-wrap rounded-xl border border-line bg-sunken p-1" role="radiogroup">
  {#each options as o (o.value)}
    <button
      role="radio"
      aria-checked={value === o.value}
      class="whitespace-nowrap rounded-lg px-3.5 font-medium transition-all duration-200
        {size === 'sm' ? 'h-7 text-xs' : 'h-8 text-[13px]'}
        {value === o.value ? 'bg-elevated text-fg shadow-sm ring-1 ring-line' : 'text-muted hover:text-fg'}"
      onclick={() => onchange(o.value)}>{o.label}</button
    >
  {/each}
</div>
