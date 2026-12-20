<script lang="ts">
  import { untrack } from "svelte";
  import { api } from "../api";
  import { store } from "../store.svelte";
  import type { Video } from "../types";
  import Modal from "./Modal.svelte";

  let { video, onclose }: { video: Video; onclose: () => void } = $props();
  let title = $state(untrack(() => video.title));
  // Berkas impor yang dibiarkan di tempat aslinya tidak diganti nama tanpa diminta.
  let renameFiles = $state(untrack(() => !video.id.startsWith("lokal-")));
  let busy = $state(false);
  const changed = $derived(title.trim().length > 0 && title.trim() !== video.title);

  async function save() {
    if (!changed || busy) return;
    busy = true;
    try {
      const updated = await api.renameVideo(video.id, title.trim(), renameFiles);
      video.title = updated.title;
      video.filePath = updated.filePath;
      video.files = updated.files;
      video.thumbnailPath = updated.thumbnailPath;
      video.subtitles = updated.subtitles;
      if (store.player?.video.id === video.id) store.player.video.title = updated.title;
      store.toast({ tone: "success", title: "Nama diganti", message: updated.title });
      store.bumpLibrary();
      onclose();
    } catch (e) {
      store.error(e, "Nama gagal diganti");
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Ganti nama video" {onclose}>
  <form onsubmit={(e) => (e.preventDefault(), save())}>
    <!-- svelte-ignore a11y_autofocus -->
    <input class="input w-full" bind:value={title} maxlength="300" autofocus aria-label="Nama video" />
    <label class="mt-4 flex cursor-pointer items-start gap-3 rounded-xl bg-sunken p-3 text-sm">
      <input type="checkbox" bind:checked={renameFiles} class="mt-0.5 size-4 accent-[var(--accent)]" />
      <span>
        Ganti juga nama berkasnya di disk
        <span class="mt-0.5 block text-xs text-muted">Berkas video, thumbnail, dan subtitle ikut diganti. Matikan bila hanya ingin mengganti nama yang tampil di galeri.</span>
      </span>
    </label>
    <div class="mt-6 flex justify-end gap-2">
      <button type="button" class="btn-ghost" onclick={onclose}>Batal</button>
      <button type="submit" class="btn-primary" disabled={!changed || busy}>{busy ? "Menyimpan…" : "Simpan"}</button>
    </div>
  </form>
</Modal>
