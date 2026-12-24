<script lang="ts">
  import { onMount } from "svelte";
  import { api, initApi } from "./lib/api";
  import { PHONE_QUERY, store } from "./lib/store.svelte";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import BottomNav from "./lib/components/BottomNav.svelte";
  import MoreSheet from "./lib/components/MoreSheet.svelte";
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
  import { FileInput, LoaderCircle, Users } from "@lucide/svelte";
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
    if (!t) return store.narrow ? "Seret ke posisi lain" : "Seret ke koleksi di menu kiri, atau ke posisi lain";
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

  let mainEl = $state<HTMLElement>();

  // Di HP setiap halaman dibuka dari atas.
  $effect(() => {
    void store.route;
    void store.filter.collectionId;
    void store.filter.favoritesOnly;
    if (store.narrow) mainEl?.scrollTo({ top: 0 });
  });

  /**
   * Papan ketik terbuka (HP): halaman memendek. Navbar disembunyikan dulu supaya
   * kotak yang sedang diisi tetap terlihat. Tinggi penuh diingat per lebar layar (tegak/mendatar).
   */
  let keyboardOpen = $state(false);
  const fullHeights = new Map<number, number>();
  function watchKeyboard() {
    const w = window.innerWidth;
    const h = window.innerHeight;
    const full = Math.max(h, fullHeights.get(w) ?? 0);
    fullHeights.set(w, full);
    keyboardOpen = store.narrow && full - h > 140 && !!document.activeElement?.closest("input, textarea");
  }

  onMount(async () => {
    const mq = window.matchMedia(PHONE_QUERY);
    const onMq = () => {
      store.narrow = mq.matches;
      if (!mq.matches) store.moreOpen = false;
    };
    mq.addEventListener("change", onMq);
    watchKeyboard();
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

<svelte:window {oncontextmenu} onresize={watchKeyboard} />

{#if failed}
  <div class="grid h-full place-items-center p-10 text-center">
    <div>
      <p class="font-display text-xl font-semibold">TontonanKu gagal dimulai</p>
      <p class="mt-2 text-sm text-muted">{failed}</p>
    </div>
  </div>
{:else if ready}
  <div class="flex h-full {store.narrow ? 'flex-col' : ''}">
    {#if !store.narrow}<Sidebar />{/if}
    <main bind:this={mainEl} class="relative min-h-0 min-w-0 flex-1 overflow-y-auto">
      {#if store.narrow}
        <!-- Bilah atas di HP: nama aplikasi, dan nonton bareng bila sedang berjalan. -->
        <div class="sticky top-0 z-20 flex h-12 items-center gap-2.5 border-b border-line bg-bg/85 px-4 backdrop-blur-xl">
          <img src="/logo.svg" alt="" class="size-7 rounded-lg" />
          <p class="font-display text-[16px] font-bold tracking-tight">TontonanKu</p>
          {#if store.party}
            <button class="ml-auto flex h-8 min-w-0 items-center gap-1.5 rounded-full bg-accent-soft px-3 text-xs font-medium text-accent" onclick={() => (store.partyPicker = true)}>
              <Users class="size-4 shrink-0" />
              <span class="truncate">{store.party.role === "host" ? `Nonton bareng · ${store.party.members.length} ikut` : `Bersama ${store.party.hostName}`}</span>
            </button>
          {/if}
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
    {#if store.narrow}
      <div class="shrink-0" data-bottom-ui bind:clientHeight={store.bottomHeight}>
        {#if store.player?.mode === "dock"}
          <!-- Tempat pemutar kecil di HP (pemutarnya sendiri diposisikan di atas ruang ini). -->
          <div class="border-t border-line bg-surface p-1.5">
            <div id="player-dock" style="height: {store.dockHeight || 56}px"></div>
          </div>
        {/if}
        {#if !keyboardOpen}<BottomNav />{/if}
      </div>
    {/if}
  </div>
  {#if store.narrow && store.moreOpen}
    <MoreSheet />
  {/if}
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
  {#if store.importProgress || transfers.length}
    <div
      class="fixed bottom-5 right-5 z-[80] flex w-[calc(100vw-2.5rem)] max-w-80 flex-col gap-2"
      style={store.narrow ? `bottom: ${store.floatingBottom}px` : undefined}
    >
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
