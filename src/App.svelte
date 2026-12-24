<script lang="ts">
  import { onMount } from "svelte";
  import { api, initApi } from "./lib/api";
  import { store } from "./lib/store.svelte";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import Toasts from "./lib/components/Toasts.svelte";
  import GalleryPage from "./lib/pages/GalleryPage.svelte";
  import DownloadPage from "./lib/pages/DownloadPage.svelte";
  import CollectionsPage from "./lib/pages/CollectionsPage.svelte";
  import SettingsPage from "./lib/pages/SettingsPage.svelte";
  import Player from "./lib/pages/Player.svelte";
  import InspectDialog from "./lib/components/InspectDialog.svelte";
  import Modal from "./lib/components/Modal.svelte";
  import ToolsSetup from "./lib/components/ToolsSetup.svelte";
  import { drag, onDrop } from "./lib/drag.svelte";
  import SubscriptionsPage from "./lib/pages/SubscriptionsPage.svelte";
  import StoragePage from "./lib/pages/StoragePage.svelte";
  import RenameDialog from "./lib/components/RenameDialog.svelte";
  import ImportDialog from "./lib/components/ImportDialog.svelte";
  import ShareDialog from "./lib/components/ShareDialog.svelte";
  import PartyDialog from "./lib/components/PartyDialog.svelte";
  import WifiPrompt from "./lib/components/WifiPrompt.svelte";
  import ContextMenu from "./lib/components/ContextMenu.svelte";
  import CollectionDialog from "./lib/components/CollectionDialog.svelte";
  import CollectionPicker from "./lib/components/CollectionPicker.svelte";
  import DeleteDialog from "./lib/components/DeleteDialog.svelte";
  import StorageDialog from "./lib/components/StorageDialog.svelte";
  import RestoreDialog from "./lib/components/RestoreDialog.svelte";
  import { initParty } from "./lib/party.svelte";
  import { FileInput, LoaderCircle, Menu } from "@lucide/svelte";
  import { formatBytes } from "./lib/format";

  // Video yang diseret ke koleksi di menu kiri dimasukkan ke koleksi itu.
  onDrop(async (video, target) => {
    if (target.kind !== "collection") return;
    const c = store.collections.find((x) => x.id === target.id);
    if (video.collectionIds.includes(target.id)) {
      store.toast({ tone: "info", title: "Sudah ada di koleksi", message: c?.name });
      return;
    }
    try {
      await api.setInCollection(target.id, video.id, true);
      store.toast({ tone: "success", title: `Ditambahkan ke ${c?.name ?? "koleksi"}`, message: video.title });
      await store.refreshMeta();
      store.bumpLibrary();
    } catch (e) {
      store.error(e);
    }
  });

  const dragThumb = $derived(drag.video ? api.fileSrc(drag.video.thumbnailPath) : null);
  const dragHint = $derived.by(() => {
    const t = drag.target;
    if (!t) return "Seret ke koleksi di menu kiri, atau ke posisi lain";
    if (t.kind === "collection") return `Tambahkan ke ${store.collections.find((c) => c.id === t.id)?.name ?? "koleksi"}`;
    return t.after ? "Letakkan sesudahnya" : "Letakkan sebelumnya";
  });

  /**
   * Menu klik kanan bawaan WebView (Muat ulang, Inspect, …) tidak berguna di aplikasi ini.
   * Kotak teks tetap memakai menu bawaan supaya potong/salin/tempel tetap bisa.
   */
  function oncontextmenu(e: MouseEvent) {
    if (e.defaultPrevented) return;
    const t = e.target as HTMLElement | null;
    if (t?.closest("input, textarea, [contenteditable='true']")) return;
    if (window.getSelection()?.toString()) return;
    e.preventDefault();
  }

  // Pindah halaman atau ganti video menutup menu yang terbuka.
  $effect(() => {
    void store.route;
    void store.filter;
    void store.player?.mode;
    store.closeMenu();
  });

  let ready = $state(false);
  let failed = $state<string | null>(null);

  const routes = ["gallery", "downloads", "subscriptions", "collections", "storage", "settings"] as const;
  const transfers = $derived(Object.values(store.transfers));

  function syncFromHash() {
    const hash = location.hash.slice(1) as (typeof routes)[number];
    if (routes.includes(hash) && store.route !== hash) store.route = hash;
  }

  // Simpan halaman aktif di hash URL agar bisa di-deep-link (dipakai juga oleh script screenshot).
  $effect(() => {
    if (ready && location.hash.slice(1) !== store.route) history.replaceState(null, "", `#${store.route}`);
  });

  // Pindah halaman di HP menutup laci menu.
  $effect(() => {
    void store.route;
    void store.filter;
    store.menuOpen = false;
  });

  onMount(async () => {
    const mq = window.matchMedia("(max-width: 767px)");
    const onMq = () => {
      store.narrow = mq.matches;
      if (!mq.matches) store.menuOpen = false;
    };
    mq.addEventListener("change", onMq);
    try {
      await initApi();
      await store.init();
      initParty();
      syncFromHash();
      window.addEventListener("hashchange", syncFromHash);
      ready = true;
    } catch (e) {
      failed = e && typeof e === "object" && "message" in e ? String(e.message) : String(e);
    }
  });
</script>

<svelte:window {oncontextmenu} />

{#if failed}
  <div class="grid h-full place-items-center p-10 text-center">
    <div>
      <p class="font-display text-xl font-semibold">TontonanKu gagal dimulai</p>
      <p class="mt-2 text-sm text-muted">{failed}</p>
    </div>
  </div>
{:else if ready}
  <div class="flex h-full">
    <Sidebar />
    {#if store.narrow && store.menuOpen}
      <button class="fixed inset-0 z-[55] bg-black/50 backdrop-blur-sm" onclick={() => (store.menuOpen = false)} aria-label="Tutup menu"></button>
    {/if}
    <main class="relative min-w-0 flex-1 overflow-y-auto">
      {#if store.narrow}
        <!-- Bilah atas di HP: tombol menu dan nama aplikasi. -->
        <div class="sticky top-0 z-20 flex h-14 items-center gap-2 border-b border-line bg-bg/85 px-2 backdrop-blur-xl">
          <button class="icon-btn size-11" onclick={() => (store.menuOpen = true)} aria-label="Buka menu"><Menu class="size-5" /></button>
          <img src="/logo.svg" alt="" class="size-7 rounded-lg" />
          <p class="font-display text-[16px] font-bold tracking-tight">TontonanKu</p>
        </div>
      {:else}
        <div data-tauri-drag-region class="sticky top-0 z-20 h-7 w-full"></div>
      {/if}
      {#key store.route}
        <div class="animate-fade-up px-4 pb-16 md:px-10">
          {#if store.route === "gallery"}
            <GalleryPage />
          {:else if store.route === "downloads"}
            <DownloadPage />
          {:else if store.route === "subscriptions"}
            <SubscriptionsPage />
          {:else if store.route === "collections"}
            <CollectionsPage />
          {:else if store.route === "storage"}
            <StoragePage />
          {:else}
            <SettingsPage />
          {/if}
        </div>
      {/key}
    </main>
  </div>
  {#if drag.video}
    <!-- Bayangan video yang sedang diseret. -->
    <div
      class="pointer-events-none fixed z-[120] w-48 -translate-x-1/2 -translate-y-[110%] overflow-hidden rounded-xl bg-elevated shadow-2xl ring-2 ring-accent"
      style="left: {drag.x}px; top: {drag.y}px"
    >
      {#if dragThumb}<img src={dragThumb} alt="" class="aspect-video w-full object-cover" />{/if}
      <div class="px-3 py-2">
        <p class="truncate text-xs font-semibold text-fg">{drag.video.title}</p>
        <p class="mt-0.5 truncate text-[11px] {drag.target ? 'text-accent' : 'text-muted'}">{dragHint}</p>
      </div>
    </div>
  {/if}
  {#if store.player}
    {#key store.player.video.id}
      <Player />
    {/key}
  {/if}
  {#if store.tools && !store.tools.ready && !store.toolsDialogHidden && !store.storageDialog && !store.foundBackup}
    <Modal title="Selamat datang di TontonanKu" onclose={() => (store.toolsDialogHidden = true)} width="max-w-lg">
      <ToolsSetup />
      <div class="mt-4 flex justify-start">
        <button class="btn-ghost h-9 text-muted" onclick={() => (store.toolsDialogHidden = true)}>
          {store.tools.installing ? "Lanjut di latar belakang" : "Nanti saja"}
        </button>
      </div>
    </Modal>
  {/if}
  {#if store.storageDialog}
    <StorageDialog />
  {:else if store.foundBackup}
    <RestoreDialog found={store.foundBackup} />
  {/if}
  {#if store.inspecting}
    <InspectDialog video={store.inspecting} onclose={() => (store.inspecting = null)} />
  {/if}
  {#if store.renaming}
    <RenameDialog video={store.renaming} onclose={() => (store.renaming = null)} />
  {/if}
  {#if store.importPaths}
    <ImportDialog paths={store.importPaths} onclose={() => (store.importPaths = null)} />
  {/if}
  {#if store.sharing}
    <ShareDialog target={store.sharing} onclose={() => (store.sharing = null)} />
  {/if}
  {#if store.wifiPrompt}
    <WifiPrompt ids={store.wifiPrompt.ids} ssid={store.wifiPrompt.ssid} onclose={() => (store.wifiPrompt = null)} />
  {/if}
  {#if store.collectionDialog}
    {#key store.collectionDialog}
      <CollectionDialog dialog={store.collectionDialog} onclose={() => (store.collectionDialog = null)} />
    {/key}
  {/if}
  {#if store.collecting}
    <CollectionPicker video={store.collecting} onclose={() => (store.collecting = null)} />
  {/if}
  {#if store.deleting}
    <DeleteDialog video={store.deleting} onclose={() => (store.deleting = null)} />
  {/if}
  {#if store.partyPicker}
    <PartyDialog onclose={() => (store.partyPicker = false)} />
  {/if}
  {#if store.fileDragOver}
    <!-- Berkas diseret dari Finder/Explorer -->
    <div class="pointer-events-none fixed inset-3 z-[110] grid place-items-center rounded-3xl border-2 border-dashed border-accent bg-black/50 backdrop-blur-sm">
      <div class="text-center text-white">
        <FileInput class="mx-auto size-10" />
        <p class="mt-3 font-display text-lg font-semibold">Lepaskan untuk mengimpor ke galeri</p>
        <p class="mt-1 text-sm text-white/70">Video dan audio dari komputer</p>
      </div>
    </div>
  {/if}
  {#if store.narrow && store.player?.mode === "dock"}
    <!-- HP: pemutar kecil melayang di pojok kanan bawah (tidak di menu kiri). -->
    <div
      id="player-dock"
      class="pointer-events-none fixed bottom-3 right-3 z-30 w-56"
      style="height: {store.dockHeight || (store.player.video.audioOnly ? 60 : 126)}px"
    ></div>
  {/if}
  {#if store.importProgress || transfers.length}
    <div class="fixed bottom-5 right-5 z-[80] flex w-[calc(100vw-2.5rem)] max-w-80 flex-col gap-2">
      {#if store.importProgress}
        {const p = $derived(store.importProgress)}
        <div class="card p-3 shadow-card">
          <p class="flex items-center gap-2 text-sm font-medium"><LoaderCircle class="size-4 animate-spin text-accent" /> Mengimpor {p.index}/{p.count}</p>
          <p class="mt-1 truncate text-xs text-muted">{p.stage}{p.name ? ` · ${p.name}` : ""}</p>
        </div>
      {/if}
      {#each transfers as t (t.offerId)}
        <div class="card p-3 shadow-card">
          <p class="truncate text-sm font-medium">Menerima: {t.title}</p>
          {#if (t.count ?? 1) > 1}
            <p class="mt-0.5 truncate text-xs text-muted">Video {Math.max(1, t.index)} dari {t.count}{t.current ? ` · ${t.current}` : ""}</p>
          {/if}
          <div class="mt-2 h-1.5 overflow-hidden rounded-full bg-fg/10">
            <div class="h-full bg-accent transition-all" style="width: {t.total ? Math.min(100, (t.received / t.total) * 100) : 0}%"></div>
          </div>
          <p class="mt-1 text-xs text-muted tabular-nums">{formatBytes(t.received, 0)} / {formatBytes(t.total, 0)}</p>
        </div>
      {/each}
    </div>
  {/if}
  <Toasts />
  {#if store.menu}
    <ContextMenu menu={store.menu} />
  {/if}
{:else}
  <div class="grid h-full place-items-center">
    <img src="/logo.svg" alt="" class="size-14 animate-pulse rounded-2xl" />
  </div>
{/if}
