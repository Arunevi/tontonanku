<script lang="ts">
  import { Laptop, LoaderCircle, Monitor, Send, Wifi } from "@lucide/svelte";
  import { api } from "../api";
  import { formatBytes } from "../format";
  import { store } from "../store.svelte";
  import type { Video } from "../types";
  import Modal from "./Modal.svelte";

  let { video, onclose }: { video: Video; onclose: () => void } = $props();
  let sending = $state<string | null>(null);
  let sent = $state<string[]>([]);
  const size = $derived(video.files?.length ? video.files.reduce((s, f) => s + f.filesize, 0) : video.filesize);

  async function send(peerId: string, name: string) {
    sending = peerId;
    try {
      await api.lanShare(peerId, video.id);
      sent = [...sent, peerId];
      store.toast({ tone: "success", title: `Ditawarkan ke ${name}`, message: "Video dikirim begitu mereka menerima. Biarkan TontonanKu tetap terbuka." }, 6000);
    } catch (e) {
      store.error(e, "Gagal mengirim");
    } finally {
      sending = null;
    }
  }

  function openSettings() {
    onclose();
    store.leaveWatch();
    store.route = "settings";
  }
</script>

<Modal title="Kirim ke perangkat lain" {onclose}>
  <p class="text-sm text-muted">
    <span class="font-medium text-fg">{video.title}</span> · {formatBytes(size, 0)}
  </p>
  {#if !store.lanRunning}
    <div class="mt-4 rounded-xl bg-sunken p-4 text-sm">
      <p>Fitur jaringan lokal masih mati.</p>
      <button class="btn-soft mt-3 h-9" onclick={openSettings}><Wifi class="size-4" /> Nyalakan di Pengaturan</button>
    </div>
  {:else if store.peers.length === 0}
    <div class="mt-4 flex items-start gap-3 rounded-xl bg-sunken p-4 text-sm text-muted">
      <LoaderCircle class="mt-0.5 size-4 shrink-0 animate-spin" />
      <p>Mencari perangkat… Buka TontonanKu di perangkat lain yang tersambung ke Wi-Fi atau jaringan yang sama, lalu nyalakan "Berbagi di jaringan lokal" di sana.</p>
    </div>
  {:else}
    <div class="mt-4 flex flex-col gap-2">
      {#each store.peers as p (p.id)}
        <div class="flex items-center gap-3 rounded-xl border border-line p-3">
          {#if p.os === "macos"}<Laptop class="size-5 text-muted" />{:else}<Monitor class="size-5 text-muted" />{/if}
          <div class="min-w-0 flex-1">
            <p class="truncate text-sm font-medium">{p.name}</p>
            <p class="text-xs text-muted">{p.ip}</p>
          </div>
          <button class="btn-primary h-9" onclick={() => send(p.id, p.name)} disabled={sending !== null || sent.includes(p.id)}>
            {#if sending === p.id}<LoaderCircle class="size-4 animate-spin" />{:else}<Send class="size-4" />{/if}
            {sent.includes(p.id) ? "Ditawarkan" : "Kirim"}
          </button>
        </div>
      {/each}
    </div>
  {/if}
  <div class="mt-6 flex justify-end">
    <button class="btn-ghost" onclick={onclose}>Tutup</button>
  </div>
</Modal>
