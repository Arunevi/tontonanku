<script lang="ts">
  import { CircleAlert, CircleCheck, Info, X } from "@lucide/svelte";
  import { fly } from "svelte/transition";
  import { store } from "../store.svelte";
</script>

<div class="pointer-events-none fixed bottom-6 right-6 z-[100] flex w-[360px] flex-col gap-3">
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
        {#if t.message}<p class="mt-0.5 line-clamp-3 text-[13px] text-muted">{t.message}</p>{/if}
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
