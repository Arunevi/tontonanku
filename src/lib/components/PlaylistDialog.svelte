<script lang="ts">
  import { Check, ListVideo, Play } from "@lucide/svelte";
  import { formatDuration } from "../format";
  import { untrack } from "svelte";
  import type { Entry, InspectResult } from "../types";
  import Modal from "./Modal.svelte";

  let { result, onconfirm, onclose }: { result: InspectResult; onconfirm: (entries: Entry[]) => void; onclose: () => void } =
    $props();

  const existing = $derived(new Set(result.existingIds));
  const available = $derived(result.entries.filter((e) => !existing.has(e.id)));
  const current = $derived(result.entries.find((e) => e.id === result.currentId) ?? null);

  // Awalnya semua video yang belum ada langsung terpilih.
  let selected = $state(untrack(() => new Set(result.entries.filter((e) => !result.existingIds.includes(e.id)).map((e) => e.id))));

  const chosen = $derived(available.filter((e) => selected.has(e.id)));
  const chosenDuration = $derived(chosen.reduce((s, e) => s + (e.duration ?? 0), 0));
  const allSelected = $derived(chosen.length === available.length);

  function toggle(id: string) {
    const next = new Set(selected);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selected = next;
  }

  function toggleAll() {
    selected = allSelected ? new Set() : new Set(available.map((e) => e.id));
  }
</script>

<Modal title="Tautan ini berisi playlist" {onclose} width="max-w-xl">
  <div class="-mt-2 flex items-center gap-3 rounded-2xl bg-sunken p-4">
    <div class="grid size-11 shrink-0 place-items-center rounded-xl bg-accent-soft text-accent">
      <ListVideo class="size-5" />
    </div>
    <div class="min-w-0">
      <p class="truncate text-sm font-semibold">{result.playlistTitle ?? "Playlist"}</p>
      <p class="text-xs text-muted">
        {result.entries.length} video{existing.size ? ` · ${existing.size} sudah ada di galeri/antrean` : ""}
      </p>
    </div>
  </div>

  {#if current && !existing.has(current.id)}
    <button
      class="mt-3 flex w-full items-center gap-3 rounded-2xl border border-line p-4 text-left transition-colors hover:border-accent/50 hover:bg-accent-soft"
      onclick={() => onconfirm([current])}
    >
      <Play class="size-5 shrink-0 text-accent" />
      <div class="min-w-0 flex-1">
        <p class="text-sm font-semibold">Unduh video ini saja</p>
        <p class="truncate text-xs text-muted">{current.title}</p>
      </div>
    </button>
  {/if}

  <div class="mt-4 flex items-center justify-between">
    <p class="text-xs font-semibold uppercase tracking-wider text-muted">Pilih video</p>
    {#if available.length}
      <button class="text-xs font-semibold text-accent hover:underline" onclick={toggleAll}>
        {allSelected ? "Kosongkan pilihan" : "Pilih semua"}
      </button>
    {/if}
  </div>
  <div class="mt-2 max-h-72 overflow-y-auto rounded-2xl border border-line">
    {#each result.entries as e, i (e.id)}
      {const have = $derived(existing.has(e.id))}
      {const on = $derived(selected.has(e.id))}
      <button
        class="flex w-full items-center gap-3 border-b border-line px-4 py-2.5 text-left text-sm last:border-0 {have
          ? 'cursor-default opacity-50'
          : 'hover:bg-fg/5'}"
        disabled={have}
        onclick={() => toggle(e.id)}
      >
        <span class="w-5 text-right text-xs tabular-nums text-muted">{i + 1}</span>
        <span
          class="grid size-5 shrink-0 place-items-center rounded-md border transition-colors {on && !have
            ? 'border-accent bg-accent text-white'
            : 'border-line'}"
        >
          {#if on && !have}<Check class="size-3.5" strokeWidth={3} />{/if}
        </span>
        <span class="min-w-0 flex-1 truncate {e.id === result.currentId ? 'font-semibold' : ''}">{e.title}</span>
        <span class="shrink-0 text-xs tabular-nums text-muted">{have ? "Sudah ada" : e.duration ? formatDuration(e.duration) : ""}</span>
      </button>
    {/each}
  </div>

  <div class="mt-5 flex items-center justify-between gap-3">
    <p class="text-xs text-muted">{chosen.length} dipilih{chosenDuration ? ` · ${formatDuration(chosenDuration)}` : ""}</p>
    <div class="flex gap-2">
      <button class="btn-ghost" onclick={onclose}>Batal</button>
      <button class="btn-primary" disabled={!chosen.length} onclick={() => onconfirm(chosen)}>
        {allSelected && chosen.length > 1 ? `Unduh semua (${chosen.length} video)` : `Unduh ${chosen.length} video`}
      </button>
    </div>
  </div>
</Modal>
