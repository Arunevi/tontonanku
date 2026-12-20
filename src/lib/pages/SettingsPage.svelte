<script lang="ts">
  import { CircleArrowUp, CircleAlert, CircleCheck, ExternalLink, FolderOpen, LoaderCircle, Moon, RefreshCw, Sun } from "@lucide/svelte";
  import { onDestroy, onMount } from "svelte";
  import { api, isTauri } from "../api";
  import { formatBytes, qualityChoices, qualityLabel, toAppError } from "../format";
  import { store } from "../store.svelte";
  import type { Quality, ToolInfo, UpdateProgress } from "../types";
  import Segmented from "../components/Segmented.svelte";
  import ToolsSetup from "../components/ToolsSetup.svelte";

  let tools = $state<ToolInfo | null>(null);
  let updating = $state(false);
  let updateMessage = $state<{ ok: boolean; text: string } | null>(null);

  const s = $derived(store.settings!);
  const qualityOptions = qualityChoices.map((q) => ({ value: q as Quality, label: qualityLabel(q) }));

  // ---------- Pembaruan aplikasi ----------
  let checking = $state(false);
  let installing = $state(false);
  let updateError = $state<string | null>(null);
  let progress = $state<UpdateProgress | null>(null);
  let unlisten: (() => void) | undefined;

  async function checkUpdate() {
    checking = true;
    updateError = null;
    try {
      store.update = await api.checkAppUpdate();
      localStorage.setItem("ttk.updateCheckedAt", String(Date.now()));
    } catch (e) {
      updateError = toAppError(e).message;
    } finally {
      checking = false;
    }
  }

  async function installUpdate() {
    installing = true;
    updateError = null;
    progress = null;
    try {
      await api.installAppUpdate();
      progress = { downloaded: 0, total: null, stage: "Memasang dan membuka ulang aplikasi…" };
    } catch (e) {
      updateError = toAppError(e).message;
      installing = false;
    }
  }

  onMount(async () => {
    tools = await api.toolInfo().catch(() => null);
    unlisten = await api.onUpdateProgress((p) => (progress = p));
  });

  onDestroy(() => unlisten?.());

  // Muat ulang versi yt-dlp setelah alat selesai diunduh.
  $effect(() => {
    if (store.tools?.ready && !store.tools.installing) api.toolInfo().then((t) => (tools = t)).catch(() => {});
  });

  async function pickFolder() {
    try {
      const dir = await api.pickFolder(s.downloadDir);
      if (dir) await store.saveSettings({ downloadDir: dir });
    } catch (e) {
      store.error(e);
    }
  }

  async function updateYtdlp() {
    updating = true;
    updateMessage = null;
    try {
      updateMessage = { ok: true, text: await api.updateYtdlp() };
      tools = await api.toolInfo().catch(() => tools);
    } catch (e) {
      const msg = e && typeof e === "object" && "message" in e ? String(e.message) : String(e);
      updateMessage = { ok: false, text: msg };
    } finally {
      updating = false;
    }
  }
</script>

{#snippet row(title: string, desc: string)}
  <div class="min-w-0 flex-1">
    <p class="text-sm font-semibold">{title}</p>
    <p class="mt-0.5 text-[13px] text-muted">{desc}</p>
  </div>
{/snippet}

<header class="pt-4">
  <h1 class="page-title">Pengaturan</h1>
  <p class="mt-1 text-sm text-muted">Semua data tersimpan di perangkat ini.</p>
</header>

<div class="mt-8 flex max-w-3xl flex-col gap-6">
  <section class="card divide-y divide-line">
    <h2 class="px-6 pb-3 pt-5 text-xs font-semibold uppercase tracking-wider text-muted">Unduhan</h2>
    <div class="flex items-center gap-6 px-6 py-5">
      {@render row("Folder penyimpanan", "Tempat video, thumbnail, dan subtitle disimpan.")}
      <div class="flex w-[340px] gap-2">
        <input class="input h-10 truncate font-mono text-xs" value={s.downloadDir} readonly title={s.downloadDir} />
        <button class="btn-soft h-10 shrink-0" onclick={pickFolder} disabled={!isTauri}><FolderOpen class="size-4" /> Pilih</button>
      </div>
    </div>
    <div class="flex items-center gap-6 px-6 py-5">
      {@render row("Kualitas default", "Dipakai saat menambahkan unduhan baru.")}
      <Segmented options={qualityOptions} value={s.defaultQuality} onchange={(q) => store.saveSettings({ defaultQuality: q })} size="sm" />
    </div>
    <div class="flex items-center gap-6 px-6 py-5">
      {@render row("Unduhan paralel", "Jumlah video yang diunduh bersamaan.")}
      <div class="flex w-56 items-center gap-4">
        <input
          type="range"
          min="1"
          max="6"
          step="1"
          value={s.maxParallel}
          onchange={(e) => store.saveSettings({ maxParallel: Number(e.currentTarget.value) })}
          class="flex-1 accent-[var(--accent)]"
          aria-label="Unduhan paralel"
        />
        <span class="grid size-9 place-items-center rounded-lg bg-sunken font-display text-sm font-bold tabular-nums">{s.maxParallel}</span>
      </div>
    </div>
  </section>

  <section class="card divide-y divide-line">
    <h2 class="px-6 pb-3 pt-5 text-xs font-semibold uppercase tracking-wider text-muted">Tampilan & pemutar</h2>
    <div class="flex items-center gap-6 px-6 py-5">
      {@render row("Tema", "Mode gelap cocok untuk menonton malam hari.")}
      <div class="flex gap-2">
        <button class={s.theme === "dark" ? "chip-active h-9 px-4" : "chip h-9 px-4"} onclick={() => store.saveSettings({ theme: "dark" })}>
          <Moon class="size-4" /> Gelap
        </button>
        <button class={s.theme === "light" ? "chip-active h-9 px-4" : "chip h-9 px-4"} onclick={() => store.saveSettings({ theme: "light" })}>
          <Sun class="size-4" /> Terang
        </button>
      </div>
    </div>
    <div class="flex items-center gap-6 px-6 py-5">
      {@render row("Putar berikutnya otomatis", "Lanjut ke video berikutnya setelah hitung mundur 5 detik.")}
      <button
        class="relative h-7 w-12 rounded-full transition-colors duration-200 {s.autoplayNext ? 'bg-accent' : 'bg-fg/15'}"
        role="switch"
        aria-checked={s.autoplayNext}
        aria-label="Putar berikutnya otomatis"
        onclick={() => store.saveSettings({ autoplayNext: !s.autoplayNext })}
      >
        <span class="absolute top-1 size-5 rounded-full bg-white shadow transition-all duration-200 ease-out-soft {s.autoplayNext ? 'left-6' : 'left-1'}"></span>
      </button>
    </div>
  </section>

  <section class="card divide-y divide-line">
    <h2 class="px-6 pb-3 pt-5 text-xs font-semibold uppercase tracking-wider text-muted">Mesin pengunduh</h2>
    {#if store.tools && !store.tools.ready}
      <div class="px-6 py-5"><ToolsSetup /></div>
    {/if}
    <div class="flex items-center gap-6 px-6 py-5">
      {@render row("yt-dlp", tools?.ytdlpVersion ? `Versi ${tools.ytdlpVersion}` : "Belum terpasang. Unduh alat pengunduh di atas.")}
      <button class="btn-soft" onclick={updateYtdlp} disabled={updating || !tools?.ytdlpVersion}>
        {#if updating}<LoaderCircle class="size-4 animate-spin" /> Memperbarui…{:else}<RefreshCw class="size-4" /> Perbarui yt-dlp{/if}
      </button>
    </div>
    {#if updateMessage}
      <div class="flex items-start gap-2 px-6 py-4 text-[13px] {updateMessage.ok ? 'text-emerald-500' : 'text-accent'}">
        {#if updateMessage.ok}<CircleCheck class="mt-0.5 size-4 shrink-0" />{:else}<CircleAlert class="mt-0.5 size-4 shrink-0" />{/if}
        <p>{updateMessage.text}</p>
      </div>
    {/if}
    <div class="flex gap-8 px-6 py-5 text-[13px]">
      {#each [["ffmpeg", tools?.ffmpegFound], ["Deno (runtime JS untuk YouTube)", tools?.denoFound]] as [name, ok] (name)}
        <span class="flex items-center gap-2 {ok ? 'text-fg' : 'text-muted'}">
          {#if ok}<CircleCheck class="size-4 text-emerald-500" />{:else}<CircleAlert class="size-4 text-amber-400" />{/if}
          {name} {ok ? "siap" : "tidak ditemukan"}
        </span>
      {/each}
    </div>
    {#if store.tools?.ready}
      <div class="flex items-center gap-6 px-6 py-5">
        {@render row("Unduh ulang alat", "Pakai bila yt-dlp, ffmpeg, atau Deno rusak atau terhapus.")}
        <button class="btn-soft shrink-0" onclick={() => store.installTools(true)} disabled={store.tools.installing || !isTauri}>
          {#if store.tools.installing}<LoaderCircle class="size-4 animate-spin" /> Mengunduh…{:else}<RefreshCw class="size-4" /> Unduh ulang{/if}
        </button>
      </div>
    {/if}
  </section>

  <section class="card divide-y divide-line">
    <h2 class="px-6 pb-3 pt-5 text-xs font-semibold uppercase tracking-wider text-muted">Pembaruan aplikasi</h2>
    <div class="flex items-center gap-6 px-6 py-5">
      {@render row(
        store.update?.available ? `Versi ${store.update.latest} tersedia` : `TontonanKu ${__APP_VERSION__}`,
        store.update
          ? store.update.available
            ? `Versi kamu ${store.update.current}.${store.update.assetSize ? ` Ukuran unduhan ${formatBytes(store.update.assetSize)}.` : ""}`
            : "Kamu sudah memakai versi terbaru."
          : "Diperiksa dari halaman rilis GitHub, otomatis sekali sehari.",
      )}
      <div class="flex shrink-0 gap-2">
        {#if store.update?.available && store.update.installable}
          <button class="btn-primary" onclick={installUpdate} disabled={installing}>
            {#if installing}<LoaderCircle class="size-4 animate-spin" /> Memperbarui…{:else}<CircleArrowUp class="size-4" /> Perbarui sekarang{/if}
          </button>
        {:else if store.update?.available}
          <button class="btn-primary" onclick={() => api.openReleasePage().catch((e) => store.error(e))}>
            <ExternalLink class="size-4" /> Buka halaman rilis
          </button>
        {/if}
        <button class="btn-soft" onclick={checkUpdate} disabled={checking || installing || !isTauri}>
          {#if checking}<LoaderCircle class="size-4 animate-spin" /> Memeriksa…{:else}<RefreshCw class="size-4" /> Periksa{/if}
        </button>
      </div>
    </div>
    {#if installing && progress}
      <div class="px-6 py-4">
        <div class="flex justify-between text-xs text-muted">
          <span>{progress.stage}</span>
          {#if progress.total}<span class="tabular-nums">{formatBytes(progress.downloaded)} / {formatBytes(progress.total)}</span>{/if}
        </div>
        <div class="mt-2 h-1.5 overflow-hidden rounded-full bg-fg/8">
          <div class="h-full rounded-full bg-accent transition-[width] duration-300" style="width: {progress.total ? Math.min(100, (progress.downloaded / progress.total) * 100) : 100}%"></div>
        </div>
        <p class="mt-2 text-xs text-muted">Aplikasi akan tertutup sebentar lalu terbuka lagi dengan versi baru. Unduhan yang sedang berjalan akan dihentikan.</p>
      </div>
    {/if}
    {#if store.update?.available && store.update.notes}
      <details class="px-6 py-4 text-[13px]">
        <summary class="cursor-pointer text-muted">Catatan rilis</summary>
        <p class="mt-2 whitespace-pre-wrap select-text text-muted">{store.update.notes}</p>
      </details>
    {/if}
    {#if updateError}
      <div class="flex items-start gap-2 px-6 py-4 text-[13px] text-accent">
        <CircleAlert class="mt-0.5 size-4 shrink-0" />
        <p>{updateError}</p>
      </div>
    {/if}
  </section>

  <p class="text-center text-xs text-muted/70">TontonanKu {__APP_VERSION__} · Hanya untuk pemakaian pribadi. Hormati hak cipta pembuat konten.</p>
</div>
