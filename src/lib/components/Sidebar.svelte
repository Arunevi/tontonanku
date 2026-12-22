<script lang="ts">
  import {
    ChevronRight,
    CircleArrowUp,
    CircleCheck,
    Clapperboard,
    Download,
    HardDrive,
    Heart,
    Library,
    Rss,
    Users,
    LoaderCircle,
    Moon,
    RefreshCw,
    Settings,
    Sun,
  } from "@lucide/svelte";
  import { api, isTauri } from "../api";
  import { flattenTree, pathOf } from "../collections";
  import { store, type Route } from "../store.svelte";
  import { drag } from "../drag.svelte";
  import { collectionAreaMenu, collectionMenu } from "../menus";

  const nav: { route: Route; label: string; icon: typeof Library }[] = [
    { route: "gallery", label: "Galeri", icon: Library },
    { route: "downloads", label: "Unduh", icon: Download },
    { route: "subscriptions", label: "Langganan", icon: Rss },
    { route: "collections", label: "Koleksi", icon: Clapperboard },
    { route: "storage", label: "Penyimpanan", icon: HardDrive },
  ];

  function go(route: Route) {
    store.leaveWatch();
    if (route === "gallery") {
      store.filter = { ...store.filter, favoritesOnly: false, collectionId: null };
    }
    store.route = route;
  }

  function showFavorites() {
    store.leaveWatch();
    store.filter = { ...store.filter, favoritesOnly: true, collectionId: null };
    store.route = "gallery";
  }

  // Koleksi bertingkat: induk bisa dibuka/ditutup; pilihan disimpan antar sesi.
  let expanded = $state<Set<number>>(new Set(JSON.parse(localStorage.getItem("ttk.expanded") ?? "[]") as number[]));

  function toggleExpand(id: number) {
    const next = new Set(expanded);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    expanded = next;
    localStorage.setItem("ttk.expanded", JSON.stringify([...next]));
  }

  // Induk dari koleksi yang sedang dibuka selalu terbuka, supaya posisinya terlihat.
  const visibleExpanded = $derived.by(() => {
    const set = new Set(expanded);
    for (const c of pathOf(store.collections, store.filter.collectionId).slice(0, -1)) set.add(c.id);
    return set;
  });
  const tree = $derived(flattenTree(store.collections, visibleExpanded));

  const isDark = $derived((store.settings?.theme ?? "dark") === "dark");

  /** "Sudah versi terbaru" tampil sebentar setelah pemeriksaan manual. */
  let upToDate = $state(false);
  let upToDateTimer: ReturnType<typeof setTimeout> | undefined;

  async function manualCheck() {
    try {
      const info = await store.checkUpdate();
      if (!info.available) {
        upToDate = true;
        clearTimeout(upToDateTimer);
        upToDateTimer = setTimeout(() => (upToDate = false), 4000);
      }
    } catch (e) {
      store.error(e, "Gagal memeriksa pembaruan");
    }
  }
  const favActive = $derived(store.route === "gallery" && store.filter.favoritesOnly);
</script>

<aside
  class="flex w-60 shrink-0 flex-col border-r border-line transition-transform duration-300 ease-out-soft
    {store.narrow
      ? `fixed inset-y-0 left-0 z-[60] w-72 max-w-[85vw] overflow-y-auto bg-surface shadow-2xl ${store.menuOpen ? 'translate-x-0' : '-translate-x-full'}`
      : 'relative bg-surface/60 backdrop-blur-xl'}"
  aria-hidden={store.narrow && !store.menuOpen}
  inert={store.narrow && !store.menuOpen}
>
  <div data-tauri-drag-region class="{store.narrow ? 'h-4' : 'h-10'} shrink-0"></div>
  <div class="flex items-center gap-3 px-6 pb-6" data-tauri-drag-region>
    <img src="/logo.svg" alt="" class="size-9 rounded-xl shadow-[0_8px_24px_-8px_var(--accent)]" />
    <div class="leading-tight">
      <p class="font-display text-[17px] font-bold tracking-tight">TontonanKu</p>
      <p class="text-[11px] text-muted">Tetap jalan walau offline</p>
    </div>
  </div>

  <nav class="flex flex-col gap-1 px-3">
    {#each nav as item (item.route)}
      {const active = $derived(store.route === item.route && !(item.route === "gallery" && favActive))}
      <button
        class="group relative flex h-10 items-center gap-3 rounded-xl px-3 text-sm font-medium transition-all duration-200
          {active ? 'bg-accent-soft text-accent' : 'text-muted hover:bg-fg/5 hover:text-fg'}"
        onclick={() => go(item.route)}
        oncontextmenu={item.route === "collections"
          ? (e) =>
              store.openContextMenu(e, [
                { label: "Buka Koleksi", icon: Clapperboard, action: () => go("collections") },
                ...collectionAreaMenu(),
              ])
          : undefined}
      >
        {#if active}
          <span class="absolute left-0 top-1/2 h-5 w-1 -translate-y-1/2 rounded-r-full bg-accent"></span>
        {/if}
        <item.icon class="size-[18px]" strokeWidth={2} />
        {item.label}
        {#if item.route === "downloads" && store.activeDownloads > 0}
          <span class="ml-auto grid h-5 min-w-5 place-items-center rounded-full bg-accent px-1.5 text-[11px] font-semibold text-white">
            {store.activeDownloads}
          </span>
        {:else if item.route === "subscriptions" && store.subscriptionNew > 0}
          <span class="ml-auto grid h-5 min-w-5 place-items-center rounded-full bg-fg/10 px-1.5 text-[11px] font-semibold text-fg" title="Video baru">
            {store.subscriptionNew}
          </span>
        {/if}
      </button>
      {#if item.route === "gallery"}
        <button
          class="flex h-10 items-center gap-3 rounded-xl px-3 text-sm font-medium transition-all duration-200
            {favActive ? 'bg-accent-soft text-accent' : 'text-muted hover:bg-fg/5 hover:text-fg'}"
          onclick={showFavorites}
        >
          <Heart class="size-[18px]" strokeWidth={2} />
          Favorit
        </button>
      {/if}
    {/each}
  </nav>

  {#if store.collections.length}
    <p class="mt-6 px-6 text-[11px] font-semibold uppercase tracking-wider text-muted/70" oncontextmenu={(e) => store.openContextMenu(e, collectionAreaMenu())}>
      Koleksimu
    </p>
    <div
      class="mt-2 flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto px-3 pb-2"
      role="list"
      oncontextmenu={(e) => store.openContextMenu(e, collectionAreaMenu())}
    >
      {#each tree as row (row.collection.id)}
        {const c = $derived(row.collection)}
        {const active = $derived(store.route === "gallery" && store.filter.collectionId === c.id)}
        {const open = $derived(visibleExpanded.has(c.id))}
        {const dropping = $derived(drag.target?.kind === "collection" && drag.target.id === c.id)}
        <div
          class="group flex h-9 items-center rounded-lg pr-2 text-[13px] transition-colors
            {dropping ? 'bg-accent-soft text-accent ring-1 ring-accent' : active ? 'bg-fg/5 text-fg' : drag.video ? 'text-fg outline-1 -outline-offset-1 outline-dashed outline-line' : 'text-muted hover:text-fg'}"
          style="padding-left: {4 + row.depth * 14}px"
          data-drop-collection={c.id}
          role="listitem"
          oncontextmenu={(e) => store.openContextMenu(e, collectionMenu(c))}
        >
          {#if row.hasChildren}
            <button
              class="grid size-6 shrink-0 place-items-center rounded-md hover:bg-fg/8"
              onclick={() => toggleExpand(c.id)}
              aria-label={open ? `Tutup ${c.name}` : `Buka ${c.name}`}
              aria-expanded={open}
            >
              <ChevronRight class="size-3.5 transition-transform duration-200 {open ? 'rotate-90' : ''}" />
            </button>
          {:else}
            <span class="size-6 shrink-0"></span>
          {/if}
          <button class="flex h-full min-w-0 flex-1 items-center justify-between gap-2 pl-1 text-left" onclick={() => store.openCollection(c.id)}>
            <span class="truncate">{c.name}</span>
            <span class="text-[11px] text-muted/70">{c.videoCount}</span>
          </button>
        </div>
      {/each}
    </div>
  {/if}

  <div class="mt-auto shrink-0 p-4">
    {#if store.party}
      <button
        class="mb-3 flex w-full items-center gap-2 rounded-xl bg-accent-soft px-3 py-2 text-left text-xs font-medium text-accent"
        onclick={() => (store.partyPicker = true)}
      >
        <Users class="size-4 shrink-0" />
        <span class="truncate">
          {store.party.role === "host" ? `Nonton bareng · ${store.party.members.length} ikut` : `Bersama ${store.party.hostName}`}
        </span>
      </button>
    {/if}
    {#if store.player?.mode === "dock" && !store.narrow}
      <!-- Tempat pemutar yang disimpan di menu (pemutarnya sendiri diposisikan di atas ruang ini). -->
      <div
        id="player-dock"
        class="mb-3 w-full"
        style="height: {store.dockHeight || (store.player.video.audioOnly ? 60 : 172)}px"
      ></div>
    {/if}
    <!-- Satu baris tiga ikon: tema, Pengaturan, pembaruan. -->
    <div class="grid grid-cols-3 gap-2">
      <button
        class="grid h-10 place-items-center rounded-xl border border-line text-muted transition-colors hover:text-fg"
        onclick={() => store.saveSettings({ theme: isDark ? "light" : "dark" })}
        aria-label={isDark ? "Mode terang" : "Mode gelap"}
        title={isDark ? "Mode terang" : "Mode gelap"}
      >
        {#if isDark}<Sun class="size-[18px]" />{:else}<Moon class="size-[18px]" />{/if}
      </button>
      <button
        class="grid h-10 place-items-center rounded-xl border transition-colors
          {store.route === 'settings' ? 'border-accent/40 bg-accent-soft text-accent' : 'border-line text-muted hover:text-fg'}"
        onclick={() => go("settings")}
        aria-label="Pengaturan"
        title="Pengaturan"
      >
        <Settings class="size-[18px]" />
      </button>
      {#if store.update?.available}
        <button
          class="relative grid h-10 place-items-center rounded-xl bg-accent text-white transition-opacity hover:opacity-90 disabled:opacity-70"
          onclick={() => (store.update?.installable ? store.installUpdate() : api.openReleasePage().catch((e) => store.error(e)))}
          disabled={store.updateInstalling}
          aria-label="Perbarui ke {store.update.latest}"
          title={store.updateInstalling
            ? store.updateProgress?.total
              ? `Mengunduh ${Math.round((store.updateProgress.downloaded / store.updateProgress.total) * 100)}%`
              : "Memperbarui…"
            : `Perbarui ke ${store.update.latest}`}
        >
          {#if store.updateInstalling}<LoaderCircle class="size-[18px] animate-spin" />{:else}<CircleArrowUp class="size-[18px]" />{/if}
        </button>
      {:else}
        <button
          class="grid h-10 place-items-center rounded-xl border border-line text-muted transition-colors hover:text-fg disabled:opacity-70"
          onclick={manualCheck}
          disabled={store.updateChecking || !isTauri}
          aria-label="Periksa pembaruan"
          title={upToDate ? "Sudah versi terbaru" : "Periksa pembaruan"}
        >
          {#if store.updateChecking}
            <LoaderCircle class="size-[18px] animate-spin" />
          {:else if upToDate}
            <CircleCheck class="size-[18px] text-emerald-500" />
          {:else}
            <RefreshCw class="size-[18px]" />
          {/if}
        </button>
      {/if}
    </div>
    <p class="mt-2.5 text-center text-[11px] text-muted/70">
      {store.update?.available ? `v${__APP_VERSION__} · ${store.update.latest} tersedia` : `TontonanKu v${__APP_VERSION__}`}
    </p>
  </div>
</aside>
