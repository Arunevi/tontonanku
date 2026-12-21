<script lang="ts">
  import { Check, EllipsisVertical, FolderPlus, Heart, Info, ListEnd, ListStart, Music, Pencil, Play, Send, Trash2 } from "@lucide/svelte";
  import { store } from "../store.svelte";
  import { api } from "../api";
  import { formatBytes, formatDuration, formatRelative, resolutionLabel } from "../format";
  import type { Video } from "../types";
  import { beginDrag, drag } from "../drag.svelte";

  let {
    video,
    onplay,
    onfavorite,
    oncollect,
    ondelete,
    oninspect,
    reorderable = false,
    selecting = false,
    selected = false,
    onselect,
  }: {
    video: Video;
    onplay: () => void;
    onfavorite: () => void;
    oncollect: () => void;
    ondelete: () => void;
    oninspect: () => void;
    /** Boleh dijadikan sasaran untuk mengatur urutan dengan drag. */
    reorderable?: boolean;
    /** Mode pilih: klik memilih video, bukan memutarnya. */
    selecting?: boolean;
    selected?: boolean;
    onselect?: () => void;
  } = $props();

  /** Sisi tempat video yang diseret akan diletakkan (garis penanda). */
  const dropSide = $derived(
    drag.target?.kind === "video" && drag.target.id === video.id ? (drag.target.after ? "after" : "before") : null,
  );
  const beingDragged = $derived(drag.video?.id === video.id);

  let hovering = $state(false);
  let previewing = $state(false);
  let menuOpen = $state(false);
  let videoEl = $state<HTMLVideoElement>();
  let timer: ReturnType<typeof setTimeout> | undefined;

  const thumb = $derived(api.fileSrc(video.thumbnailPath));
  const src = $derived(api.fileSrc(video.filePath));
  const watched = $derived(video.duration > 0 ? Math.min(100, (video.lastPosition / video.duration) * 100) : 0);
  const res = $derived(resolutionLabel(video.height, video.audioOnly));
  /** Jumlah berkas lain (resolusi tambahan / audio) dan total ukuran semua berkas. */
  const extraFiles = $derived(Math.max(0, (video.files?.length ?? 1) - 1));
  const totalSize = $derived(video.files?.length ? video.files.reduce((s, f) => s + f.filesize, 0) : video.filesize);

  function enter() {
    hovering = true;
    if (video.audioOnly || !src) return;
    // Preview singkat: putar tanpa suara dari ~20% durasi setelah jeda kecil.
    timer = setTimeout(() => (previewing = true), 450);
  }

  function leave() {
    hovering = false;
    previewing = false;
    clearTimeout(timer);
  }

  function onloaded() {
    if (!videoEl) return;
    videoEl.currentTime = Math.max(0, video.duration * 0.2);
    videoEl.play().catch(() => {});
  }
</script>

<div
  class="group relative select-none transition-opacity {beingDragged ? 'opacity-40' : ''}"
  role="listitem"
  data-drop-video={reorderable ? video.id : undefined}
  onpointerdown={(e) => !selecting && beginDrag(e, video)}
  ondragstart={(e) => e.preventDefault()}
  onmouseenter={enter}
  onmouseleave={() => {
    leave();
    menuOpen = false;
  }}
>
  <button
    class="relative block aspect-video w-full overflow-hidden rounded-2xl bg-sunken ring-1 ring-line transition-all duration-500 ease-out-soft
      group-hover:-translate-y-1 group-hover:shadow-card group-hover:ring-accent/40"
    onclick={() => {
      if (drag.justDropped) return;
      if (selecting) onselect?.();
      else onplay();
    }}
    aria-label={selecting ? `${selected ? "Batal pilih" : "Pilih"} ${video.title}` : `Putar ${video.title}`}
    aria-pressed={selecting ? selected : undefined}
  >
    {#if thumb}
      <img
        src={thumb}
        alt=""
        loading="lazy"
        draggable="false"
        class="absolute inset-0 size-full object-cover transition-transform duration-700 ease-out-soft group-hover:scale-105"
      />
    {:else}
      <div class="absolute inset-0 grid place-items-center bg-gradient-to-br from-accent/30 to-sunken">
        <Music class="size-10 text-fg/40" />
      </div>
    {/if}

    {#if previewing && src}
      <!-- svelte-ignore a11y_media_has_caption -->
      <video
        bind:this={videoEl}
        {src}
        muted
        playsinline
        loop
        preload="metadata"
        onloadedmetadata={onloaded}
        class="absolute inset-0 size-full object-cover animate-fade-up"
      ></video>
    {/if}

    <div class="absolute inset-0 bg-gradient-to-t from-black/70 via-transparent to-transparent opacity-80"></div>

    <div
      class="absolute inset-0 grid place-items-center opacity-0 transition-opacity duration-300 group-hover:opacity-100 {previewing ? '!opacity-0' : ''}"
    >
      <span class="grid size-14 place-items-center rounded-full bg-white/90 text-black shadow-xl backdrop-blur">
        <Play class="ml-0.5 size-6 fill-current" />
      </span>
    </div>

    <div class="absolute bottom-2.5 right-2.5 flex items-center gap-1.5">
      {#if res}
        <span class="rounded-md bg-black/60 px-1.5 py-0.5 text-[10px] font-semibold tracking-wide text-white backdrop-blur" title={video.files?.map((f) => f.label).join(", ")}>
          {res}{extraFiles ? ` +${extraFiles}` : ""}
        </span>
      {/if}
      <span class="rounded-md bg-black/70 px-1.5 py-0.5 text-[11px] font-semibold tabular-nums text-white backdrop-blur">
        {formatDuration(video.duration)}
      </span>
    </div>

    {#if selecting}
      <div class="absolute inset-0 transition-colors {selected ? 'bg-accent/25 ring-4 ring-inset ring-accent' : ''}"></div>
      <span
        class="absolute left-2.5 top-2.5 grid size-7 place-items-center rounded-full border-2 shadow
          {selected ? 'border-accent bg-accent text-white' : 'border-white/90 bg-black/30 text-transparent backdrop-blur'}"
      >
        <Check class="size-4" strokeWidth={3} />
      </span>
    {/if}

    {#if watched > 1}
      <div class="absolute inset-x-0 bottom-0 h-1 bg-white/20">
        <div class="h-full bg-accent" style="width: {watched}%"></div>
      </div>
    {/if}
  </button>

  <button
    class="absolute left-2.5 top-2.5 grid size-8 place-items-center rounded-full backdrop-blur transition-all duration-200
      {video.favorite ? 'bg-accent text-white' : 'bg-black/50 text-white opacity-0 group-hover:opacity-100 hover:bg-black/70'}"
    onclick={onfavorite}
    aria-label={video.favorite ? "Hapus dari favorit" : "Tambah ke favorit"}
    aria-pressed={video.favorite}
  >
    <Heart class="size-4 {video.favorite ? 'fill-current' : ''}" />
  </button>

  <div class="mt-3 flex gap-2">
    <div class="min-w-0 flex-1">
      <p class="line-clamp-2 text-[14px] font-semibold leading-snug text-fg" title={video.title}>{video.title}</p>
      <p class="mt-1 truncate text-[12.5px] text-muted">
        {video.channel || "Tanpa kanal"} · {formatRelative(video.downloadedAt)} · {formatBytes(totalSize, 0)}
      </p>
    </div>
    <div class="relative">
      <button
        class="icon-btn size-8 opacity-0 transition-opacity group-hover:opacity-100 {menuOpen ? 'opacity-100' : ''}"
        onclick={() => (menuOpen = !menuOpen)}
        aria-label="Menu lainnya"
      >
        <EllipsisVertical class="size-4" />
      </button>
      {#if menuOpen}
        <div class="absolute right-0 top-9 z-30 w-56 overflow-hidden rounded-xl border border-line bg-elevated p-1 shadow-card animate-fade-up">
          <button
            class="flex h-9 w-full items-center gap-2.5 rounded-lg px-3 text-[13px] hover:bg-fg/5"
            onclick={() => {
              menuOpen = false;
              store.playNextInQueue(video);
            }}><ListStart class="size-4 text-muted" /> Putar berikutnya</button
          >
          <button
            class="flex h-9 w-full items-center gap-2.5 rounded-lg px-3 text-[13px] hover:bg-fg/5"
            onclick={() => {
              menuOpen = false;
              store.addToQueue(video);
            }}><ListEnd class="size-4 text-muted" /> Tambah ke antrean</button
          >
          <div class="my-1 h-px bg-line"></div>
          <button
            class="flex h-9 w-full items-center gap-2.5 rounded-lg px-3 text-[13px] hover:bg-fg/5"
            onclick={() => {
              menuOpen = false;
              store.renaming = video;
            }}><Pencil class="size-4 text-muted" /> Ganti nama</button
          >
          <button
            class="flex h-9 w-full items-center gap-2.5 rounded-lg px-3 text-[13px] hover:bg-fg/5"
            onclick={() => {
              menuOpen = false;
              store.sharing = { videos: [video] };
            }}><Send class="size-4 text-muted" /> Kirim ke perangkat lain</button
          >
          <button
            class="flex h-9 w-full items-center gap-2.5 rounded-lg px-3 text-[13px] hover:bg-fg/5"
            onclick={() => {
              menuOpen = false;
              oninspect();
            }}><Info class="size-4 text-muted" /> Detail berkas</button
          >
          <button
            class="flex h-9 w-full items-center gap-2.5 rounded-lg px-3 text-[13px] hover:bg-fg/5"
            onclick={() => {
              menuOpen = false;
              oncollect();
            }}><FolderPlus class="size-4 text-muted" /> Simpan ke koleksi</button
          >
          <button
            class="flex h-9 w-full items-center gap-2.5 rounded-lg px-3 text-[13px] text-accent hover:bg-accent-soft"
            onclick={() => {
              menuOpen = false;
              ondelete();
            }}><Trash2 class="size-4" /> Hapus video</button
          >
        </div>
      {/if}
    </div>
  </div>
  {#if dropSide}
    <div
      class="pointer-events-none absolute -top-1 bottom-0 w-1 rounded-full bg-accent shadow-[0_0_12px_var(--accent)] {dropSide === 'before' ? '-left-3.5' : '-right-3.5'}"
    ></div>
  {/if}
</div>
