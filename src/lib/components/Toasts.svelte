<script lang="ts">
  import { Check, CircleAlert, CircleCheck, Copy, Info, X } from "@lucide/svelte";
  import { fly } from "svelte/transition";
  import { copyText } from "../clipboard";
  import { store, type Toast } from "../store.svelte";

  let copied = $state<number | null>(null);

  async function copy(t: Toast) {
    if (t.copy && (await copyText(t.copy))) {
      copied = t.id;
      setTimeout(() => copied === t.id && (copied = null), 2000);
    }
  }
</script>

<!-- Naik sedikit saat pemutar mini tampil di pojok kanan bawah. -->
<div
  class="pointer-events-none fixed right-6 z-[100] flex w-[360px] flex-col gap-3 transition-[bottom] duration-300 {store.player?.mode === 'mini'
    ? 'bottom-[300px]'
    : 'bottom-6'}"
>
  {#each store.toasts as t (t.id)}
    <div
      class="pointer-events-auto flex gap-3 rounded-2xl border border-line bg-elevated/95 p-4 shadow-card backdrop-blur-xl"
      transition:fly={{ y: 16, duration: 280 }}
      role="status"
    >
      <div class="mt-0.5 shrink-0">
        {#if t.tone === "error"}
          <CircleAlert class="size-5 text-accent" />
        {:else if t.tone === "success"}
          <CircleCheck class="size-5 text-emerald-500" />
        {:else}
          <Info class="size-5 text-sky-400" />
        {/if}
      </div>
      <div class="min-w-0 flex-1">
        <p class="text-sm font-semibold">{t.title}</p>
        {#if t.message}<p class="mt-0.5 line-clamp-4 select-text text-[13px] text-muted">{t.message}</p>{/if}
        {#if t.copy}
          <button class="mt-2 inline-flex items-center gap-1.5 text-[13px] font-semibold text-accent hover:underline" onclick={() => copy(t)}>
            {#if copied === t.id}<Check class="size-3.5" /> Tersalin{:else}<Copy class="size-3.5" /> Salin error{/if}
          </button>
        {/if}
        {#if t.action}
          <button
            class="mt-2 text-[13px] font-semibold text-accent hover:underline"
            onclick={() => {
              t.action?.run();
              store.dismiss(t.id);
            }}>{t.action.label}</button
          >
        {/if}
      </div>
      <button class="icon-btn -mr-2 -mt-2 size-7" onclick={() => store.dismiss(t.id)} aria-label="Tutup">
        <X class="size-4" />
      </button>
    </div>
  {/each}
</div>
