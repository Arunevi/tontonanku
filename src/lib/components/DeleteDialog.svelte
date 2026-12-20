<script lang="ts">
  import { api } from "../api";
  import { store } from "../store.svelte";
  import type { Video } from "../types";
  import Modal from "./Modal.svelte";

  let { video, onclose }: { video: Video; onclose: () => void } = $props();
  let deleteFiles = $state(true);
  let busy = $state(false);

  async function confirm() {
    busy = true;
    try {
      await api.deleteVideo(video.id, deleteFiles);
      store.toast({ tone: "info", title: "Video dihapus", message: video.title });
      store.bumpLibrary();
      onclose();
    } catch (e) {
      store.error(e, "Gagal menghapus video");
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Hapus video?" {onclose}>
  <p class="text-sm text-muted">
    <span class="font-medium text-fg">{video.title}</span> akan dihapus dari pustaka.
  </p>
  <label class="mt-4 flex cursor-pointer items-center gap-3 rounded-xl bg-sunken p-3 text-sm">
    <input type="checkbox" bind:checked={deleteFiles} class="size-4 accent-[var(--accent)]" />
    Hapus juga berkas video dari disk
  </label>
  <div class="mt-6 flex justify-end gap-2">
    <button class="btn-ghost" onclick={onclose}>Batal</button>
    <button class="btn-primary" onclick={confirm} disabled={busy}>Hapus</button>
  </div>
</Modal>
