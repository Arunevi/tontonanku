<script lang="ts">
  import { Captions, Copy, FileText, FolderOpen, Image, LoaderCircle, Music, Trash2, Video as VideoIcon } from "@lucide/svelte";
  import { onMount } from "svelte";
  import { api, isAndroid } from "../api";
  import { copyText } from "../clipboard";
  import { formatBytes, formatDuration, qualityLabel, qualityRank, subtitleLabel } from "../format";
  import { store } from "../store.svelte";
  import type { FileInspection, Inspection, StreamInfo, Video } from "../types";
  import Modal from "./Modal.svelte";

  let { video, onclose }: { video: Video; onclose: () => void } = $props();

  let data = $state<Inspection | null>(null);
  let loading = $state(true);
  let removing = $state<string | null>(null);

  async function load() {
    loading = true;
    try {
      data = await api.inspectVideo(video.id);
    } catch (e) {
      store.error(e, "Detail berkas gagal dibaca");
    } finally {
      loading = false;
    }
  }

  onMount(load);

  const media = $derived((data?.files ?? []).slice().sort((a, b) => qualityRank(b.label) - qualityRank(a.label)));

  function kbps(bits: number | null | undefined): string {
    if (!bits) return "—";
    return bits >= 1_000_000 ? `${(bits / 1_000_000).toFixed(1).replace(".", ",")} Mbps` : `${Math.round(bits / 1000)} kbps`;
  }

  function codec(s: StreamInfo | null): string {
    if (!s?.codec) return "—";
    return s.profile ? `${s.codec} (${s.profile})` : s.codec;
  }

  function date(ms: number | null | undefined): string {
    if (!ms) return "—";
    return new Date(ms).toLocaleString("id-ID", { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });
  }

  function uploadDate(d: string | null): string {
    if (!d || d.length !== 8) return "—";
    return new Date(`${d.slice(0, 4)}-${d.slice(4, 6)}-${d.slice(6, 8)}`).toLocaleDateString("id-ID", { day: "numeric", month: "long", year: "numeric" });
  }

  async function reveal(f: FileInspection) {
    try {
      await api.revealFile(video.id, f.path);
    } catch (e) {
      store.error(e, "Tidak bisa membuka folder");
    }
  }

  async function removeFile(f: FileInspection) {
    if (!confirm(`Hapus berkas ${qualityLabel(f.label)} (${formatBytes(f.size)}) dari disk?`)) return;
    removing = f.label;
    try {
      await api.deleteVideoFile(video.id, f.label);
      store.toast({ tone: "success", title: `${qualityLabel(f.label)} dihapus` });
      await load();
    } catch (e) {
      store.error(e, "Berkas gagal dihapus");
    } finally {
      removing = null;
    }
  }

  function summary(): string {
    if (!data) return "";
    const lines = [`${video.title}`, `Sumber: ${video.sourceUrl}`, `Total di disk: ${formatBytes(data.totalSize)}`];
    for (const f of media) {
      lines.push(
        `- ${qualityLabel(f.label)}: ${formatBytes(f.size)}, ${f.video?.width ?? "?"}x${f.video?.height ?? "?"}, ${codec(f.video)} / ${codec(f.audio)}, ${kbps(f.bitrate)}`,
      );
    }
    return lines.join("\n");
  }
</script>

{#snippet field(label: string, value: string)}
  <div class="min-w-0">
    <dt class="text-[11px] text-muted">{label}</dt>
    <dd class="truncate text-[13px] font-medium tabular-nums" title={value}>{value}</dd>
  </div>
{/snippet}

<Modal title="Detail berkas" {onclose} width="max-w-2xl">
  <div class="-mt-2 max-h-[70vh] overflow-y-auto pr-1">
    <p class="line-clamp-2 text-sm font-semibold">{video.title}</p>
    <dl class="mt-3 grid grid-cols-2 gap-x-4 sm:grid-cols-3 gap-y-3 rounded-2xl bg-sunken p-4">
      {@render field("Kanal", video.channel || "—")}
      {@render field("Durasi", formatDuration(video.duration))}
      {@render field("Total di disk", data ? formatBytes(data.totalSize) : "…")}
      {@render field("Diunggah", uploadDate(video.uploadDate))}
      {@render field("Diunduh", date(video.downloadedAt))}
      {@render field("Terakhir ditonton", date(video.lastPlayedAt))}
      <div class="col-span-3 min-w-0">
        <dt class="text-[11px] text-muted">Sumber</dt>
        <dd class="truncate select-text text-[13px] font-medium" title={video.sourceUrl}>{video.sourceUrl}</dd>
      </div>
    </dl>

    {#if loading && !data}
      <div class="flex items-center justify-center gap-2 py-10 text-sm text-muted"><LoaderCircle class="size-4 animate-spin" /> Membaca berkas…</div>
    {:else if data}
      <p class="mt-5 text-xs font-semibold uppercase tracking-wider text-muted">Berkas media ({media.length})</p>
      <div class="mt-2 flex flex-col gap-3">
        {#each media as f (f.path)}
          <div class="rounded-2xl border border-line p-4">
            <div class="flex items-center gap-3">
              <div class="grid size-9 place-items-center rounded-xl bg-accent-soft text-accent">
                {#if f.label === "audio"}<Music class="size-4" />{:else}<VideoIcon class="size-4" />{/if}
              </div>
              <div class="min-w-0 flex-1">
                <p class="text-sm font-semibold">
                  {qualityLabel(f.label)}
                  {#if f.primary}<span class="ml-1 rounded-md bg-fg/5 px-1.5 py-0.5 text-[10px] font-semibold text-muted">Utama</span>{/if}
                  {#if !f.exists}<span class="ml-1 text-xs font-medium text-accent">Berkas tidak ditemukan</span>{/if}
                </p>
                <p class="truncate select-text text-[11px] text-muted" title={f.path}>{f.path}</p>
              </div>
              <span class="shrink-0 font-display text-sm font-bold tabular-nums">{formatBytes(f.size)}</span>
              {#if !isAndroid}
                <button class="icon-btn size-8" onclick={() => reveal(f)} disabled={!f.exists} aria-label="Tampilkan di folder" title="Tampilkan di folder">
                  <FolderOpen class="size-4" />
                </button>
              {/if}
              {#if media.length > 1}
                <button class="icon-btn size-8 hover:text-accent" onclick={() => removeFile(f)} disabled={removing != null} aria-label="Hapus resolusi ini" title="Hapus resolusi ini">
                  {#if removing === f.label}<LoaderCircle class="size-4 animate-spin" />{:else}<Trash2 class="size-4" />{/if}
                </button>
              {/if}
            </div>
            {#if f.exists}
              <dl class="mt-3 grid grid-cols-2 gap-x-4 sm:grid-cols-4 gap-y-2.5">
                {@render field("Resolusi", f.video?.width ? `${f.video.width}×${f.video.height}` : "—")}
                {@render field("Frame rate", f.video?.fps ? `${String(f.video.fps).replace(".", ",")} fps` : "—")}
                {@render field("Bitrate total", kbps(f.bitrate))}
                {@render field("Wadah", f.container ?? "—")}
                {@render field("Codec video", codec(f.video))}
                {@render field("Bitrate video", kbps(f.video?.bitrate))}
                {@render field("Codec audio", codec(f.audio))}
                {@render field("Bitrate audio", kbps(f.audio?.bitrate))}
                {@render field("Sample rate", f.audio?.sampleRate ? `${(f.audio.sampleRate / 1000).toString().replace(".", ",")} kHz` : "—")}
                {@render field("Kanal audio", f.audio?.channelLayout ?? (f.audio?.channels ? `${f.audio.channels} kanal` : "—"))}
                {@render field("Durasi berkas", f.duration ? formatDuration(f.duration) : "—")}
                {@render field("Diubah", date(f.modified))}
              </dl>
            {/if}
          </div>
        {/each}
      </div>
      {#if !data.probed}
        <p class="mt-2 text-xs text-amber-500">ffprobe tidak ditemukan, jadi detail codec dan bitrate tidak bisa dibaca.</p>
      {/if}

      {#if data.extras.length}
        <p class="mt-5 text-xs font-semibold uppercase tracking-wider text-muted">Berkas pendamping</p>
        <div class="mt-2 overflow-hidden rounded-2xl border border-line">
          {#each data.extras as f (f.path)}
            <div class="flex items-center gap-3 border-b border-line px-4 py-2.5 text-[13px] last:border-0">
              {#if f.kind === "thumbnail"}<Image class="size-4 text-muted" />{:else if f.kind === "subtitle"}<Captions class="size-4 text-muted" />{:else}<FileText class="size-4 text-muted" />{/if}
              <span class="w-36 shrink-0 font-medium">{f.kind === "subtitle" ? `Subtitle ${subtitleLabel(f.label)}` : f.label}</span>
              <span class="min-w-0 flex-1 truncate text-xs text-muted" title={f.path}>{f.path.split(/[\\/]/).pop()}</span>
              <span class="shrink-0 tabular-nums text-muted">{f.exists ? formatBytes(f.size) : "hilang"}</span>
              {#if !isAndroid}<button class="icon-btn size-7" onclick={() => reveal(f)} disabled={!f.exists} aria-label="Tampilkan di folder"><FolderOpen class="size-3.5" /></button>{/if}
            </div>
          {/each}
        </div>
      {/if}
    {/if}
  </div>

  <div class="mt-5 flex justify-between gap-2">
    <button class="btn-ghost text-muted" onclick={() => copyText(summary()).then((ok) => ok && store.toast({ tone: "success", title: "Detail disalin" }))} disabled={!data}>
      <Copy class="size-4" /> Salin detail
    </button>
    <button class="btn-soft" onclick={onclose}>Tutup</button>
  </div>
</Modal>
