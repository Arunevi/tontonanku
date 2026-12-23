<script lang="ts">
  import { ChevronDown, CircleAlert, Download, EyeOff, ListVideo, LoaderCircle, Plus, RefreshCw, Rss, Trash2, Tv } from "@lucide/svelte";
  import { onDestroy, onMount } from "svelte";
  import { api } from "../api";
  import { formatDuration, formatRelative, qualityChoices, qualityLabel, toAppError } from "../format";
  import { store } from "../store.svelte";
  import type { Quality, Subscription, SubscriptionItem } from "../types";
  import Modal from "../components/Modal.svelte";

  let subs = $state<Subscription[]>([]);
  let loading = $state(true);
  let url = $state("");
  let quality = $state<Quality>(store.settings?.defaultQuality ?? "best");
  let autoDownload = $state(true);
  let backfill = $state(0);
  let adding = $state(false);
  let addError = $state<string | null>(null);
  let checking = $state<number | "all" | null>(null);
  let open = $state<number | null>(null);
  let items = $state<Record<number, SubscriptionItem[]>>({});
  let removing = $state<Subscription | null>(null);

  async function load() {
    try {
      subs = await api.listSubscriptions();
      if (open != null) items[open] = await api.subscriptionItems(open);
    } catch (e) {
      store.error(e);
    } finally {
      loading = false;
    }
  }

  let unlisten: (() => void) | undefined;
  onMount(async () => {
    await load();
    unlisten = await api.onSubscriptionsChanged(() => load());
  });
  onDestroy(() => unlisten?.());

  async function add(e: Event) {
    e.preventDefault();
    if (!url.trim() || adding) return;
    adding = true;
    addError = null;
    try {
      const s = await api.addSubscription(url.trim(), quality, autoDownload, backfill);
      store.toast({
        tone: "success",
        title: `Berlangganan ${s.title}`,
        message: backfill ? `${backfill} video terbaru diunduh sekarang.` : "Video baru akan diperiksa setiap 3 jam selama aplikasi terbuka.",
      });
      url = "";
      await load();
    } catch (err) {
      addError = toAppError(err).message;
    } finally {
      adding = false;
    }
  }

  async function check(id?: number) {
    checking = id ?? "all";
    try {
      const n = await api.checkSubscriptions(id);
      store.toast({ tone: n ? "success" : "info", title: n ? `${n} video baru ditemukan` : "Belum ada video baru" }, 3500);
      await load();
    } catch (e) {
      store.error(e, "Pemeriksaan gagal");
    } finally {
      checking = null;
    }
  }

  async function toggleOpen(id: number) {
    if (open === id) {
      open = null;
      return;
    }
    open = id;
    items[id] = await api.subscriptionItems(id).catch(() => []);
  }

  async function save(s: Subscription, patch: Partial<Pick<Subscription, "quality" | "autoDownload">>) {
    const next = { ...s, ...patch };
    try {
      await api.updateSubscription(s.id, next.quality, next.autoDownload);
      await load();
    } catch (e) {
      store.error(e);
    }
  }

  async function remove() {
    if (!removing) return;
    const s = removing;
    removing = null;
    try {
      await api.deleteSubscription(s.id);
      store.toast({ tone: "info", title: "Langganan dihapus", message: `${s.title}. Video yang sudah diunduh tetap ada di galeri.` });
      await load();
    } catch (e) {
      store.error(e);
    }
  }

  async function downloadItem(it: SubscriptionItem) {
    try {
      await api.downloadSubscriptionItem(it.subscriptionId, it.videoId);
      store.toast({ tone: "success", title: "Masuk antrean unduhan", message: it.title }, 2500);
    } catch (e) {
      store.error(e);
    }
  }

  async function skipItem(it: SubscriptionItem) {
    await api.skipSubscriptionItem(it.subscriptionId, it.videoId).catch((e) => store.error(e));
  }

  async function downloadAllNew(s: Subscription) {
    const list = (items[s.id] ?? []).filter((i) => i.status === "new" && !i.downloaded);
    for (const it of list) await api.downloadSubscriptionItem(it.subscriptionId, it.videoId).catch(() => {});
    store.toast({ tone: "success", title: `${list.length} video masuk antrean unduhan` }, 3000);
  }

  const statusLabel: Record<SubscriptionItem["status"], string> = { seen: "", new: "Baru", queued: "Diunduh", skipped: "Diabaikan" };
</script>

<header class="flex flex-wrap items-end justify-between gap-x-6 gap-y-3 pt-4">
  <div>
    <h1 class="page-title">Langganan</h1>
    <p class="mt-1 text-sm text-muted">Kanal dan playlist diperiksa setiap 3 jam selama TontonanKu terbuka.</p>
  </div>
  {#if subs.length}
    <button class="btn-soft shrink-0" onclick={() => check()} disabled={checking !== null || !store.tools?.ready}>
      {#if checking === "all"}<LoaderCircle class="size-4 animate-spin" />{:else}<RefreshCw class="size-4" />{/if} Periksa semua
    </button>
  {/if}
</header>

<form class="card mt-8 p-4 md:p-5" onsubmit={add}>
  <div class="flex flex-col gap-3 sm:flex-row">
    <div class="relative min-w-0 flex-1">
      <Rss class="pointer-events-none absolute left-3.5 top-1/2 size-4 -translate-y-1/2 text-muted" />
      <input class="input h-11 pl-10" bind:value={url} placeholder="Alamat kanal atau playlist, mis. https://www.youtube.com/@namakanal" />
    </div>
    <button class="btn-primary h-11 shrink-0" type="submit" disabled={!url.trim() || adding || !store.tools?.ready}>
      {#if adding}<LoaderCircle class="size-4 animate-spin" /> Membaca…{:else}<Plus class="size-4" /> Langganan{/if}
    </button>
  </div>
  <div class="mt-4 flex flex-wrap items-center gap-x-6 gap-y-3 text-[13px]">
    <label class="flex items-center gap-2">
      <span class="text-muted">Kualitas</span>
      <select class="input h-9 w-auto py-0 text-[13px]" bind:value={quality}>
        {#each qualityChoices as q (q)}<option value={q}>{qualityLabel(q)}</option>{/each}
      </select>
    </label>
    <label class="flex cursor-pointer items-center gap-2">
      <input type="checkbox" bind:checked={autoDownload} class="size-4 accent-[var(--accent)]" />
      Unduh video baru otomatis
    </label>
    <label class="flex items-center gap-2">
      <span class="text-muted">Unduh sekarang</span>
      <select class="input h-9 w-auto py-0 text-[13px]" bind:value={backfill}>
        <option value={0}>Tidak ada</option>
        <option value={1}>1 video terbaru</option>
        <option value={3}>3 video terbaru</option>
        <option value={5}>5 video terbaru</option>
        <option value={10}>10 video terbaru</option>
      </select>
    </label>
  </div>
  {#if addError}
    <p class="mt-3 flex items-start gap-2 text-[13px] text-accent"><CircleAlert class="mt-0.5 size-4 shrink-0" />{addError}</p>
  {/if}
  {#if !store.tools?.ready}
    <p class="mt-3 text-[13px] text-muted">Alat pengunduh masih disiapkan. Langganan bisa ditambahkan setelah selesai.</p>
  {/if}
</form>

<div class="mt-6 flex flex-col gap-3">
  {#if loading}
    <p class="flex items-center gap-2 text-sm text-muted"><LoaderCircle class="size-4 animate-spin" /> Memuat…</p>
  {:else if !subs.length}
    <div class="card grid place-items-center p-12 text-center">
      <Rss class="size-8 text-muted" />
      <p class="mt-3 font-semibold">Belum ada langganan</p>
      <p class="mt-1 max-w-md text-sm text-muted">Tempelkan alamat kanal atau playlist di atas. Video yang baru diunggah akan diunduh otomatis atau ditandai sebagai baru.</p>
    </div>
  {/if}
  {#each subs as s (s.id)}
    <div class="card">
      <div class="flex flex-wrap items-center gap-3 p-3 sm:flex-nowrap sm:gap-4 sm:p-4">
        <span class="grid size-10 shrink-0 place-items-center rounded-xl bg-accent-soft text-accent">
          {#if s.kind === "channel"}<Tv class="size-5" />{:else}<ListVideo class="size-5" />{/if}
        </span>
        <button class="min-w-0 flex-1 basis-[calc(100%-3.25rem)] text-left sm:basis-0" onclick={() => toggleOpen(s.id)}>
          <p class="flex items-center gap-2 truncate font-semibold">
            {s.title}
            {#if s.newCount}<span class="rounded-full bg-accent px-2 py-0.5 text-[11px] font-semibold text-white">{s.newCount} baru</span>{/if}
          </p>
          <p class="mt-0.5 truncate text-xs text-muted">
            {s.kind === "channel" ? "Kanal" : "Playlist"} · {qualityLabel(s.quality)} ·
            {s.lastCheckedAt ? `diperiksa ${formatRelative(s.lastCheckedAt)}` : "belum diperiksa"}
          </p>
          {#if s.lastError}<p class="mt-1 truncate text-xs text-accent" title={s.lastError}>Pemeriksaan terakhir gagal: {s.lastError}</p>{/if}
        </button>
        <label class="flex shrink-0 cursor-pointer items-center gap-2 text-xs text-muted" title="Unduh video baru otomatis">
          <input type="checkbox" checked={s.autoDownload} onchange={(e) => save(s, { autoDownload: e.currentTarget.checked })} class="size-4 accent-[var(--accent)]" />
          Otomatis
        </label>
        <select class="input h-9 w-auto shrink-0 py-0 text-xs" value={s.quality} onchange={(e) => save(s, { quality: e.currentTarget.value as Quality })} aria-label="Kualitas">
          {#each qualityChoices as q (q)}<option value={q}>{qualityLabel(q)}</option>{/each}
        </select>
        <button class="icon-btn size-9 shrink-0" onclick={() => check(s.id)} disabled={checking !== null} aria-label="Periksa sekarang" title="Periksa sekarang">
          {#if checking === s.id}<LoaderCircle class="size-4 animate-spin" />{:else}<RefreshCw class="size-4" />{/if}
        </button>
        <button class="icon-btn size-9 shrink-0 hover:text-accent" onclick={() => (removing = s)} aria-label="Hapus langganan" title="Hapus langganan">
          <Trash2 class="size-4" />
        </button>
        <button class="icon-btn size-9 shrink-0" onclick={() => toggleOpen(s.id)} aria-label="Video terbaru" aria-expanded={open === s.id}>
          <ChevronDown class="size-4 transition-transform {open === s.id ? 'rotate-180' : ''}" />
        </button>
      </div>
      {#if open === s.id}
        {const list = $derived(items[s.id] ?? [])}
        <div class="border-t border-line px-4 py-3">
          {#if !list.length}
            <p class="py-2 text-sm text-muted">Belum ada video baru sejak berlangganan.</p>
          {:else}
            {#if list.some((i) => i.status === "new" && !i.downloaded)}
              <div class="mb-2 flex justify-end">
                <button class="btn-ghost h-8 text-xs" onclick={() => downloadAllNew(s)}><Download class="size-3.5" /> Unduh semua yang baru</button>
              </div>
            {/if}
            <div class="flex flex-col">
              {#each list as it (it.videoId)}
                <div class="flex items-center gap-3 rounded-lg px-2 py-2 hover:bg-fg/5">
                  <div class="min-w-0 flex-1">
                    <p class="truncate text-[13px] font-medium {it.status === 'skipped' ? 'text-muted line-through' : ''}">{it.title}</p>
                    <p class="text-[11px] text-muted">
                      {it.duration ? `${formatDuration(it.duration)} · ` : ""}terlihat {formatRelative(it.firstSeenAt)}
                    </p>
                  </div>
                  {#if it.downloaded}
                    <span class="text-xs text-emerald-500">Di galeri</span>
                  {:else}
                    <span class="text-xs text-muted">{statusLabel[it.status]}</span>
                    {#if it.status !== "queued"}
                      <button class="btn-soft h-8 text-xs" onclick={() => downloadItem(it)}><Download class="size-3.5" /> Unduh</button>
                    {/if}
                    {#if it.status === "new"}
                      <button class="icon-btn size-8" onclick={() => skipItem(it)} aria-label="Abaikan" title="Abaikan"><EyeOff class="size-3.5" /></button>
                    {/if}
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
          <p class="mt-2 truncate text-[11px] text-muted/70" title={s.url}>{s.url}</p>
        </div>
      {/if}
    </div>
  {/each}
</div>

{#if removing}
  <Modal title="Hapus langganan?" onclose={() => (removing = null)}>
    <p class="text-sm text-muted"><span class="font-medium text-fg">{removing.title}</span> tidak akan diperiksa lagi. Video yang sudah diunduh tetap ada di galeri.</p>
    <div class="mt-6 flex justify-end gap-2">
      <button class="btn-ghost" onclick={() => (removing = null)}>Batal</button>
      <button class="btn-primary" onclick={remove}>Hapus</button>
    </div>
  </Modal>
{/if}
