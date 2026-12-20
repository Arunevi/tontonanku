<script lang="ts">
  import { ArrowDownWideNarrow, ChevronRight, Download, FolderPlus, Heart, ListVideo, Play, Search, Tv, X } from "@lucide/svelte";
  import { childrenOf, descendantIds, pathOf } from "../collections";
  import Modal from "../components/Modal.svelte";
  import { api } from "../api";
  import { formatDuration } from "../format";
  import { store } from "../store.svelte";
  import type { SortBy, Video } from "../types";
  import VideoCard from "../components/VideoCard.svelte";
  import CollectionPicker from "../components/CollectionPicker.svelte";
  import DeleteDialog from "../components/DeleteDialog.svelte";

  let videos = $state<Video[]>([]);
  let loading = $state(true);
  let collecting = $state<Video | null>(null);
  let deleting = $state<Video | null>(null);
  let searchEl = $state<HTMLInputElement>();
  let searchText = $state(store.filter.search);
  let searchTimer: ReturnType<typeof setTimeout> | undefined;

  const sortOptions: { value: SortBy; label: string }[] = [
    { value: "newest", label: "Terbaru" },
    { value: "title", label: "Judul (A–Z)" },
    { value: "duration", label: "Durasi terpanjang" },
    { value: "recently_played", label: "Terakhir ditonton" },
  ];

  $effect(() => {
    // Dependensi: filter + versi pustaka.
    const f = { ...store.filter };
    void store.libraryVersion;
    loading = true;
    api
      .listVideos(f)
      .then((v) => (videos = v))
      .catch((e) => store.error(e, "Gagal memuat galeri"))
      .finally(() => (loading = false));
  });

  function onSearch(value: string) {
    searchText = value;
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => (store.filter = { ...store.filter, search: value }), 180);
  }

  const collection = $derived(store.collections.find((c) => c.id === store.filter.collectionId) ?? null);
  const crumbs = $derived(collection ? pathOf(store.collections, collection.id) : []);
  const subCount = $derived(collection ? descendantIds(store.collections, collection.id).size - 1 : 0);
  const directChildren = $derived(collection ? childrenOf(store.collections, collection.id) : []);

  let creatingSub = $state(false);
  let subName = $state("");

  async function createSub(e: SubmitEvent) {
    e.preventDefault();
    if (!collection || !subName.trim()) return;
    try {
      await api.createCollection(subName, collection.id);
      store.toast({ tone: "success", title: "Subkoleksi dibuat", message: `${subName.trim()} di dalam ${collection.name}` });
      subName = "";
      creatingSub = false;
      await store.refreshMeta();
    } catch (err) {
      store.error(err);
    }
  }
  const isDefaultView = $derived(
    !store.filter.search && !store.filter.channel && !store.filter.favoritesOnly && store.filter.collectionId == null,
  );
  /** Galeri utama dan halaman koleksi (tanpa pencarian/filter lain) memakai sorotan besar di atas. */
  const showsHero = $derived(
    !store.filter.search && !store.filter.channel && !store.filter.favoritesOnly,
  );
  const isInProgress = (v: Video) => v.lastPosition > 5 && v.lastPosition < v.duration - 10;
  /** Video yang sedang ditonton; bila tidak ada, video terbaru di galeri/koleksi ini. */
  const hero = $derived.by(() => {
    if (!showsHero || videos.length === 0) return undefined;
    const resume = videos
      .filter(isInProgress)
      .sort((a, b) => (b.lastPlayedAt ?? 0) - (a.lastPlayedAt ?? 0))[0];
    if (resume) return { video: resume, resume: true };
    const newest = videos.reduce((a, b) => (b.downloadedAt > a.downloadedAt ? b : a));
    return { video: newest, resume: false };
  });
  const heading = $derived(
    collection ? collection.name : store.filter.favoritesOnly ? "Favorit" : "Galeri",
  );
  const totalDuration = $derived(videos.reduce((s, v) => s + v.duration, 0));

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "/" && document.activeElement?.tagName !== "INPUT" && !store.player) {
      e.preventDefault();
      searchEl?.focus();
    }
  }
</script>

<svelte:window {onkeydown} />

{#if hero}
  {const hv = $derived(hero.video)}
  {const thumb = $derived(api.fileSrc(hv.thumbnailPath))}
  <section class="relative -mx-10 -mt-7 mb-10 h-[360px] overflow-hidden">
    {#if thumb}
      <img src={thumb} alt="" class="absolute inset-0 size-full scale-110 object-cover blur-[2px]" />
    {/if}
    <div class="absolute inset-0 bg-gradient-to-r from-bg via-bg/80 to-bg/10"></div>
    <div class="absolute inset-0 bg-gradient-to-t from-bg via-transparent to-bg/30"></div>
    <div class="relative flex h-full max-w-2xl flex-col justify-end px-10 pb-10">
      {#if collection}
        <nav class="flex flex-wrap items-center gap-1 text-xs font-semibold uppercase tracking-[0.2em] text-accent" aria-label="Lokasi koleksi">
          <button class="hover:underline" onclick={() => (store.route = "collections")}>Koleksi</button>
          {#each crumbs.slice(0, -1) as c (c.id)}
            <ChevronRight class="size-3" />
            <button class="hover:underline" onclick={() => store.openCollection(c.id)}>{c.name}</button>
          {/each}
        </nav>
        <h1 class="mt-3 font-display text-4xl font-bold leading-tight tracking-tight text-fg">{collection.name}</h1>
        <p class="mt-2 text-sm text-muted">
          {videos.length} video · {formatDuration(totalDuration)} total tontonan{subCount
            ? ` · termasuk ${subCount} subkoleksi (buka lewat menu kiri)`
            : ""}
        </p>
        <p class="mt-4 line-clamp-1 text-sm text-fg/90">
          <span class="text-muted">{hero.resume ? "Lanjutkan:" : "Terbaru:"}</span> {hv.title}
          {#if hero.resume}<span class="text-muted"> · sisa {formatDuration(hv.duration - hv.lastPosition)}</span>{/if}
        </p>
      {:else}
        <p class="text-xs font-semibold uppercase tracking-[0.2em] text-accent">
          {hero.resume ? "Lanjutkan menonton" : "Baru ditambahkan"}
        </p>
        <h1 class="mt-3 line-clamp-2 font-display text-4xl font-bold leading-tight tracking-tight text-fg">{hv.title}</h1>
        <p class="mt-2 text-sm text-muted">
          {hv.channel} · {hero.resume ? `sisa ${formatDuration(hv.duration - hv.lastPosition)}` : formatDuration(hv.duration)}
        </p>
      {/if}
      {#if hero.resume}
        <div class="mt-4 h-1 w-72 overflow-hidden rounded-full bg-fg/15">
          <div class="h-full rounded-full bg-accent" style="width: {(hv.lastPosition / hv.duration) * 100}%"></div>
        </div>
      {/if}
      <div class="mt-6 flex gap-3">
        <button class="btn-primary h-11 px-6" onclick={() => store.play(hv, videos)}>
          <Play class="size-4 fill-current" /> {hero.resume ? "Lanjutkan" : "Putar"}
        </button>
        {#if collection}
          {#if hero.video !== videos[0] || hero.resume}
            <button class="btn-soft h-11 px-5 backdrop-blur" onclick={() => store.play(videos[0], videos)}>
              <ListVideo class="size-4" /> Putar dari awal
            </button>
          {/if}
          <button class="btn-soft h-11 px-5 backdrop-blur" onclick={() => (creatingSub = true)} title="Buat koleksi di dalam {collection.name}">
            <FolderPlus class="size-4" /> Subkoleksi
          </button>
        {:else}
          <button class="btn-soft h-11 px-5 backdrop-blur" onclick={() => store.toggleFavorite(hv)}>
            <Heart class="size-4 {hv.favorite ? 'fill-current text-accent' : ''}" />
            {hv.favorite ? "Favorit" : "Tambah favorit"}
          </button>
        {/if}
      </div>
    </div>
  </section>
{/if}

<header class="flex items-end justify-between gap-6 {hero ? '' : 'pt-4'}">
  {#if !(collection && hero)}
  <div>
    {#if collection}
      <nav class="flex flex-wrap items-center gap-1 text-xs font-semibold uppercase tracking-[0.2em] text-accent" aria-label="Lokasi koleksi">
        <button class="hover:underline" onclick={() => (store.route = "collections")}>Koleksi</button>
        {#each crumbs.slice(0, -1) as c (c.id)}
          <ChevronRight class="size-3" />
          <button class="hover:underline" onclick={() => store.openCollection(c.id)}>{c.name}</button>
        {/each}
      </nav>
    {/if}
    <h1 class="page-title">{heading}</h1>
    <p class="mt-1 text-sm text-muted">
      {videos.length} video · {formatDuration(totalDuration)} total tontonan{subCount
        ? ` · termasuk ${subCount} subkoleksi (buka lewat menu kiri)`
        : ""}
    </p>
  </div>
  {/if}
  {#if collection && !hero}
    <button class="btn-soft ml-auto shrink-0" onclick={() => (creatingSub = true)} title="Buat koleksi di dalam {collection.name}">
      <FolderPlus class="size-4" /> Subkoleksi
    </button>
  {/if}
  <div class="relative ml-auto w-80">
    <Search class="pointer-events-none absolute left-3.5 top-1/2 size-4 -translate-y-1/2 text-muted" />
    <input
      bind:this={searchEl}
      class="input pl-10 pr-10"
      placeholder="Cari judul atau kanal…"
      value={searchText}
      oninput={(e) => onSearch(e.currentTarget.value)}
    />
    {#if searchText}
      <button class="icon-btn absolute right-1 top-1/2 size-8 -translate-y-1/2" onclick={() => onSearch("")} aria-label="Hapus pencarian">
        <X class="size-4" />
      </button>
    {:else}
      <kbd class="absolute right-3 top-1/2 -translate-y-1/2 rounded-md border border-line px-1.5 text-[11px] text-muted">/</kbd>
    {/if}
  </div>
</header>

<div class="mt-6 flex flex-wrap items-center gap-2">
  <button
    class={store.filter.favoritesOnly ? "chip-active" : "chip"}
    onclick={() => (store.filter = { ...store.filter, favoritesOnly: !store.filter.favoritesOnly })}
  >
    <Heart class="size-3.5 {store.filter.favoritesOnly ? 'fill-current' : ''}" /> Favorit
  </button>
  {#if collection}
    <button class="chip-active" onclick={() => store.openCollection(null)}>
      {collection.name} <X class="size-3.5" />
    </button>
  {/if}
  <span class="mx-1 h-5 w-px bg-line"></span>
  <button
    class={store.filter.channel == null ? "chip-active" : "chip"}
    onclick={() => (store.filter = { ...store.filter, channel: null })}>Semua kanal</button
  >
  {#each store.channels as ch (ch)}
    <button
      class={store.filter.channel === ch ? "chip-active" : "chip"}
      onclick={() => (store.filter = { ...store.filter, channel: store.filter.channel === ch ? null : ch })}
    >
      <Tv class="size-3.5" />{ch}
    </button>
  {/each}
  <label class="relative ml-auto flex items-center">
    <ArrowDownWideNarrow class="pointer-events-none absolute left-3 size-3.5 text-muted" />
    <select
      class="h-8 appearance-none rounded-full border border-line bg-surface pl-8 pr-4 text-xs font-medium text-fg outline-none"
      value={store.filter.sort}
      onchange={(e) => (store.filter = { ...store.filter, sort: e.currentTarget.value as SortBy })}
      aria-label="Urutkan"
    >
      {#each sortOptions as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
    </select>
  </label>
</div>

{#if loading && videos.length === 0}
  <div class="mt-8 grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-x-6 gap-y-9">
    {#each Array(8) as _, i (i)}
      <div>
        <div class="aspect-video animate-pulse rounded-2xl bg-fg/5"></div>
        <div class="mt-3 h-4 w-4/5 animate-pulse rounded bg-fg/5"></div>
        <div class="mt-2 h-3 w-1/2 animate-pulse rounded bg-fg/5"></div>
      </div>
    {/each}
  </div>
{:else if videos.length === 0}
  <div class="mt-16 flex flex-col items-center text-center">
    <div class="grid size-20 place-items-center rounded-3xl bg-accent-soft">
      <Download class="size-9 text-accent" />
    </div>
    {#if isDefaultView}
      <h2 class="mt-6 font-display text-xl font-semibold">Galerimu masih kosong</h2>
      <p class="mt-2 max-w-sm text-sm text-muted">Tempel tautan video atau playlist di halaman Unduh. Setelah selesai, video bisa ditonton kapan saja tanpa internet.</p>
      <button class="btn-primary mt-6" onclick={() => (store.route = "downloads")}><Download class="size-4" /> Mulai mengunduh</button>
    {:else}
      <h2 class="mt-6 font-display text-xl font-semibold">Tidak ada yang cocok</h2>
      <p class="mt-2 text-sm text-muted">Coba kata kunci lain atau hapus filter.</p>
      <button
        class="btn-soft mt-6"
        onclick={() => {
          searchText = "";
          store.filter = { search: "", channel: null, favoritesOnly: false, collectionId: null, sort: store.filter.sort };
        }}>Hapus semua filter</button
      >
    {/if}
  </div>
{:else}
  <div class="mt-8 grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-x-6 gap-y-9" role="list">
    {#each videos as v (v.id)}
      <VideoCard
        video={v}
        onplay={() => store.play(v, videos)}
        onfavorite={() => store.toggleFavorite(v)}
        oncollect={() => (collecting = v)}
        ondelete={() => (deleting = v)}
        oninspect={() => (store.inspecting = v)}
      />
    {/each}
  </div>
{/if}

{#if creatingSub && collection}
  <Modal title="Subkoleksi baru di {collection.name}" onclose={() => (creatingSub = false)}>
    {#if directChildren.length}
      <p class="-mt-2 mb-3 text-xs text-muted">Sudah ada: {directChildren.map((c) => c.name).join(", ")}</p>
    {/if}
    <form class="flex gap-2" onsubmit={createSub}>
      <!-- svelte-ignore a11y_autofocus -->
      <input class="input h-10" bind:value={subName} placeholder="mis. nama band" maxlength="80" autofocus />
      <button class="btn-primary h-10 shrink-0" type="submit" disabled={!subName.trim()}>Buat</button>
    </form>
    <p class="mt-3 text-xs text-muted">Video di subkoleksi ikut tampil saat {collection.name} dibuka.</p>
  </Modal>
{/if}

{#if collecting}
  <CollectionPicker video={collecting} onclose={() => (collecting = null)} />
{/if}
{#if deleting}
  <DeleteDialog video={deleting} onclose={() => (deleting = null)} />
{/if}
