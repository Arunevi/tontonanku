<script lang="ts">
  import { CircleCheck, FolderOpen, HardDrive, Heart, LoaderCircle, Music, RefreshCw, Trash2, X } from "@lucide/svelte";
  import { onMount } from "svelte";
  import { api } from "../api";
  import { formatBytes, formatDuration, formatRelative } from "../format";
  import { store } from "../store.svelte";
  import type { StorageOverview, StorageVideo } from "../types";
  import Modal from "../components/Modal.svelte";

  type Filter = "all" | "watched" | "stale" | "multi" | "external";
  type Sort = "size" | "stale" | "newest";

  let data = $state<StorageOverview | null>(null);
  let loading = $state(true);
  let filter = $state<Filter>("all");
  let sort = $state<Sort>("size");
  let channel = $state<string | null>(null);
  let selected = $state<Set<string>>(new Set());
  let orphanSel = $state<Set<string>>(new Set());
  let confirming = $state(false);
  let deleteExternal = $state(false);
  let busy = $state(false);

  const DAY = 86400000;
  const MONTH = 30 * DAY;

  async function load() {
    loading = true;
    try {
      data = await api.storageOverview();
      const ids = new Set(data.videos.map((v) => v.id));
      selected = new Set([...selected].filter((id) => ids.has(id)));
      orphanSel = new Set();
    } catch (e) {
      store.error(e, "Ringkasan penyimpanan gagal dimuat");
    } finally {
      loading = false;
    }
  }

  onMount(load);

  const lastUse = (v: StorageVideo) => v.lastPlayedAt ?? v.downloadedAt;

  const channels = $derived.by(() => {
    if (!data) return [];
    const map = new Map<string, number>();
    for (const v of data.videos) if (!v.external) map.set(v.channel || "Tanpa kanal", (map.get(v.channel || "Tanpa kanal") ?? 0) + v.totalSize);
    return [...map.entries()].sort((a, b) => b[1] - a[1]).slice(0, 8);
  });
  const maxChannel = $derived(channels[0]?.[1] ?? 1);

  const list = $derived.by(() => {
    if (!data) return [];
    const now = Date.now();
    let l = data.videos.filter((v) => {
      if (channel && (v.channel || "Tanpa kanal") !== channel) return false;
      switch (filter) {
        case "watched":
          return v.watched >= 0.9;
        case "stale":
          return now - lastUse(v) > MONTH;
        case "multi":
          return v.files.length > 1;
        case "external":
          return v.external;
        default:
          return true;
      }
    });
    l = [...l];
    if (sort === "stale") l.sort((a, b) => lastUse(a) - lastUse(b));
    else if (sort === "newest") l.sort((a, b) => b.downloadedAt - a.downloadedAt);
    else l.sort((a, b) => b.totalSize - a.totalSize);
    return l;
  });

  const counts = $derived.by(() => {
    const v = data?.videos ?? [];
    const now = Date.now();
    return {
      all: v.length,
      watched: v.filter((x) => x.watched >= 0.9).length,
      stale: v.filter((x) => now - lastUse(x) > MONTH).length,
      multi: v.filter((x) => x.files.length > 1).length,
      external: v.filter((x) => x.external).length,
    };
  });

  const selectedVideos = $derived(data?.videos.filter((v) => selected.has(v.id)) ?? []);
  const selectedSize = $derived(selectedVideos.filter((v) => !v.external || deleteExternal).reduce((s, v) => s + v.totalSize, 0));
  const selectedExternal = $derived(selectedVideos.some((v) => v.external));
  const allShownSelected = $derived(list.length > 0 && list.every((v) => selected.has(v.id)));

  function toggle(id: string) {
    const next = new Set(selected);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selected = next;
  }

  function toggleAllShown() {
    const next = new Set(selected);
    if (allShownSelected) list.forEach((v) => next.delete(v.id));
    else list.forEach((v) => next.add(v.id));
    selected = next;
  }

  async function deleteSelected() {
    busy = true;
    let freed = 0;
    let failed = 0;
    for (const v of selectedVideos) {
      try {
        await api.deleteVideo(v.id, !v.external || deleteExternal);
        if (!v.external || deleteExternal) freed += v.totalSize;
        if (store.player?.video.id === v.id) store.stopPlayer();
        store.removeFromQueue(v.id);
      } catch {
        failed++;
      }
    }
    busy = false;
    confirming = false;
    selected = new Set();
    store.toast({
      tone: failed ? "error" : "success",
      title: `${formatBytes(freed, 1)} dikosongkan`,
      message: failed ? `${failed} video gagal dihapus.` : undefined,
    });
    store.bumpLibrary();
    await load();
  }

  async function deleteRendition(v: StorageVideo, label: string, size: number) {
    try {
      await api.deleteVideoFile(v.id, label);
      store.toast({ tone: "success", title: `Berkas ${label} dihapus`, message: `${v.title} · ${formatBytes(size, 1)} dikosongkan` });
      store.bumpLibrary();
      await load();
    } catch (e) {
      store.error(e);
    }
  }

  async function deleteOrphans() {
    if (!data) return;
    busy = true;
    try {
      const freed = await api.deleteOrphanFiles([...orphanSel]);
      store.toast({ tone: "success", title: `${formatBytes(freed, 1)} dikosongkan`, message: "Berkas sisa dihapus." });
      await load();
    } catch (e) {
      store.error(e);
    } finally {
      busy = false;
    }
  }

  function toggleOrphan(p: string) {
    const next = new Set(orphanSel);
    if (next.has(p)) next.delete(p);
    else next.add(p);
    orphanSel = next;
  }

  function playVideo(id: string) {
    api.getVideo(id).then((v) => store.play(v)).catch((e) => store.error(e));
  }

  const disk = $derived.by(() => {
    if (!data?.diskTotal || data.diskFree == null) return null;
    const total = data.diskTotal;
    const ttk = Math.min(data.librarySize, total);
    const other = Math.max(0, total - data.diskFree - ttk);
    return { total, ttk, other, free: data.diskFree, pct: (n: number) => `${(n / total) * 100}%` };
  });

  const filters: { id: Filter; label: string }[] = [
    { id: "all", label: "Semua" },
    { id: "watched", label: "Sudah ditonton" },
    { id: "stale", label: "Tidak dibuka 30 hari" },
    { id: "multi", label: "Punya beberapa resolusi" },
    { id: "external", label: "Impor di luar folder" },
  ];
</script>

<header class="flex flex-wrap items-end justify-between gap-x-6 gap-y-3 pt-4">
  <div>
    <h1 class="page-title">Penyimpanan</h1>
    <p class="mt-1 text-sm text-muted">Lihat apa yang memakan ruang, lalu kosongkan yang tidak perlu.</p>
  </div>
  <button class="btn-soft shrink-0" onclick={load} disabled={loading}>
    {#if loading}<LoaderCircle class="size-4 animate-spin" />{:else}<RefreshCw class="size-4" />{/if} Muat ulang
  </button>
</header>

{#if !data && loading}
  <p class="mt-8 flex items-center gap-2 text-sm text-muted"><LoaderCircle class="size-4 animate-spin" /> Menghitung ukuran berkas…</p>
{:else if data}
  <section class="card mt-8 p-4 md:p-6">
    <div class="flex flex-wrap items-end justify-between gap-4">
      <div>
        <p class="text-xs font-semibold uppercase tracking-wider text-muted">Dipakai TontonanKu</p>
        <p class="mt-1 font-display text-3xl font-bold">{formatBytes(data.librarySize, 1)}</p>
        <p class="mt-1 text-[13px] text-muted">{data.videos.length} video{data.orphansSize ? ` · ${formatBytes(data.orphansSize, 1)} berkas sisa` : ""}</p>
      </div>
      {#if disk}
        <p class="text-right text-[13px] text-muted">Sisa ruang disk<br /><span class="font-display text-xl font-semibold text-fg">{formatBytes(disk.free, 1)}</span> dari {formatBytes(disk.total, 0)}</p>
      {/if}
    </div>
    {#if disk}
      <div class="mt-5 flex h-3 overflow-hidden rounded-full bg-fg/10" role="img" aria-label="Pemakaian disk">
        <div class="h-full bg-accent" style="width: {disk.pct(disk.ttk)}" title="TontonanKu {formatBytes(disk.ttk, 1)}"></div>
        <div class="h-full bg-fg/30" style="width: {disk.pct(disk.other)}" title="Lainnya {formatBytes(disk.other, 1)}"></div>
      </div>
      <div class="mt-2 flex flex-wrap gap-x-5 gap-y-1 text-xs text-muted">
        <span class="flex items-center gap-1.5"><span class="size-2.5 rounded-full bg-accent"></span> TontonanKu</span>
        <span class="flex items-center gap-1.5"><span class="size-2.5 rounded-full bg-fg/30"></span> Aplikasi dan berkas lain</span>
        <span class="flex items-center gap-1.5"><span class="size-2.5 rounded-full bg-fg/10"></span> Kosong</span>
      </div>
    {/if}
    <button class="mt-4 flex max-w-full items-center gap-2 truncate text-left font-mono text-xs text-muted hover:text-fg" onclick={() => (store.route = "settings")} title="Ubah di Pengaturan">
      <FolderOpen class="size-3.5 shrink-0" /> {data.downloadDir}
    </button>

    {#if channels.length > 1}
      <p class="mt-6 text-xs font-semibold uppercase tracking-wider text-muted">Terbesar per kanal</p>
      <div class="mt-3 flex flex-col gap-1.5">
        {#each channels as [name, size] (name)}
          <button
            class="group flex items-center gap-3 rounded-lg px-2 py-1 text-left text-[13px] transition-colors {channel === name ? 'bg-accent-soft' : 'hover:bg-fg/5'}"
            onclick={() => (channel = channel === name ? null : name)}
            title={channel === name ? "Tampilkan semua kanal" : `Tampilkan hanya ${name}`}
          >
            <span class="w-28 shrink-0 truncate sm:w-40 {channel === name ? 'font-semibold text-accent' : ''}">{name}</span>
            <span class="h-2 flex-1 overflow-hidden rounded-full bg-fg/5">
              <span class="block h-full rounded-full bg-accent/70" style="width: {(size / maxChannel) * 100}%"></span>
            </span>
            <span class="w-16 shrink-0 text-right tabular-nums text-muted sm:w-20">{formatBytes(size, 1)}</span>
          </button>
        {/each}
      </div>
    {/if}
  </section>

  {#if data.orphans.length}
    <section class="card mt-6 p-5">
      <div class="flex flex-wrap items-center gap-3">
        <div class="min-w-0 flex-1 basis-full sm:basis-0">
          <p class="font-semibold">Berkas sisa · {formatBytes(data.orphansSize, 1)}</p>
          <p class="mt-0.5 text-[13px] text-muted">Ada di folder TontonanKu tetapi bukan milik video di galeri, mis. sisa unduhan yang terhenti.</p>
        </div>
        <button class="btn-soft h-9" onclick={() => (orphanSel = orphanSel.size === data!.orphans.length ? new Set() : new Set(data!.orphans.map((o) => o.path)))}>
          {orphanSel.size === data.orphans.length ? "Batal pilih" : "Pilih semua"}
        </button>
        <button class="btn-primary h-9" onclick={deleteOrphans} disabled={!orphanSel.size || busy}>
          <Trash2 class="size-4" /> Hapus {orphanSel.size || ""}
        </button>
      </div>
      <div class="mt-3 flex max-h-56 flex-col overflow-y-auto">
        {#each data.orphans as o (o.path)}
          <label class="flex cursor-pointer items-center gap-3 rounded-lg px-2 py-1.5 text-[13px] hover:bg-fg/5">
            <input type="checkbox" checked={orphanSel.has(o.path)} onchange={() => toggleOrphan(o.path)} class="size-4 accent-[var(--accent)]" />
            <span class="min-w-0 flex-1 truncate" title={o.path}>{o.name}</span>
            {#if o.partial}<span class="text-[11px] text-amber-500">unduhan terhenti</span>{/if}
            <span class="w-20 text-right tabular-nums text-muted">{formatBytes(o.size, 1)}</span>
          </label>
        {/each}
      </div>
    </section>
  {/if}

  <div class="mt-6 flex flex-wrap items-center gap-2">
    {#each filters as f (f.id)}
      {#if f.id === "all" || counts[f.id] > 0}
        <button class={filter === f.id ? "chip-active" : "chip"} onclick={() => (filter = f.id)}>
          {f.label} <span class="opacity-60">{counts[f.id]}</span>
        </button>
      {/if}
    {/each}
    {#if channel}
      <button class="chip-active" onclick={() => (channel = null)}>{channel} <X class="size-3.5" /></button>
    {/if}
    <select class="input ml-auto h-9 w-auto py-0 text-[13px]" bind:value={sort} aria-label="Urutkan">
      <option value="size">Terbesar dulu</option>
      <option value="stale">Paling lama tidak dibuka</option>
      <option value="newest">Terbaru diunduh</option>
    </select>
  </div>

  <div class="card mt-4">
    <div class="flex items-center gap-3 border-b border-line px-4 py-3 text-[13px]">
      <input type="checkbox" checked={allShownSelected} onchange={toggleAllShown} class="size-4 accent-[var(--accent)]" aria-label="Pilih semua yang tampil" />
      <span class="text-muted">{list.length} video · {formatBytes(list.reduce((s, v) => s + v.totalSize, 0), 1)}</span>
    </div>
    {#if !list.length}
      <p class="flex items-center gap-2 px-4 py-6 text-sm text-muted"><CircleCheck class="size-4" /> Tidak ada video di pilihan ini.</p>
    {/if}
    {#each list as v (v.id)}
      {const thumb = $derived(api.fileSrc(v.thumbnailPath))}
      <div class="flex items-center gap-2 border-b border-line/60 px-3 py-2.5 last:border-0 sm:gap-3 sm:px-4 {selected.has(v.id) ? 'bg-accent-soft/50' : ''}">
        <input type="checkbox" checked={selected.has(v.id)} onchange={() => toggle(v.id)} class="size-4 shrink-0 accent-[var(--accent)]" aria-label="Pilih {v.title}" />
        <button class="relative aspect-video w-16 shrink-0 overflow-hidden sm:w-24 rounded-lg bg-fg/5" onclick={() => playVideo(v.id)} aria-label="Putar {v.title}">
          {#if thumb}<img src={thumb} alt="" class="size-full object-cover" loading="lazy" />{:else}<span class="grid size-full place-items-center"><Music class="size-4 text-muted" /></span>{/if}
          {#if v.watched > 0.02}<span class="absolute inset-x-0 bottom-0 h-0.5 bg-white/20"><span class="block h-full bg-accent" style="width: {v.watched * 100}%"></span></span>{/if}
        </button>
        <div class="min-w-0 flex-1">
          <p class="flex items-center gap-1.5 truncate text-[13px] font-semibold">
            {#if v.favorite}<Heart class="size-3 shrink-0 fill-current text-accent" />{/if}
            <span class="truncate">{v.title}</span>
          </p>
          <p class="mt-0.5 truncate text-xs text-muted">
            {v.channel || "Tanpa kanal"} · {formatDuration(v.duration)} · {v.lastPlayedAt ? `dibuka ${formatRelative(v.lastPlayedAt)}` : `diunduh ${formatRelative(v.downloadedAt)}, belum diputar`}
            {v.external ? " · berkas di luar folder TontonanKu" : ""}
          </p>
          <div class="mt-1.5 flex flex-wrap gap-1.5">
            {#each v.files as f (f.label)}
              <span class="flex items-center gap-1 rounded-md bg-fg/5 py-0.5 pl-2 text-[11px] {v.files.length > 1 ? 'pr-0.5' : 'pr-2'} {f.exists ? '' : 'text-accent'}" title={f.path}>
                {f.label} · {f.exists ? formatBytes(f.size, 1) : "berkas hilang"}
                {#if v.files.length > 1}
                  <button class="grid size-4 place-items-center rounded hover:bg-accent hover:text-white" onclick={() => deleteRendition(v, f.label, f.size)} aria-label="Hapus berkas {f.label}" title="Hapus berkas {f.label} saja">
                    <X class="size-3" />
                  </button>
                {/if}
              </span>
            {/each}
          </div>
        </div>
        <span class="w-14 shrink-0 text-right text-[13px] font-semibold tabular-nums sm:w-20">{formatBytes(v.totalSize, 1)}</span>
      </div>
    {/each}
  </div>

  {#if selected.size}
    <div class="sticky bottom-4 z-10 mt-4 flex flex-wrap items-center gap-3 rounded-2xl border border-line bg-elevated p-3 pl-5 shadow-card">
      <HardDrive class="size-4 text-accent" />
      <p class="flex-1 text-sm"><span class="font-semibold">{selected.size} video</span> dipilih · {formatBytes(selectedSize, 1)}</p>
      <button class="btn-ghost h-9" onclick={() => (selected = new Set())}>Batal</button>
      <button class="btn-primary h-9" onclick={() => (confirming = true)}><Trash2 class="size-4" /> Hapus</button>
    </div>
  {/if}
{/if}

{#if confirming}
  <Modal title="Hapus {selected.size} video?" onclose={() => (confirming = false)}>
    <p class="text-sm text-muted">Video dan berkasnya (semua resolusi, thumbnail, subtitle) dihapus dari disk. Ini tidak bisa dibatalkan.</p>
    {#if selectedExternal}
      <label class="mt-4 flex cursor-pointer items-start gap-3 rounded-xl bg-sunken p-3 text-sm">
        <input type="checkbox" bind:checked={deleteExternal} class="mt-0.5 size-4 accent-[var(--accent)]" />
        <span>Hapus juga berkas asli hasil impor yang ada di luar folder TontonanKu<span class="mt-0.5 block text-xs text-muted">Bila tidak dicentang, video impor itu hanya dikeluarkan dari galeri.</span></span>
      </label>
    {/if}
    <div class="mt-6 flex justify-end gap-2">
      <button class="btn-ghost" onclick={() => (confirming = false)}>Batal</button>
      <button class="btn-primary" onclick={deleteSelected} disabled={busy}>
        {#if busy}<LoaderCircle class="size-4 animate-spin" />{/if} Hapus · {formatBytes(selectedSize, 1)}
      </button>
    </div>
  </Modal>
{/if}
