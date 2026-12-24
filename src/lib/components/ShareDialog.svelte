<script lang="ts">
  import { Laptop, LoaderCircle, Monitor, Send, Smartphone } from "@lucide/svelte";
  import { api } from "../api";
  import { formatBytes } from "../format";
  import { store, type ShareTarget } from "../store.svelte";
  import type { Video } from "../types";
  import Modal from "./Modal.svelte";
  import PeerSearch from "./PeerSearch.svelte";

  let { target, onclose }: { target: ShareTarget; onclose: () => void } = $props();
  let sending = $state<string | null>(null);
  let sent = $state<string[]>([]);

  const sizeOf = (v: Video) => (v.files?.length ? v.files.reduce((s, f) => s + f.filesize, 0) : v.filesize);
  const videos = $derived(target.videos);
  const size = $derived(videos.reduce((s, v) => s + sizeOf(v), 0));
  const many = $derived(!!target.collection || videos.length > 1);
  const heading = $derived(
    target.collection ? `Koleksi ${target.collection.name}` : videos.length === 1 ? videos[0].title : `${videos.length} video`,
  );

  async function send(peerId: string, name: string) {
    sending = peerId;
    try {
      const res = await api.lanShare(
        peerId,
        target.collection ? [] : videos.map((v) => v.id),
        target.collection?.id ?? null,
      );
      sent = [...sent, peerId];
      const skipped = res.skipped ? ` ${res.skipped} video dilewati karena berkasnya tidak ada.` : "";
      store.toast(
        {
          tone: "success",
          title: `Ditawarkan ke ${name}`,
          message: `${res.count > 1 ? `${res.count} video dikirim` : "Video dikirim"} begitu mereka menerima. Biarkan TontonanKu tetap terbuka.${skipped}`,
        },
        6000,
      );
    } catch (e) {
      store.error(e, "Gagal mengirim");
    } finally {
      sending = null;
    }
  }
</script>

<Modal title="Kirim ke perangkat lain" {onclose}>
  <p class="text-sm text-muted">
    <span class="font-medium text-fg">{heading}</span>
    {#if target.collection}· {videos.length} video{/if} · {formatBytes(size, 0)}
  </p>
  {#if many && !target.collection && videos.length <= 6}
    <ul class="mt-2 flex flex-col gap-0.5 text-xs text-muted">
      {#each videos as v (v.id)}<li class="truncate">· {v.title}</li>{/each}
    </ul>
  {/if}
  {#if store.peers.length === 0}
    <div class="mt-4 rounded-xl bg-sunken p-4"><PeerSearch /></div>
  {:else}
    <div class="mt-4 flex flex-col gap-2">
      {#each store.peers as p (p.id)}
        {const old = $derived(many && (p.shareVersion ?? 1) < 2)}
        <div class="flex items-center gap-3 rounded-xl border border-line p-3">
          {#if p.os === "android"}<Smartphone class="size-5 text-muted" />{:else if p.os === "macos"}<Laptop class="size-5 text-muted" />{:else}<Monitor class="size-5 text-muted" />{/if}
          <div class="min-w-0 flex-1">
            <p class="truncate text-sm font-medium">{p.name}</p>
            <p class="text-xs text-muted">{old ? "Perlu TontonanKu versi baru untuk menerima banyak video" : p.ip}</p>
          </div>
          <button class="btn-primary h-9" onclick={() => send(p.id, p.name)} disabled={old || sending !== null || sent.includes(p.id)}>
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
