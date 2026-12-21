<script lang="ts">
  import { CircleAlert, CircleCheck, Circle, LoaderCircle, RotateCcw, Wrench } from "@lucide/svelte";
  import { formatBytes } from "../format";
  import { store } from "../store.svelte";
  import { isAndroid } from "../api";

  /** `compact` dipakai sebagai kartu di halaman Unduh/Pengaturan; selain itu sebagai isi dialog. */
  let { compact = false }: { compact?: boolean } = $props();

  const tools = $derived(store.tools?.tools ?? []);
  const p = $derived(store.toolsProgress);
  const installing = $derived(!!store.tools?.installing);
  const percent = $derived(p?.total ? Math.min(100, (p.downloaded / p.total) * 100) : null);

  function stateOf(name: string): "ready" | "active" | "waiting" {
    if (tools.find((t) => t.name === name)?.ready) return "ready";
    if (installing && p?.tool === name && !p.done) return "active";
    return "waiting";
  }
</script>

<div class={compact ? "card p-5" : ""}>
  <div class="flex items-start gap-3">
    <div class="grid size-10 shrink-0 place-items-center rounded-xl bg-accent-soft text-accent">
      <Wrench class="size-5" />
    </div>
    <div class="min-w-0 flex-1">
      <p class="text-sm font-semibold">{installing ? "Menyiapkan alat pengunduh…" : "Alat pengunduh belum lengkap"}</p>
      <p class="mt-0.5 text-[13px] text-muted">
        {#if isAndroid}
          yt-dlp, ffmpeg, dan QuickJS sudah ada di dalam aplikasi dan sedang disiapkan. Ini hanya lama saat pertama dibuka.
        {:else}
          Supaya penginstal kecil, yt-dlp, ffmpeg, dan Deno diunduh sekali saat pertama dibuka (sekitar 130 MB). Video yang sudah ada tetap bisa ditonton tanpa alat ini.
        {/if}
      </p>
    </div>
  </div>

  <ul class="mt-4 flex flex-col gap-2">
    {#each tools as t (t.name)}
      {const st = $derived(stateOf(t.name))}
      <li class="flex items-center gap-3 text-[13px]">
        {#if st === "ready"}
          <CircleCheck class="size-4 shrink-0 text-emerald-500" />
        {:else if st === "active"}
          <LoaderCircle class="size-4 shrink-0 animate-spin text-accent" />
        {:else}
          <Circle class="size-4 shrink-0 text-muted/50" />
        {/if}
        <span class="flex-1 {st === 'ready' ? '' : 'text-muted'}">{t.label}</span>
        {#if st === "active" && p}
          <span class="tabular-nums text-xs text-muted">
            {p.stage === "Mengunduh" ? `${formatBytes(p.downloaded)}${p.total ? ` / ${formatBytes(p.total)}` : ""}` : p.stage}
          </span>
        {/if}
      </li>
    {/each}
  </ul>

  {#if installing}
    <div class="mt-3 h-1.5 overflow-hidden rounded-full bg-fg/8">
      <div
        class="h-full rounded-full bg-accent transition-[width] duration-300 {percent == null ? 'progress-stripes w-full' : ''}"
        style={percent != null ? `width: ${percent}%` : ""}
      ></div>
    </div>
    {#if p}<p class="mt-1.5 text-xs text-muted">Alat {p.index} dari {p.count}</p>{/if}
  {/if}

  {#if store.toolsError && !installing}
    <div class="mt-4 flex items-start gap-2 rounded-xl bg-accent-soft px-3 py-2.5 text-[13px] text-accent">
      <CircleAlert class="mt-0.5 size-4 shrink-0" />
      <p class="flex-1">{store.toolsError}</p>
    </div>
  {/if}

  {#if !installing}
    <div class="mt-4 flex justify-end">
      <button class="btn-primary h-9" onclick={() => store.installTools()}>
        <RotateCcw class="size-4" />
        {store.toolsError ? "Coba lagi" : isAndroid ? "Siapkan alat" : "Unduh alat"}
      </button>
    </div>
  {/if}
</div>
