<script lang="ts">
  import {
    Check,
    CircleAlert,
    CircleCheck,
    CircleStop,
    ClipboardPaste,
    Clock,
    Captions,
    Copy,
    Download,
    HardDrive,
    Link2,
    LoaderCircle,
    Music,
    Pause,
    Play,
    RotateCcw,
    Trash2,
    TriangleAlert,
    Wifi,
    X,
  } from "@lucide/svelte";
  import { flip } from "svelte/animate";
  import { fly } from "svelte/transition";
  import { api, isAndroid } from "../api";
  import { copyText, errorReport } from "../clipboard";
  import { errorTitle, formatBytes, formatEta, formatRelative, formatSpeed, qualityChoices, qualityLabel, subtitleLabel, toAppError } from "../format";
  import { store, type MenuItem } from "../store.svelte";
  import type { AppError, DownloadJob, Entry, InspectResult, Quality } from "../types";
  import PlaylistDialog from "../components/PlaylistDialog.svelte";
  import ResolutionDialog from "../components/ResolutionDialog.svelte";
  import ToolsSetup from "../components/ToolsSetup.svelte";

  const toolsReady = $derived(store.tools?.ready ?? true);

  let url = $state("");
  /** Kualitas yang dipilih di form; boleh lebih dari satu. */
  let qualities = $state<Quality[]>([store.settings?.defaultQuality ?? "best"]);
  let busy = $state(false);
  let inputError = $state<AppError | null>(null);
  let playlist = $state<InspectResult | null>(null);
  let single = $state<InspectResult | null>(null);

  // Playlist dari menu Bagikan Android.
  $effect(() => {
    if (!store.sharedPlaylist) return;
    playlist = store.sharedPlaylist;
    store.sharedPlaylist = null;
  });

  function toggleQuality(q: Quality) {
    if (qualities.includes(q)) {
      if (qualities.length > 1) qualities = qualities.filter((x) => x !== q);
    } else {
      qualities = [...qualities, q];
    }
  }

  const order: Record<DownloadJob["status"], number> = { running: 0, processing: 0, queued: 1, paused: 1, failed: 2, canceled: 3, completed: 4 };
  const jobs = $derived(
    store.downloads.slice().sort((a, b) => order[a.status] - order[b.status] || a.createdAt - b.createdAt),
  );
  const stats = $derived({
    active: store.downloads.filter((j) => j.status === "running" || j.status === "processing").length,
    queued: store.downloads.filter((j) => j.status === "queued").length,
    paused: store.downloads.filter((j) => j.status === "paused").length,
    done: store.downloads.filter((j) => j.status === "completed").length,
  });
  const hasFinished = $derived(store.downloads.some((j) => ["completed", "failed", "canceled"].includes(j.status)));

  async function submit(e?: SubmitEvent) {
    e?.preventDefault();
    inputError = null;
    const value = url.trim();
    if (!value) {
      inputError = { kind: "invalid_url", message: "Tempelkan alamat video atau playlist terlebih dulu." };
      return;
    }
    busy = true;
    try {
      const info = await api.inspectUrl(value);
      if (info.entries.length > 1) {
        playlist = info;
        return;
      }
      // Video tunggal: tampilkan resolusi yang tersedia (termasuk yang sudah diunduh).
      single = info;
    } catch (err) {
      inputError = toAppError(err);
    } finally {
      busy = false;
    }
  }

  async function enqueue(entries: Entry[], chosen: Quality[] = qualities) {
    playlist = null;
    single = null;
    try {
      const res = await api.addDownloads(entries, chosen);
      url = "";
      store.afterEnqueue(res);
      if (res.added.length > 1) {
        store.toast({ tone: "success", title: `${res.added.length} unduhan masuk antrean` });
      } else if (res.added.length === 1) {
        store.toast({ tone: "success", title: "Masuk antrean", message: res.added[0].title });
      }
      if (res.skipped.length) {
        store.toast({
          tone: "info",
          title: `${res.skipped.length} video dilewati`,
          message: "Kualitas itu sudah ada di galeri atau sedang diunduh.",
        });
      }
    } catch (err) {
      store.error(err, "Gagal menambahkan ke antrean");
    }
  }

  async function cancelAll() {
    try {
      const n = await api.cancelAllDownloads();
      if (n) store.toast({ tone: "info", title: `${n} unduhan dibatalkan` });
    } catch (e) {
      store.error(e);
    }
  }

  let copiedId = $state<string | null>(null);

  async function copyError(job: DownloadJob) {
    if (job.error && (await copyText(errorReport(job.error, job)))) {
      copiedId = job.id;
      setTimeout(() => copiedId === job.id && (copiedId = null), 2000);
    }
  }

  async function paste() {
    try {
      const text = (await api.readClipboard()).trim();
      if (!text) {
        store.toast({ tone: "info", title: "Clipboard kosong", message: "Salin dulu tautan videonya, lalu tekan Tempel lagi." });
        return;
      }
      url = text;
      inputError = null;
    } catch {
      store.toast({
        tone: "info",
        title: "Tidak bisa membaca clipboard",
        message: isAndroid ? "Tahan jari di kotak tautan, lalu pilih Tempel." : "Tempel manual dengan ⌘V atau Ctrl+V.",
      });
    }
  }

  /** Menu klik kanan untuk satu unduhan. */
  function jobMenu(job: DownloadJob): MenuItem[] {
    const running = job.status === "running" || job.status === "processing";
    const items: MenuItem[] = [];
    if (job.status === "completed" && job.videoId) {
      items.push({
        label: "Putar",
        icon: Play,
        action: () =>
          api
            .getVideo(job.videoId)
            .then((v) => store.play(v))
            .catch((e) => store.error(e, "Video tidak ditemukan di galeri")),
      });
    }
    if (job.status === "paused") items.push({ label: "Lanjutkan sekarang", icon: Play, action: () => store.resumeDownloads([job.id]) });
    if (job.status === "failed" || job.status === "canceled") items.push({ label: "Coba lagi", icon: RotateCcw, action: () => act(() => api.retryDownload(job.id)) });
    if (/^https?:\/\//.test(job.url)) {
      items.push({
        label: "Salin tautan",
        icon: Link2,
        action: async () => store.toast((await copyText(job.url)) ? { tone: "success", title: "Tautan disalin" } : { tone: "error", title: "Tautan gagal disalin" }, 2500),
      });
    }
    if (job.status === "failed" && job.error) items.push({ label: "Salin pesan error", icon: Copy, action: () => copyError(job) });
    if (running || job.status === "queued" || job.status === "paused") {
      if (items.length) items.push("sep");
      items.push({ label: "Batalkan unduhan", icon: X, danger: true, action: () => act(() => api.cancelDownload(job.id)) });
    }
    return items;
  }

  async function act(fn: () => Promise<void>) {
    try {
      await fn();
    } catch (e) {
      store.error(e);
    }
  }
</script>

<header class="pt-4">
  <h1 class="page-title">Unduh</h1>
  <p class="mt-1 text-sm text-muted">Tempel tautan video atau playlist. Hasilnya tersimpan di perangkatmu dan bisa diputar tanpa internet.</p>
</header>

{#if !toolsReady}
  <div class="mt-8"><ToolsSetup compact /></div>
{/if}

<form class="card relative mt-8 overflow-hidden p-4 md:p-6 {toolsReady ? '' : 'pointer-events-none opacity-50'}" onsubmit={submit}>
  <div class="pointer-events-none absolute -right-24 -top-24 size-72 rounded-full bg-accent/20 blur-3xl"></div>
  <div class="relative flex flex-col gap-3 sm:flex-row">
    <div class="relative min-w-0 flex-1">
      <Link2 class="pointer-events-none absolute left-4 top-1/2 size-[18px] -translate-y-1/2 text-muted" />
      <input
        class="input h-13 pl-11 pr-28 text-[15px] {inputError ? '!border-accent/70 !ring-accent/15 ring-4' : ''}"
        placeholder="https://www.youtube.com/watch?v=…"
        bind:value={url}
        oninput={() => (inputError = null)}
        disabled={busy}
        spellcheck="false"
        autocomplete="off"
      />
      <button type="button" class="btn-ghost absolute right-1.5 top-1/2 h-10 -translate-y-1/2 px-3 text-xs text-muted" onclick={paste}>
        <ClipboardPaste class="size-4" /> Tempel
      </button>
    </div>
    <button class="btn-primary h-13 w-full px-7 text-[15px] sm:w-auto" type="submit" disabled={busy || !toolsReady}>
      {#if busy}
        <LoaderCircle class="size-4 animate-spin" /> Membaca tautan…
      {:else}
        <Download class="size-4" /> Unduh
      {/if}
    </button>
  </div>

  {#if inputError}
    <div class="relative mt-3 flex items-start gap-2 text-sm text-accent" transition:fly={{ y: -4, duration: 200 }}>
      <CircleAlert class="mt-0.5 size-4 shrink-0" />
      <p class="select-text"><span class="font-semibold">{errorTitle(inputError)}.</span> {inputError.message}</p>
      <button type="button" class="ml-auto shrink-0 text-xs font-semibold hover:underline" onclick={() => inputError && copyText(errorReport(inputError))}>Salin</button>
    </div>
  {/if}

  <div class="relative mt-5 flex flex-wrap items-center gap-2">
    <span class="mr-2 text-[13px] text-muted">Kualitas</span>
    {#each qualityChoices as q (q)}
      <button type="button" class={qualities.includes(q) ? "chip-active" : "chip"} aria-pressed={qualities.includes(q)} onclick={() => toggleQuality(q)}>
        {#if qualities.includes(q)}<Check class="size-3.5" />{/if}{qualityLabel(q)}
      </button>
    {/each}
    <span class="w-full text-xs text-muted sm:ml-auto sm:w-auto">Bisa pilih lebih dari satu. Video diutamakan H.264 + AAC (MP4).</span>
  </div>
</form>

<section class="mt-10">
  <div class="flex flex-wrap items-center gap-x-6 gap-y-2">
    <h2 class="font-display text-lg font-semibold">Antrean</h2>
    <div class="flex flex-wrap gap-x-4 gap-y-1 whitespace-nowrap text-xs text-muted">
      <span class="flex items-center gap-1.5"><span class="size-2 rounded-full bg-accent"></span>{stats.active} berjalan</span>
      <span class="flex items-center gap-1.5"><span class="size-2 rounded-full bg-amber-400"></span>{stats.queued} menunggu</span>
      {#if stats.paused}
        <span class="flex items-center gap-1.5"><span class="size-2 rounded-full bg-sky-400"></span>{stats.paused} dijeda</span>
      {/if}
      <span class="flex items-center gap-1.5"><span class="size-2 rounded-full bg-emerald-500"></span>{stats.done} selesai</span>
    </div>
    <div class="flex w-full flex-wrap gap-1 sm:ml-auto sm:w-auto">
      {#if stats.paused}
        <button class="btn-soft h-8 px-3 text-xs" onclick={() => store.resumeDownloads([])}>
          <Play class="size-3.5" /> Lanjutkan semua ({stats.paused})
        </button>
      {/if}
      {#if stats.active + stats.queued > 1}
        <button class="btn-ghost h-8 px-3 text-xs text-muted hover:text-accent" onclick={cancelAll}>
          <CircleStop class="size-3.5" /> Batalkan semua ({stats.active + stats.queued})
        </button>
      {/if}
      {#if hasFinished}
        <button class="btn-ghost h-8 px-3 text-xs text-muted" onclick={() => act(() => api.clearFinishedDownloads())}>
          <Trash2 class="size-3.5" /> Bersihkan yang selesai
        </button>
      {/if}
    </div>
  </div>

  {#if store.network && !store.network.allowed && stats.paused}
    <div class="mt-4 flex items-start gap-3 rounded-2xl bg-sky-500/10 p-4 text-sm">
      <Wifi class="mt-0.5 size-4 shrink-0 text-sky-500" />
      <p>
        Unduhan dijeda karena Wi-Fi <span class="font-semibold">{store.network.ssid ? `"${store.network.ssid}"` : "ini"}</span> bukan pilihan.
        Semuanya lanjut sendiri saat tersambung ke Wi-Fi pilihan, atau tekan Lanjutkan untuk tetap mengunduh di sini.
        <button class="font-semibold text-accent hover:underline" onclick={() => (store.route = "settings")}>Atur Wi-Fi</button>
      </p>
    </div>
  {/if}

  {#if jobs.length === 0}
    <div class="mt-4 flex flex-col items-center rounded-2xl border border-dashed border-line py-14 text-center">
      <HardDrive class="size-8 text-muted/60" />
      <p class="mt-3 text-sm text-muted">Belum ada unduhan. Tautan yang kamu tempel akan muncul di sini.</p>
    </div>
  {:else}
    <ul class="mt-4 flex flex-col gap-3">
      {#each jobs as job (job.id)}
        {const running = $derived(job.status === "running" || job.status === "processing")}
        <li
          class="card flex flex-wrap items-center gap-3 p-3 sm:flex-nowrap sm:gap-4 sm:p-4"
          animate:flip={{ duration: 300 }}
          in:fly={{ y: 8, duration: 250 }}
          oncontextmenu={(e) => store.openContextMenu(e, jobMenu(job))}
        >
          <div
            class="grid size-10 shrink-0 place-items-center rounded-xl sm:size-11
              {job.status === 'failed'
              ? 'bg-accent-soft text-accent'
              : job.status === 'completed'
                ? 'bg-emerald-500/12 text-emerald-500'
                : 'bg-fg/5 text-muted'}"
          >
            {#if job.status === "failed"}<CircleAlert class="size-5" />
            {:else if job.status === "completed"}<CircleCheck class="size-5" />
            {:else if job.status === "queued"}<Clock class="size-5" />
            {:else if job.status === "paused"}<Pause class="size-5" />
            {:else if job.quality === "audio"}<Music class="size-5" />
            {:else}<LoaderCircle class="size-5 animate-spin text-accent" />{/if}
          </div>

          <div class="min-w-0 flex-1">
            <div class="flex items-baseline gap-3">
              <p class="truncate text-sm font-semibold">{job.title}</p>
              <span class="shrink-0 rounded-md bg-fg/5 px-1.5 py-0.5 text-[10px] font-semibold text-muted">{qualityLabel(job.quality)}</span>
            </div>

            {#if job.status === "failed" && job.error}
              <p class="mt-1 line-clamp-2 select-text text-[13px] text-accent" title={job.error.message}>
                <span class="font-semibold">{errorTitle(job.error)}:</span> {job.error.message}
              </p>
            {:else}
              <div class="mt-2 flex items-center gap-3">
                <div class="h-1.5 flex-1 overflow-hidden rounded-full bg-fg/8">
                  <div
                    class="relative h-full rounded-full transition-[width] duration-500 ease-out-soft
                      {job.status === 'completed' ? 'bg-emerald-500' : job.status === 'canceled' ? 'bg-muted/40' : 'bg-accent'}"
                    style="width: {job.status === 'queued' || job.status === 'paused' ? 0 : job.progress}%"
                  >
                    {#if running}<div class="progress-stripes absolute inset-0"></div>{/if}
                  </div>
                </div>
                <span class="w-12 text-right text-xs font-semibold tabular-nums">{job.status === "queued" || job.status === "paused" ? "" : `${Math.floor(job.progress)}%`}</span>
              </div>
              <div class="mt-1.5 flex flex-wrap gap-x-3 gap-y-0.5 whitespace-nowrap text-xs text-muted tabular-nums sm:gap-x-4">
                <span>{job.stage}</span>
                {#if job.status === "running"}
                  <span>{formatBytes(job.downloadedBytes)}{job.totalBytes ? ` / ${formatBytes(job.totalBytes)}` : ""}</span>
                  <span>{formatSpeed(job.speed)}</span>
                  <span>sisa {formatEta(job.eta)}</span>
                {:else if job.status === "completed" && job.totalBytes}
                  <span>{formatBytes(job.totalBytes)}</span>
                {/if}
              </div>
              {#if job.warning}
                <p class="mt-1 flex select-text items-center gap-1.5 text-xs text-amber-500"><TriangleAlert class="size-3.5 shrink-0" />{job.warning}</p>
              {/if}
            {/if}
          </div>

          <div class="flex w-full shrink-0 justify-end gap-1 empty:hidden sm:w-auto">
            {#if job.status === "failed" && job.error}
              <button class="btn-ghost h-9 px-3 text-xs text-muted" onclick={() => copyError(job)} title="Salin pesan error dan log">
                {#if copiedId === job.id}<Check class="size-3.5" /> Tersalin{:else}<Copy class="size-3.5" /> Salin{/if}
              </button>
            {/if}
            {#if job.status === "failed" || job.status === "canceled"}
              <button class="btn-soft h-9 px-3 text-xs" onclick={() => act(() => api.retryDownload(job.id))}>
                <RotateCcw class="size-3.5" /> Coba lagi
              </button>
            {/if}
            {#if job.status === "paused"}
              <button class="btn-soft h-9 px-3 text-xs" onclick={() => store.resumeDownloads([job.id])} title="Unduh sekarang walau Wi-Fi bukan pilihan">
                <Play class="size-3.5" /> Lanjutkan
              </button>
            {/if}
            {#if running || job.status === "queued" || job.status === "paused"}
              <button class="btn-ghost h-9 px-3 text-xs text-muted hover:text-accent" onclick={() => act(() => api.cancelDownload(job.id))}>
                <X class="size-3.5" /> Batal
              </button>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</section>

{#if store.subtitleJobs.length}
  <section class="mt-10">
    <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
      <h2 class="font-display text-lg font-semibold">Antrean subtitle</h2>
      <span class="text-xs text-muted">Subtitle yang gagal diunduh dicoba lagi otomatis.</span>
    </div>
    <ul class="mt-4 flex flex-col gap-2">
      {#each store.subtitleJobs as sj (sj.videoId + sj.langs)}
        <li class="card flex flex-wrap items-center gap-3 px-3 py-3 sm:flex-nowrap sm:gap-4 sm:px-4">
          <div class="grid size-9 shrink-0 place-items-center rounded-xl bg-fg/5 text-muted">
            {#if sj.status === "running"}<LoaderCircle class="size-4 animate-spin text-accent" />{:else}<Captions class="size-4" />{/if}
          </div>
          <div class="min-w-0 flex-1">
            <p class="truncate text-sm font-semibold">{sj.title}</p>
            <p class="truncate text-xs text-muted">
              {sj.langs.split(",").map(subtitleLabel).join(", ")} ·
              {#if sj.status === "running"}
                sedang dicoba
              {:else if sj.nextAttemptAt > Date.now() + 365 * 86400000}
                tidak dicoba otomatis lagi{sj.lastError ? `: ${sj.lastError}` : ""}
              {:else}
                dicoba lagi {formatRelative(sj.nextAttemptAt)}{sj.attempts ? ` (percobaan ke-${sj.attempts + 1})` : ""}
              {/if}
            </p>
          </div>
          <button
            class="btn-soft h-8 px-3 text-xs"
            disabled={sj.status === "running"}
            onclick={() => act(() => api.retrySubtitleJob(sj.videoId, sj.langs))}
          >
            <RotateCcw class="size-3.5" /> Coba sekarang
          </button>
          <button class="icon-btn size-8 hover:text-accent" onclick={() => act(() => api.removeSubtitleJob(sj.videoId, sj.langs))} aria-label="Hapus dari antrean">
            <X class="size-4" />
          </button>
        </li>
      {/each}
    </ul>
  </section>
{/if}

{#if playlist}
  <PlaylistDialog result={playlist} onconfirm={(e) => enqueue(e)} onclose={() => (playlist = null)} />
{/if}
{#if single && single.entries[0]}
  {const entry = $derived(single.entries[0])}
  <ResolutionDialog
    {entry}
    downloaded={single.downloaded[entry.id] ?? []}
    queued={single.queued[entry.id] ?? []}
    preselect={qualities}
    onconfirm={(chosen) => enqueue([entry], chosen)}
    onclose={() => (single = null)}
  />
{/if}
