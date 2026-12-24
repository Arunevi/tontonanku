<script lang="ts">
  import { ArrowDownWideNarrow, CheckCheck, Clapperboard, ChevronLeft, ChevronRight, Download, EllipsisVertical, FolderPlus, Heart, FileInput, ListVideo, Play, Search, Send, SquareCheckBig, Tv, X } from "@lucide/svelte";
  import { childrenOf, descendantIds, pathOf } from "../collections";
  import { api, isAndroid } from "../api";
  import { formatDuration } from "../format";
  import { store } from "../store.svelte";
  import type { Collection, SortBy, Video } from "../types";
  import { fade, fly } from "svelte/transition";
  import { onDrop } from "../drag.svelte";
  import { collectionMenu } from "../menus";
  import VideoCard from "../components/VideoCard.svelte";

  let videos = $state<Video[]>([]);
  /** Mode pilih banyak video (untuk dikirim ke perangkat lain). */
  let selecting = $state(false);
  let picked = $state<Set<string>>(new Set());
  const pickedVideos = $derived(videos.filter((v) => picked.has(v.id)));

  function togglePick(id: string) {
    const next = new Set(picked);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    picked = next;
  }

  function stopSelecting() {
    selecting = false;
    picked = new Set();
  }

  function shareCollection() {
    if (!collection) return;
    store.sharing = { videos, collection };
  }
  let loading = $state(true);
  let searchEl = $state<HTMLInputElement>();
  let searchText = $state(store.filter.search);
  let searchTimer: ReturnType<typeof setTimeout> | undefined;

  const sortOptions: { value: SortBy; label: string }[] = [
    { value: "newest", label: "Terbaru" },
    { value: "title", label: "Judul (A–Z)" },
    { value: "duration", label: "Durasi terpanjang" },
    { value: "recently_played", label: "Terakhir ditonton" },
    { value: "manual", label: "Urutan saya" },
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

  /** Urutan bisa diatur dengan drag di galeri, Favorit dan koleksi (tanpa pencarian/filter kanal). */
  const reorderable = $derived(!store.filter.search && !store.filter.channel);

  $effect(() =>
    onDrop((dragged, target) => {
      if (target.kind !== "video" || !reorderable) return;
      const ids = videos.map((v) => v.id).filter((id) => id !== dragged.id);
      let at = ids.indexOf(target.id);
      if (at < 0) return;
      if (target.after) at++;
      ids.splice(at, 0, dragged.id);
      const byId = new Map(videos.map((v) => [v.id, v]));
      videos = ids.map((id) => byId.get(id)!).filter(Boolean);
      const cid = store.filter.collectionId;
      (cid != null ? api.reorderCollection(cid, ids) : api.reorderVideos(ids))
        .then(() => {
          if (store.filter.sort !== "manual") {
            store.filter = { ...store.filter, sort: "manual" };
            store.toast({ tone: "info", title: "Urutan disimpan", message: "Galeri kini diurutkan sesuai urutanmu." });
          }
        })
        .catch((e) => {
          store.error(e, "Urutan gagal disimpan");
          store.bumpLibrary();
        });
    }),
  );

  function onSearch(value: string) {
    searchText = value;
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => (store.filter = { ...store.filter, search: value }), 180);
  }

  const collection = $derived(store.collections.find((c) => c.id === store.filter.collectionId) ?? null);
  const crumbs = $derived(collection ? pathOf(store.collections, collection.id) : []);
  /** Di HP tidak ada pohon koleksi di menu kiri: subkoleksi dibuka dari baris di halaman ini. */
  const subs = $derived(store.narrow && collection ? childrenOf(store.collections, collection.id) : []);
  const subCount = $derived(collection ? descendantIds(store.collections, collection.id).size - 1 : 0);

  const isDefaultView = $derived(
    !store.filter.search && !store.filter.channel && !store.filter.favoritesOnly && store.filter.collectionId == null,
  );
  /** Galeri, Favorit dan halaman koleksi (tanpa pencarian/filter kanal) memakai slideshow besar di atas. */
  const showsHero = $derived(!store.filter.search && !store.filter.channel);
  const isInProgress = (v: Video) => v.lastPosition > 5 && v.lastPosition < v.duration - 10;

  type Slide = { video: Video; kind: "resume" | "new" | "recent" };
  const slideLabels: Record<Slide["kind"], string> = {
    resume: "Lanjutkan menonton",
    new: "Baru ditambahkan",
    recent: "Baru ditonton",
  };
  /** Slideshow: yang sedang ditonton, lalu yang terbaru, lalu yang baru ditonton (maks. 6). */
  const slides = $derived.by(() => {
    if (!showsHero || videos.length === 0) return [] as Slide[];
    const out: Slide[] = [];
    const seen = new Set<string>();
    const add = (list: Video[], kind: Slide["kind"], max: number) => {
      for (const v of list.slice(0, max)) {
        if (out.length >= 6 || seen.has(v.id)) continue;
        seen.add(v.id);
        out.push({ video: v, kind });
      }
    };
    const byPlayed = (a: Video, b: Video) => (b.lastPlayedAt ?? 0) - (a.lastPlayedAt ?? 0);
    add(videos.filter(isInProgress).sort(byPlayed), "resume", 3);
    add([...videos].sort((a, b) => b.downloadedAt - a.downloadedAt), "new", 3);
    add(videos.filter((v) => v.lastPlayedAt).sort(byPlayed), "recent", 6);
    add([...videos].sort((a, b) => b.downloadedAt - a.downloadedAt), "new", 6);
    return out;
  });
  let slideIndex = $state(0);
  let heroHover = $state(false);
  const hero = $derived(slides.length ? slides[slideIndex % slides.length] : undefined);

  // Kembali ke slide pertama saat daftarnya berganti (pindah koleksi, filter Favorit, dll.).
  let slideKey = "";
  $effect(() => {
    const key = slides.map((x) => x.video.id).join(",");
    if (key !== slideKey) {
      slideKey = key;
      slideIndex = 0;
    }
  });

  // Ganti slide otomatis tiap 7 detik, berhenti sementara saat kursor di atasnya.
  $effect(() => {
    if (slides.length < 2 || heroHover) return;
    const t = setInterval(() => (slideIndex = (slideIndex + 1) % slides.length), 7000);
    return () => clearInterval(t);
  });

  function showSlide(delta: number) {
    if (!slides.length) return;
    slideIndex = (slideIndex + delta + slides.length) % slides.length;
  }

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

{#snippet collectionMore(c: Collection)}
  <button
    class="btn-soft size-11 px-0 backdrop-blur"
    onclick={(e) => store.openMenuAt(e.currentTarget, `collection:${c.id}`, collectionMenu(c))}
    aria-label="Menu koleksi {c.name}"
    aria-haspopup="menu"
  >
    <EllipsisVertical class="size-5" />
  </button>
{/snippet}

{#if hero}
  {const hv = $derived(hero.video)}
  {const resume = $derived(hero.kind === "resume")}
  <section
    class="group/hero relative -mx-4 -mt-7 mb-10 h-[320px] overflow-hidden md:-mx-10 md:h-[380px]"
    onmouseenter={() => (heroHover = true)}
    onmouseleave={() => (heroHover = false)}
    aria-roledescription="carousel"
    aria-label="Sorotan"
  >
    {#each slides as sl, i (sl.video.id)}
      {const bg = $derived(api.fileSrc(sl.video.thumbnailPath))}
      {#if bg}
        <img
          src={bg}
          alt=""
          draggable="false"
          class="absolute inset-0 size-full scale-110 object-cover blur-[2px] transition-opacity duration-1000 {i === slideIndex % slides.length
            ? 'opacity-100'
            : 'opacity-0'}"
        />
      {/if}
    {/each}
    <div class="absolute inset-0 bg-gradient-to-r from-bg via-bg/80 to-bg/10"></div>
    <div class="absolute inset-0 bg-gradient-to-t from-bg via-transparent to-bg/30"></div>
    <div class="relative flex h-full max-w-2xl flex-col justify-end px-4 pb-10 md:px-10 md:pb-12">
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
            ? ` · termasuk ${subCount} subkoleksi${store.narrow ? "" : " (buka lewat menu kiri)"}`
            : ""}
        </p>
        {#key hv.id}
          <p class="mt-4 line-clamp-1 text-sm text-fg/90" in:fade={{ duration: 400 }}>
            <span class="text-muted">{slideLabels[hero.kind]}:</span> {hv.title}
            {#if resume}<span class="text-muted"> · sisa {formatDuration(hv.duration - hv.lastPosition)}</span>{/if}
          </p>
        {/key}
      {:else}
        {#key hv.id}
          <div in:fly={{ y: 10, duration: 450 }}>
            <p class="text-xs font-semibold uppercase tracking-[0.2em] text-accent">
              {store.filter.favoritesOnly ? `Favorit · ${slideLabels[hero.kind]}` : slideLabels[hero.kind]}
            </p>
            <h1 class="mt-3 line-clamp-2 font-display text-4xl font-bold leading-tight tracking-tight text-fg">{hv.title}</h1>
            <p class="mt-2 text-sm text-muted">
              {hv.channel} · {resume ? `sisa ${formatDuration(hv.duration - hv.lastPosition)}` : formatDuration(hv.duration)}
            </p>
          </div>
        {/key}
      {/if}
      {#if resume}
        <div class="mt-4 h-1 w-72 overflow-hidden rounded-full bg-fg/15">
          <div class="h-full rounded-full bg-accent" style="width: {(hv.lastPosition / hv.duration) * 100}%"></div>
        </div>
      {/if}
      <div class="mt-6 flex flex-wrap gap-3">
        <button class="btn-primary h-11 px-6" onclick={() => store.play(hv, videos, { resume })}>
          <Play class="size-4 fill-current" /> {resume ? "Lanjutkan" : "Putar"}
        </button>
        {#if collection}
          <button class="btn-soft h-11 px-5 backdrop-blur" onclick={() => store.play(videos[0], videos)}>
            <ListVideo class="size-4" /> Putar semua
          </button>
          {#if store.narrow}
            {@render collectionMore(collection)}
          {:else}
          <button class="btn-soft h-11 px-5 backdrop-blur" onclick={() => collection && (store.collectionDialog = { kind: "create", parentId: collection.id })} title="Buat koleksi di dalam {collection.name}">
            <FolderPlus class="size-4" /> Subkoleksi
          </button>
          <button class="btn-soft h-11 px-5 backdrop-blur" onclick={shareCollection} title="Kirim seluruh koleksi ke perangkat lain di jaringan yang sama">
            <Send class="size-4" /> Kirim koleksi
          </button>
          {/if}
        {:else}
          <button class="btn-soft h-11 px-5 backdrop-blur" onclick={() => store.toggleFavorite(hv)}>
            <Heart class="size-4 {hv.favorite ? 'fill-current text-accent' : ''}" />
            {hv.favorite ? "Favorit" : "Tambah favorit"}
          </button>
        {/if}
      </div>
    </div>

    {#if slides.length > 1}
      <button
        class="absolute left-3 top-1/2 grid size-10 -translate-y-1/2 place-items-center rounded-full bg-black/40 text-white opacity-0 backdrop-blur transition-opacity hover:bg-black/60 group-hover/hero:opacity-100"
        onclick={() => showSlide(-1)}
        aria-label="Sorotan sebelumnya"
      >
        <ChevronLeft class="size-5" />
      </button>
      <button
        class="absolute right-3 top-1/2 grid size-10 -translate-y-1/2 place-items-center rounded-full bg-black/40 text-white opacity-0 backdrop-blur transition-opacity hover:bg-black/60 group-hover/hero:opacity-100"
        onclick={() => showSlide(1)}
        aria-label="Sorotan berikutnya"
      >
        <ChevronRight class="size-5" />
      </button>
      <div class="absolute bottom-5 right-10 flex items-center gap-1.5">
        {#each slides as sl, i (sl.video.id)}
          <button
            class="h-1.5 rounded-full transition-all duration-300 {i === slideIndex % slides.length ? 'w-6 bg-accent' : 'w-1.5 bg-fg/30 hover:bg-fg/50'}"
            onclick={() => (slideIndex = i)}
            aria-label="Sorotan {i + 1}: {sl.video.title}"
            aria-current={i === slideIndex % slides.length}
          ></button>
        {/each}
      </div>
    {/if}
  </section>
{/if}

<header class="flex flex-wrap items-end justify-between gap-x-6 gap-y-4 {hero ? '' : 'pt-4'}">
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
        ? ` · termasuk ${subCount} subkoleksi${store.narrow ? "" : " (buka lewat menu kiri)"}`
        : ""}
    </p>
  </div>
  {/if}
  {#if collection && !hero}
    <div class="ml-auto flex shrink-0 gap-2">
      {#if store.narrow}
        {@render collectionMore(collection)}
      {:else}
      <button class="btn-soft" onclick={() => collection && (store.collectionDialog = { kind: "create", parentId: collection.id })} title="Buat koleksi di dalam {collection.name}">
        <FolderPlus class="size-4" /> Subkoleksi
      </button>
      <button class="btn-soft" onclick={shareCollection} disabled={!videos.length} title="Kirim seluruh koleksi ke perangkat lain di jaringan yang sama">
        <Send class="size-4" /> Kirim koleksi
      </button>
      {/if}
    </div>
  {/if}
  <div class="relative ml-auto w-full md:w-80">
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
    {:else if !store.narrow}
      <kbd class="absolute right-3 top-1/2 -translate-y-1/2 rounded-md border border-line px-1.5 text-[11px] text-muted">/</kbd>
    {/if}
  </div>
  {#if !isAndroid}
  <button class="btn-soft shrink-0" onclick={() => store.pickAndImport()} title="Impor video atau audio dari komputer (bisa juga diseret ke jendela)">
    <FileInput class="size-4" /> Impor
  </button>
  {/if}
</header>

{#if subs.length}
  <section class="mt-6" aria-label="Subkoleksi">
    <h2 class="text-xs font-semibold uppercase tracking-wider text-muted">Subkoleksi</h2>
    <div class="-mx-4 mt-3 flex gap-3 overflow-x-auto px-4 pb-1 [scrollbar-width:none]">
      {#each subs as c (c.id)}
        {const cover = $derived(api.fileSrc(c.coverPath))}
        <button class="relative aspect-[4/3] w-36 shrink-0 overflow-hidden rounded-2xl bg-sunken text-left ring-1 ring-line" onclick={() => store.openCollection(c.id)} oncontextmenu={(e) => store.openContextMenu(e, collectionMenu(c))}>
          {#if cover}
            <img src={cover} alt="" class="absolute inset-0 size-full object-cover" />
          {:else}
            <span class="absolute inset-0 grid place-items-center bg-gradient-to-br from-accent/25 to-sunken"><Clapperboard class="size-7 text-fg/30" /></span>
          {/if}
          <span class="absolute inset-0 bg-gradient-to-t from-black/85 via-black/20 to-transparent"></span>
          <span class="absolute inset-x-0 bottom-0 p-2.5">
            <span class="block truncate text-[13px] font-semibold text-white">{c.name}</span>
            <span class="block text-[11px] text-white/70">{c.videoCount} video</span>
          </span>
        </button>
      {/each}
    </div>
  </section>
{/if}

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
  {#if videos.length}
    <button class={selecting ? "chip-active" : "chip"} onclick={() => (selecting ? stopSelecting() : (selecting = true))}>
      <SquareCheckBig class="size-3.5" /> {selecting ? "Selesai memilih" : "Pilih"}
    </button>
  {/if}
  {#if reorderable && videos.length > 1 && !selecting}
    <span class="ml-auto hidden text-[11px] text-muted/80 lg:inline">Seret video untuk mengubah urutan atau memasukkannya ke koleksi di menu kiri</span>
  {/if}
  <label class="relative {reorderable && videos.length > 1 && !selecting ? 'ml-2' : 'ml-auto'} flex items-center">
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
        reorderable={reorderable && !selecting}
        {selecting}
        selected={picked.has(v.id)}
        onselect={() => togglePick(v.id)}
      />
    {/each}
  </div>
{/if}

{#if selecting}
  <!-- Bilah aksi mode pilih. -->
  <div class="sticky bottom-4 z-20 mx-auto mt-8 flex w-fit max-w-full flex-wrap items-center gap-2 rounded-2xl border border-line bg-elevated/95 p-2 pl-4 shadow-card backdrop-blur">
    <span class="text-sm font-medium tabular-nums">{picked.size} dipilih</span>
    <button
      class="btn-ghost h-9"
      onclick={() => (picked = picked.size === videos.length ? new Set() : new Set(videos.map((v) => v.id)))}
    >
      <CheckCheck class="size-4" /> {picked.size === videos.length ? "Kosongkan" : "Pilih semua"}
    </button>
    <button class="btn-primary h-9" disabled={!picked.size} onclick={() => (store.sharing = { videos: pickedVideos })}>
      <Send class="size-4" /> Kirim ke perangkat lain
    </button>
    <button class="btn-ghost h-9" onclick={stopSelecting} aria-label="Batal memilih"><X class="size-4" /></button>
  </div>
{/if}


