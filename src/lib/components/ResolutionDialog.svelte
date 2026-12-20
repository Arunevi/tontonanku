<script lang="ts">
  import { Check, Clock, Music, Video as VideoIcon } from "@lucide/svelte";
  import { onMount, untrack } from "svelte";
  import { formatDuration, qualityChoices, qualityLabel } from "../format";
  import type { Entry, Quality } from "../types";
  import Modal from "./Modal.svelte";

  let {
    entry,
    downloaded,
    queued,
    preselect,
    onconfirm,
    onclose,
  }: {
    entry: Entry;
    downloaded: string[];
    queued: string[];
    preselect: Quality[];
    onconfirm: (qualities: Quality[]) => void;
    onclose: () => void;
  } = $props();

  // Resolusi dari sumber bila diketahui; selain itu pilihan umum.
  const options = $derived<Quality[]>(
    entry.heights?.length ? [...entry.heights.map((h) => `${h}p` as Quality), "audio"] : qualityChoices,
  );
  const exists = $derived(downloaded.length > 0);

  function stateOf(q: string): "have" | "queued" | null {
    if (downloaded.includes(q) || (q === "best" && exists)) return "have";
    if (queued.includes(q)) return "queued";
    return null;
  }

  /** Memetakan pilihan di form (mis. "Terbaik", "1080p") ke resolusi yang benar-benar ada. */
  function mapPreselect(q: Quality, opts: Quality[]): Quality | null {
    if (opts.includes(q)) return q;
    const heights = opts.filter((o) => o.endsWith("p")).map((o) => parseInt(o, 10));
    if (!heights.length) return null;
    if (q === "best") return `${Math.max(...heights)}p`;
    const want = parseInt(q, 10);
    const lower = heights.filter((h) => h <= want);
    return `${lower.length ? Math.max(...lower) : Math.min(...heights)}p`;
  }

  let selected = $state<Set<string>>(
    untrack(() => {
      const set = new Set<string>();
      for (const q of preselect) {
        const m = mapPreselect(q, options);
        if (m && !stateOf(m)) set.add(m);
      }
      return set;
    }),
  );

  function toggle(q: string) {
    const next = new Set(selected);
    if (next.has(q)) next.delete(q);
    else next.add(q);
    selected = next;
  }

  let confirmEl = $state<HTMLButtonElement>();
  onMount(() => confirmEl?.focus());
</script>

<Modal title={exists ? "Unduh resolusi lain" : "Pilih resolusi"} {onclose} width="max-w-md">
  <div class="-mt-2 rounded-2xl bg-sunken p-4">
    <p class="line-clamp-2 text-sm font-semibold">{entry.title}</p>
    <p class="mt-0.5 text-xs text-muted">
      {entry.duration ? formatDuration(entry.duration) : ""}{exists ? ` · sudah ada: ${downloaded.map(qualityLabel).join(", ")}` : ""}
    </p>
  </div>

  <p class="mt-4 text-xs font-semibold uppercase tracking-wider text-muted">Bisa pilih lebih dari satu</p>
  <div class="mt-2 overflow-hidden rounded-2xl border border-line">
    {#each options as q (q)}
      {const st = $derived(stateOf(q))}
      {const on = $derived(selected.has(q))}
      <button
        class="flex w-full items-center gap-3 border-b border-line px-4 py-2.5 text-left text-sm last:border-0 {st ? 'cursor-default opacity-60' : 'hover:bg-fg/5'}"
        disabled={!!st}
        onclick={() => toggle(q)}
      >
        <span class="grid size-5 shrink-0 place-items-center rounded-md border transition-colors {on || st === 'have' ? 'border-accent bg-accent text-white' : 'border-line'}">
          {#if on || st === "have"}<Check class="size-3.5" strokeWidth={3} />{/if}
        </span>
        {#if q === "audio"}<Music class="size-4 text-muted" />{:else}<VideoIcon class="size-4 text-muted" />{/if}
        <span class="flex-1 font-medium">{qualityLabel(q)}</span>
        {#if st === "have"}
          <span class="text-xs text-muted">Sudah ada</span>
        {:else if st === "queued"}
          <span class="flex items-center gap-1 text-xs text-muted"><Clock class="size-3.5" /> Di antrean</span>
        {/if}
      </button>
    {/each}
  </div>
  {#if !entry.heights?.length}
    <p class="mt-2 text-xs text-muted">Daftar resolusi sumber tidak terbaca, jadi yang tampil pilihan umum. Bila tidak tersedia, dipakai resolusi terdekat di bawahnya.</p>
  {/if}

  <div class="mt-5 flex items-center justify-between gap-3">
    <p class="text-xs text-muted">{selected.size} dipilih</p>
    <div class="flex gap-2">
      <button class="btn-ghost" onclick={onclose}>Batal</button>
      <button bind:this={confirmEl} class="btn-primary" disabled={!selected.size} onclick={() => onconfirm([...selected] as Quality[])}>
        Unduh {selected.size > 1 ? `${selected.size} resolusi` : ""}
      </button>
    </div>
  </div>
</Modal>
