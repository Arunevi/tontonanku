<script lang="ts">
  import {
    ChevronRight,
    CircleArrowUp,
    CircleCheck,
    Clapperboard,
    Download,
    Heart,
    Library,
    LoaderCircle,
    Moon,
    RefreshCw,
    Settings,
    Sun,
  } from "@lucide/svelte";
  import { api, isTauri } from "../api";
  import { flattenTree, pathOf } from "../collections";
  import { store, type Route } from "../store.svelte";

  const nav: { route: Route; label: string; icon: typeof Library }[] = [
    { route: "gallery", label: "Galeri", icon: Library },
    { route: "downloads", label: "Unduh", icon: Download },
    { route: "collections", label: "Koleksi", icon: Clapperboard },
    { route: "settings", label: "Pengaturan", icon: Settings },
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

<aside class="relative flex w-60 shrink-0 flex-col border-r border-line bg-surface/60 backdrop-blur-xl">
  <div data-tauri-drag-region class="h-10 shrink-0"></div>
  <div class="flex items-center gap-3 px-6 pb-8" data-tauri-drag-region>
    <img src="/logo.svg" alt="" class="size-9 rounded-xl shadow-[0_8px_24px_-8px_var(--accent)]" />
    <div class="leading-tight">
      <p class="font-display text-[17px] font-bold tracking-tight">TontonanKu</p>
      <p class="text-[11px] text-muted">Bioskop pribadimu</p>
    </div>
  </div>

  <nav class="flex flex-col gap-1 px-3">
    {#each nav as item (item.route)}
      {const active = $derived(store.route === item.route && !(item.route === "gallery" && favActive))}
      <button
        class="group relative flex h-11 items-center gap-3 rounded-xl px-3 text-sm font-medium transition-all duration-200
          {active ? 'bg-accent-soft text-accent' : 'text-muted hover:bg-fg/5 hover:text-fg'}"
        onclick={() => go(item.route)}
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
        {/if}
      </button>
      {#if item.route === "gallery"}
        <button
          class="flex h-11 items-center gap-3 rounded-xl px-3 text-sm font-medium transition-all duration-200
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
    <p class="mt-8 px-6 text-[11px] font-semibold uppercase tracking-wider text-muted/70">Koleksimu</p>
    <div class="mt-2 flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto px-3 pb-2">
      {#each tree as row (row.collection.id)}
        {const c = $derived(row.collection)}
        {const active = $derived(store.route === "gallery" && store.filter.collectionId === c.id)}
        {const open = $derived(visibleExpanded.has(c.id))}
        <div
          class="group flex h-9 items-center rounded-lg pr-2 text-[13px] transition-colors {active ? 'bg-fg/5 text-fg' : 'text-muted hover:text-fg'}"
          style="padding-left: {4 + row.depth * 14}px"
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
    {#if store.player?.mode === "dock"}
      <!-- Tempat pemutar yang disimpan di menu (pemutarnya sendiri diposisikan di atas ruang ini). -->
      <div
        id="player-dock"
        class="mb-3 w-full"
        style="height: {store.dockHeight || (store.player.video.audioOnly ? 60 : 172)}px"
      ></div>
    {/if}
    <button
      class="flex h-10 w-full items-center justify-center gap-2 rounded-xl border border-line text-xs font-medium text-muted transition-colors hover:text-fg"
      onclick={() => store.saveSettings({ theme: isDark ? "light" : "dark" })}
    >
      {#if isDark}<Sun class="size-4" /> Mode terang{:else}<Moon class="size-4" /> Mode gelap{/if}
    </button>
    {#if store.update?.available}
      <button
        class="mt-2 flex h-10 w-full items-center justify-center gap-2 rounded-xl bg-accent text-xs font-semibold text-white transition-opacity hover:opacity-90 disabled:opacity-70"
        onclick={() => (store.update?.installable ? store.installUpdate() : api.openReleasePage().catch((e) => store.error(e)))}
        disabled={store.updateInstalling}
        title={store.update.installable ? "Unduh dan pasang versi baru" : "Buka halaman rilis"}
      >
        {#if store.updateInstalling}
          <LoaderCircle class="size-4 animate-spin" />
          {store.updateProgress?.total
            ? `Mengunduh ${Math.round((store.updateProgress.downloaded / store.updateProgress.total) * 100)}%`
            : "Memperbarui…"}
        {:else}
          <CircleArrowUp class="size-4" /> Perbarui ke {store.update.latest}
        {/if}
      </button>
    {:else}
      <button
        class="mt-2 flex h-10 w-full items-center justify-center gap-2 rounded-xl border border-line text-xs font-medium text-muted transition-colors hover:text-fg disabled:opacity-70"
        onclick={manualCheck}
        disabled={store.updateChecking || !isTauri}
      >
        {#if store.updateChecking}
          <LoaderCircle class="size-4 animate-spin" /> Memeriksa…
        {:else if upToDate}
          <CircleCheck class="size-4" /> Sudah versi terbaru
        {:else}
          <RefreshCw class="size-4" /> Periksa pembaruan
        {/if}
      </button>
    {/if}
    <p class="mt-3 text-center text-[11px] text-muted/70">TontonanKu v{__APP_VERSION__}</p>
  </div>
</aside>
