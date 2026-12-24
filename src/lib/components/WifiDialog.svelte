<script lang="ts">
  import { LoaderCircle, RefreshCw, Search } from "@lucide/svelte";
  import type { WifiInfo } from "../types";
  import Modal from "./Modal.svelte";

  let {
    wifi,
    allowed,
    loading,
    ontoggle,
    onreload,
    onclose,
  }: {
    wifi: WifiInfo | null;
    allowed: string[];
    loading: boolean;
    ontoggle: (name: string, on: boolean) => void;
    onreload: () => void;
    onclose: () => void;
  } = $props();

  /** Kotak cari hanya muncul bila daftarnya cukup panjang. */
  const SEARCH_FROM = 9;
  let query = $state("");

  /** Yang sudah dicentang saat popup dibuka tampil di atas; urutannya tidak melompat saat mencentang. */
  // svelte-ignore state_referenced_locally
  const pinned = [...allowed];

  /** Wi-Fi tersimpan, ditambah yang pernah dipilih walau tidak tersimpan lagi. */
  const names = $derived.by(() => {
    const all = [...new Set([...(wifi?.saved ?? []), ...pinned, ...allowed])];
    const rank = (n: string) => (n === wifi?.status.ssid ? 0 : pinned.includes(n) ? 1 : 2);
    return all.sort((a, b) => rank(a) - rank(b));
  });
  const searchable = $derived(names.length >= SEARCH_FROM);
  const shown = $derived.by(() => {
    const q = searchable ? query.trim().toLowerCase() : "";
    return q ? names.filter((n) => n.toLowerCase().includes(q)) : names;
  });
</script>

<Modal title="Pilih Wi-Fi untuk mengunduh" {onclose}>
  <p class="-mt-2 text-[13px] text-muted">Centang Wi-Fi yang boleh dipakai mengunduh. Bila tidak ada yang dicentang, semua jaringan boleh.</p>

  {#if searchable}
    <div class="relative mt-4">
      <Search class="pointer-events-none absolute left-3.5 top-1/2 size-4 -translate-y-1/2 text-muted" />
      <input class="input h-10 pl-10" placeholder="Cari nama Wi-Fi" aria-label="Cari nama Wi-Fi" bind:value={query} />
    </div>
  {/if}

  {#if names.length}
    <ul class="mt-4 max-h-[min(22rem,calc(100vh-22rem))] min-h-24 divide-y divide-line overflow-y-auto overscroll-contain rounded-2xl border border-line">
      {#each shown as name (name)}
        {const on = $derived(allowed.includes(name))}
        <li>
          <label class="flex min-h-11 cursor-pointer items-center gap-3 px-4 py-2.5 text-sm {on ? 'bg-accent-soft' : 'hover:bg-fg/5'}">
            <input type="checkbox" checked={on} onchange={(e) => ontoggle(name, e.currentTarget.checked)} class="shrink-0 accent-[var(--accent)]" />
            <span class="min-w-0 flex-1 truncate" title={name}>{name}</span>
            {#if wifi?.status.ssid === name}<span class="shrink-0 rounded-md bg-fg/5 px-1.5 py-0.5 text-[10px] font-semibold text-muted">Sekarang</span>{/if}
          </label>
        </li>
      {:else}
        <li class="px-4 py-6 text-center text-[13px] text-muted">Tidak ada Wi-Fi bernama "{query.trim()}".</li>
      {/each}
    </ul>
  {:else if loading}
    <p class="mt-4 flex items-center gap-2 text-[13px] text-muted"><LoaderCircle class="size-4 animate-spin" /> Membaca Wi-Fi…</p>
  {:else}
    <p class="mt-4 text-[13px] text-muted">Belum ada Wi-Fi tersimpan yang terbaca di komputer ini.</p>
  {/if}

  <div class="mt-5 flex items-center justify-between gap-3">
    <button class="btn-ghost px-3 text-xs text-muted" onclick={onreload} disabled={loading}>
      <RefreshCw class="size-3.5 {loading ? 'animate-spin' : ''}" /> Muat ulang
    </button>
    <div class="flex items-center gap-3">
      <span class="text-[13px] text-muted" aria-live="polite">{allowed.length ? `${allowed.length} dipilih` : "Semua boleh"}</span>
      <button class="btn-primary" onclick={onclose}>Selesai</button>
    </div>
  </div>
</Modal>
