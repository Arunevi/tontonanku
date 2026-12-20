<script lang="ts">
  import {
    ArrowLeft,
    Captions,
    Heart,
    Maximize,
    Minimize,
    Music,
    Pause,
    Play,
    RotateCcw,
    RotateCw,
    SkipForward,
    Volume2,
    VolumeX,
  } from "@lucide/svelte";
  import { onDestroy, onMount } from "svelte";
  import { fade, fly } from "svelte/transition";
  import { api } from "../api";
  import { formatDuration, subtitleLabel } from "../format";
  import { store } from "../store.svelte";

  // Komponen ini di-mount ulang setiap video berganti (lihat {#key} di App.svelte).
  const session = store.player!;
  const video = session.video;
  const queue = session.queue;
  const nextVideo = (() => {
    const i = queue.findIndex((v) => v.id === video.id);
    return i >= 0 && i < queue.length - 1 ? queue[i + 1] : null;
  })();

  let el = $state<HTMLVideoElement>();
  let paused = $state(true);
  let current = $state(0);
  let duration = $state(video.duration);
  let buffered = $state(0);
  let volume = $state(Number(localStorage.getItem("ttk.volume") ?? 1));
  let muted = $state(false);
  let fullscreen = $state(false);
  let controlsVisible = $state(true);
  let subtitleLang = $state<string | null>(localStorage.getItem("ttk.subs") || null);
  let subsMenu = $state(false);
  let flash = $state<{ icon: "play" | "pause" | "fwd" | "back" | "vol"; text?: string } | null>(null);
  let resumeNotice = $state<number | null>(null);
  let countdown = $state<number | null>(null);
  let loadError = $state<string | null>(null);

  const src = api.fileSrc(video.filePath);
  const poster = api.fileSrc(video.thumbnailPath);
  const tracks = video.subtitles.map((s) => ({ ...s, src: api.fileSrc(s.path) })).filter((t) => t.src);

  let hideTimer: ReturnType<typeof setTimeout> | undefined;
  let saveTimer: ReturnType<typeof setInterval> | undefined;
  let countdownTimer: ReturnType<typeof setInterval> | undefined;
  let flashTimer: ReturnType<typeof setTimeout> | undefined;
  let lastSaved = video.lastPosition;

  function savePosition(pos = el?.currentTime ?? 0) {
    if (Math.abs(pos - lastSaved) < 1) return;
    lastSaved = pos;
    video.lastPosition = pos;
    api.savePosition(video.id, pos).catch(() => {});
  }

  function onLoaded() {
    if (!el) return;
    duration = el.duration || video.duration;
    el.volume = volume;
    const pos = video.lastPosition;
    if (pos > 5 && pos < duration - 10) {
      el.currentTime = pos;
      resumeNotice = pos;
      setTimeout(() => (resumeNotice = null), 6000);
    }
    applySubtitles();
    el.play().catch(() => {});
  }

  function applySubtitles() {
    if (!el) return;
    for (const t of Array.from(el.textTracks)) {
      t.mode = t.language === subtitleLang ? "showing" : "hidden";
    }
  }

  function setSubtitle(lang: string | null) {
    subtitleLang = lang;
    localStorage.setItem("ttk.subs", lang ?? "");
    applySubtitles();
    subsMenu = false;
  }

  function showFlash(f: typeof flash) {
    flash = f;
    clearTimeout(flashTimer);
    flashTimer = setTimeout(() => (flash = null), 650);
  }

  function toggle() {
    if (!el) return;
    if (el.paused) el.play().catch(() => {});
    else el.pause();
    showFlash({ icon: el.paused ? "pause" : "play" });
  }

  function seekBy(delta: number) {
    if (!el) return;
    el.currentTime = Math.min(Math.max(0, el.currentTime + delta), duration);
    showFlash({ icon: delta > 0 ? "fwd" : "back", text: `${Math.abs(delta)} dtk` });
  }

  function setVolume(v: number) {
    volume = Math.min(1, Math.max(0, v));
    muted = volume === 0;
    if (el) {
      el.volume = volume;
      el.muted = muted;
    }
    localStorage.setItem("ttk.volume", String(volume));
  }

  async function toggleFullscreen() {
    fullscreen = !fullscreen;
    try {
      await api.setFullscreen(fullscreen);
    } catch {
      fullscreen = !fullscreen;
    }
  }

  function close() {
    savePosition();
    if (fullscreen) api.setFullscreen(false).catch(() => {});
    store.player = null;
    store.libraryVersion++;
  }

  function playNext() {
    if (!nextVideo) return;
    clearInterval(countdownTimer);
    savePosition();
    store.player = { video: nextVideo, queue };
  }

  function onEnded() {
    // Tandai selesai supaya tidak "lanjut" dari ujung video.
    lastSaved = -10;
    savePosition(0);
    if (nextVideo && (store.settings?.autoplayNext ?? true)) {
      countdown = 5;
      countdownTimer = setInterval(() => {
        countdown = (countdown ?? 1) - 1;
        if (countdown <= 0) playNext();
      }, 1000);
    }
  }

  function cancelCountdown() {
    clearInterval(countdownTimer);
    countdown = null;
  }

  function poke() {
    controlsVisible = true;
    clearTimeout(hideTimer);
    hideTimer = setTimeout(() => {
      if (!paused && !subsMenu) controlsVisible = false;
    }, 2600);
  }

  function seekFromBar(e: MouseEvent | PointerEvent) {
    const bar = e.currentTarget as HTMLElement;
    const rect = bar.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    if (el) el.currentTime = ratio * duration;
  }

  let hoverRatio = $state<number | null>(null);

  function onkeydown(e: KeyboardEvent) {
    if ((e.target as HTMLElement)?.tagName === "INPUT" && (e.target as HTMLInputElement).type === "text") return;
    poke();
    switch (e.key) {
      case " ":
      case "k":
        e.preventDefault();
        toggle();
        break;
      case "ArrowRight":
        e.preventDefault();
        seekBy(e.shiftKey ? 30 : 10);
        break;
      case "ArrowLeft":
        e.preventDefault();
        seekBy(e.shiftKey ? -30 : -10);
        break;
      case "ArrowUp":
        e.preventDefault();
        setVolume(volume + 0.1);
        showFlash({ icon: "vol", text: `${Math.round(volume * 100)}%` });
        break;
      case "ArrowDown":
        e.preventDefault();
        setVolume(volume - 0.1);
        showFlash({ icon: "vol", text: `${Math.round(volume * 100)}%` });
        break;
      case "f":
      case "F":
        e.preventDefault();
        toggleFullscreen();
        break;
      case "m":
      case "M":
        setVolume(muted ? volume || 1 : 0);
        break;
      case "c":
      case "C":
        if (tracks.length) setSubtitle(subtitleLang ? null : tracks[0].lang);
        break;
      case "n":
      case "N":
        playNext();
        break;
      case "Escape":
        if (fullscreen) toggleFullscreen();
        else close();
        break;
    }
  }

  onMount(() => {
    saveTimer = setInterval(() => !paused && savePosition(), 5000);
    poke();
    api.isFullscreen().then((f) => (fullscreen = f)).catch(() => {});
  });

  onDestroy(() => {
    savePosition();
    clearInterval(saveTimer);
    clearInterval(countdownTimer);
    clearTimeout(hideTimer);
  });

  const progress = $derived(duration ? (current / duration) * 100 : 0);
</script>

<svelte:window {onkeydown} />

<div
  class="fixed inset-0 z-50 bg-black text-white {controlsVisible ? '' : 'cursor-none'}"
  transition:fade={{ duration: 220 }}
  onmousemove={poke}
  role="application"
  aria-label="Pemutar video"
>
  {#if src}
    <!-- svelte-ignore a11y_media_has_caption -->
    <video
      bind:this={el}
      {src}
      poster={video.audioOnly ? undefined : poster}
      class="absolute inset-0 size-full object-contain"
      bind:paused
      bind:currentTime={current}
      onloadedmetadata={onLoaded}
      onprogress={() => {
        if (el && el.buffered.length) buffered = (el.buffered.end(el.buffered.length - 1) / duration) * 100;
      }}
      onpause={() => {
        savePosition();
        controlsVisible = true;
      }}
      onended={onEnded}
      onerror={() => (loadError = "Berkas video tidak bisa diputar. Mungkin sudah dipindah atau dihapus dari disk.")}
      onclick={toggle}
      ondblclick={toggleFullscreen}
    >
      {#each tracks as t (t.lang)}
        <track kind="subtitles" srclang={t.lang} label={subtitleLabel(t.lang)} src={t.src} />
      {/each}
    </video>
  {:else}
    <div class="absolute inset-0">
      {#if poster}<img src={poster} alt="" class="size-full object-cover opacity-40 blur-sm" />{/if}
    </div>
  {/if}

  {#if video.audioOnly}
    <div class="pointer-events-none absolute inset-0 grid place-items-center">
      <div class="flex flex-col items-center">
        {#if poster}
          <img src={poster} alt="" class="w-[420px] rounded-3xl shadow-2xl ring-1 ring-white/10" />
        {:else}
          <div class="grid size-48 place-items-center rounded-3xl bg-white/5"><Music class="size-16 text-white/50" /></div>
        {/if}
      </div>
    </div>
  {/if}

  {#if loadError || !src}
    <div class="absolute inset-0 grid place-items-center p-10 text-center">
      <div>
        <p class="font-display text-xl font-semibold">Video tidak dapat diputar</p>
        <p class="mt-2 max-w-md text-sm text-white/70">{loadError ?? "Pratinjau browser tidak bisa memutar berkas lokal. Jalankan lewat Tauri."}</p>
        <button class="btn mt-6 bg-white/10 text-white hover:bg-white/20" onclick={close}>Kembali ke galeri</button>
      </div>
    </div>
  {/if}

  {#if flash}
    <div class="pointer-events-none absolute inset-0 grid place-items-center" transition:fade={{ duration: 150 }}>
      <div class="flex flex-col items-center gap-1 rounded-full bg-black/50 p-5 backdrop-blur">
        {#if flash.icon === "play"}<Play class="size-9 fill-current" />
        {:else if flash.icon === "pause"}<Pause class="size-9 fill-current" />
        {:else if flash.icon === "fwd"}<RotateCw class="size-9" />
        {:else if flash.icon === "back"}<RotateCcw class="size-9" />
        {:else}<Volume2 class="size-9" />{/if}
        {#if flash.text}<span class="text-xs font-semibold">{flash.text}</span>{/if}
      </div>
    </div>
  {/if}

  <!-- Bilah atas -->
  <div
    class="absolute inset-x-0 top-0 flex items-start gap-4 bg-gradient-to-b from-black/80 to-transparent px-8 pb-16 pt-10 transition-opacity duration-300 {controlsVisible
      ? 'opacity-100'
      : 'pointer-events-none opacity-0'}"
    data-tauri-drag-region
  >
    <button class="icon-btn size-10 bg-white/10 text-white hover:bg-white/20 hover:text-white" onclick={close} aria-label="Kembali">
      <ArrowLeft class="size-5" />
    </button>
    <div class="min-w-0 flex-1" data-tauri-drag-region>
      <p class="truncate font-display text-xl font-semibold">{video.title}</p>
      <p class="mt-0.5 text-sm text-white/60">{video.channel}</p>
    </div>
    <button
      class="icon-btn size-10 bg-white/10 hover:bg-white/20 {video.favorite ? 'text-accent hover:text-accent' : 'text-white hover:text-white'}"
      onclick={() => store.toggleFavorite(video)}
      aria-label="Favorit"
    >
      <Heart class="size-5 {video.favorite ? 'fill-current' : ''}" />
    </button>
  </div>

  {#if resumeNotice != null}
    <div class="absolute left-8 top-32 flex items-center gap-3 rounded-2xl bg-black/70 px-4 py-3 text-sm backdrop-blur" transition:fly={{ x: -12, duration: 250 }}>
      Melanjutkan dari {formatDuration(resumeNotice)}
      <button
        class="font-semibold text-accent hover:underline"
        onclick={() => {
          if (el) el.currentTime = 0;
          resumeNotice = null;
        }}>Mulai dari awal</button
      >
    </div>
  {/if}

  {#if countdown != null && nextVideo}
    {const nextThumb = $derived(api.fileSrc(nextVideo.thumbnailPath))}
    <div class="absolute bottom-32 right-8 w-80 overflow-hidden rounded-2xl bg-black/80 ring-1 ring-white/10 backdrop-blur" transition:fly={{ y: 12, duration: 250 }}>
      {#if nextThumb}<img src={nextThumb} alt="" class="aspect-video w-full object-cover" />{/if}
      <div class="p-4">
        <p class="text-xs text-white/60">Berikutnya dalam {countdown} detik</p>
        <p class="mt-1 line-clamp-2 text-sm font-semibold">{nextVideo.title}</p>
        <div class="mt-3 flex gap-2">
          <button class="btn-primary h-9 flex-1" onclick={playNext}><Play class="size-4 fill-current" /> Putar sekarang</button>
          <button class="btn h-9 bg-white/10 text-white hover:bg-white/20" onclick={cancelCountdown}>Batal</button>
        </div>
      </div>
    </div>
  {/if}

  <!-- Kontrol bawah -->
  <div
    class="absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/90 via-black/50 to-transparent px-8 pb-6 pt-20 transition-opacity duration-300 {controlsVisible
      ? 'opacity-100'
      : 'pointer-events-none opacity-0'}"
  >
    <div
      class="group/bar relative h-5 cursor-pointer"
      role="slider"
      tabindex="-1"
      aria-label="Posisi"
      aria-valuemin={0}
      aria-valuemax={Math.round(duration)}
      aria-valuenow={Math.round(current)}
      onpointerdown={(e) => {
        (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
        seekFromBar(e);
      }}
      onpointermove={(e) => {
        const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
        hoverRatio = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
        if (e.buttons === 1) seekFromBar(e);
      }}
      onpointerleave={() => (hoverRatio = null)}
    >
      <div class="absolute inset-x-0 top-1/2 h-1 -translate-y-1/2 overflow-hidden rounded-full bg-white/20 transition-all group-hover/bar:h-1.5">
        <div class="absolute inset-y-0 left-0 bg-white/30" style="width: {buffered}%"></div>
        <div class="absolute inset-y-0 left-0 bg-accent" style="width: {progress}%"></div>
      </div>
      <div
        class="absolute top-1/2 size-3.5 -translate-x-1/2 -translate-y-1/2 scale-0 rounded-full bg-accent shadow transition-transform group-hover/bar:scale-100"
        style="left: {progress}%"
      ></div>
      {#if hoverRatio != null}
        <div class="absolute -top-8 -translate-x-1/2 rounded-md bg-black/80 px-2 py-1 text-xs tabular-nums" style="left: {hoverRatio * 100}%">
          {formatDuration(hoverRatio * duration)}
        </div>
      {/if}
    </div>

    <div class="mt-3 flex items-center gap-2">
      <button class="icon-btn size-11 text-white hover:bg-white/10 hover:text-white" onclick={toggle} aria-label={paused ? "Putar" : "Jeda"}>
        {#if paused}<Play class="size-6 fill-current" />{:else}<Pause class="size-6 fill-current" />{/if}
      </button>
      <button class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white" onclick={() => seekBy(-10)} aria-label="Mundur 10 detik">
        <RotateCcw class="size-5" />
      </button>
      <button class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white" onclick={() => seekBy(10)} aria-label="Maju 10 detik">
        <RotateCw class="size-5" />
      </button>
      {#if nextVideo}
        <button class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white" onclick={playNext} aria-label="Video berikutnya" title="Berikutnya (N)">
          <SkipForward class="size-5" />
        </button>
      {/if}
      <div class="group/vol flex items-center">
        <button class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white" onclick={() => setVolume(muted ? volume || 1 : 0)} aria-label="Bisukan">
          {#if muted || volume === 0}<VolumeX class="size-5" />{:else}<Volume2 class="size-5" />{/if}
        </button>
        <input
          type="range"
          min="0"
          max="1"
          step="0.01"
          value={muted ? 0 : volume}
          oninput={(e) => setVolume(Number(e.currentTarget.value))}
          class="w-0 accent-[var(--accent)] opacity-0 transition-all duration-300 group-hover/vol:w-24 group-hover/vol:opacity-100"
          aria-label="Volume"
        />
      </div>
      <span class="ml-2 text-sm tabular-nums text-white/80">{formatDuration(current)} / {formatDuration(duration)}</span>

      <div class="ml-auto flex items-center gap-1">
        {#if tracks.length}
          <div class="relative">
            <button
              class="icon-btn size-10 hover:bg-white/10 {subtitleLang ? 'text-accent hover:text-accent' : 'text-white/80 hover:text-white'}"
              onclick={() => (subsMenu = !subsMenu)}
              aria-label="Subtitle"
              title="Subtitle (C)"
            >
              <Captions class="size-5" />
            </button>
            {#if subsMenu}
              <div class="absolute bottom-12 right-0 w-44 rounded-xl bg-black/90 p-1 ring-1 ring-white/10 backdrop-blur" transition:fly={{ y: 6, duration: 180 }}>
                <button class="flex h-9 w-full items-center rounded-lg px-3 text-left text-sm hover:bg-white/10 {subtitleLang == null ? 'text-accent' : ''}" onclick={() => setSubtitle(null)}>Mati</button>
                {#each tracks as t (t.lang)}
                  <button class="flex h-9 w-full items-center rounded-lg px-3 text-left text-sm hover:bg-white/10 {subtitleLang === t.lang ? 'text-accent' : ''}" onclick={() => setSubtitle(t.lang)}>
                    {subtitleLabel(t.lang)}
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        {/if}
        <button class="icon-btn size-10 text-white/80 hover:bg-white/10 hover:text-white" onclick={toggleFullscreen} aria-label="Layar penuh" title="Layar penuh (F)">
          {#if fullscreen}<Minimize class="size-5" />{:else}<Maximize class="size-5" />{/if}
        </button>
      </div>
    </div>
    <p class="mt-2 text-center text-[11px] text-white/40">
      Spasi putar/jeda · ←/→ 10 dtk · ↑/↓ volume · F layar penuh · C subtitle · N berikutnya · Esc kembali
    </p>
  </div>
</div>
