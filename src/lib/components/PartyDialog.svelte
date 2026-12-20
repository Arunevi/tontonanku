<script lang="ts">
  import { Laptop, LoaderCircle, Monitor, Users, Wifi } from "@lucide/svelte";
  import { store } from "../store.svelte";
  import Modal from "./Modal.svelte";

  let { onclose }: { onclose: () => void } = $props();
  let picked = $state<string[]>([]);
  let busy = $state(false);

  function toggle(id: string) {
    picked = picked.includes(id) ? picked.filter((x) => x !== id) : [...picked, id];
  }

  async function invite() {
    busy = true;
    await store.startParty(picked);
    busy = false;
    picked = [];
  }

  function openSettings() {
    onclose();
    store.leaveWatch();
    store.route = "settings";
  }
</script>

<Modal title="Nonton bareng" {onclose}>
  {#if store.party?.role === "member"}
    <p class="text-sm">Kamu menonton bersama <span class="font-semibold">{store.party.hostName}</span>. Putar, jeda, dan geser video akan serempak.</p>
    {#if store.player?.video.remote}
      <p class="mt-2 text-xs text-muted">Video diputar langsung dari perangkat {store.party.hostName}, tidak disimpan di galerimu.</p>
    {/if}
    <div class="mt-6 flex justify-end gap-2">
      <button class="btn-ghost" onclick={onclose}>Tutup</button>
      <button class="btn-primary" onclick={() => (store.endParty(), onclose())}>Keluar dari nonton bareng</button>
    </div>
  {:else}
    {#if store.party?.role === "host"}
      <div class="rounded-xl bg-accent-soft p-3 text-sm">
        <p class="flex items-center gap-2 font-medium text-accent"><Users class="size-4" /> Nonton bareng berjalan</p>
        <p class="mt-1 text-muted">
          {store.party.members.length ? `Ikut: ${store.party.members.join(", ")}` : "Menunggu yang diundang bergabung…"}
        </p>
      </div>
    {:else}
      <p class="text-sm text-muted">Undang perangkat lain di jaringan yang sama. Video ini akan diputar serempak di sana; bila mereka belum punya videonya, diputar langsung dari perangkat ini.</p>
    {/if}

    {#if !store.lanRunning}
      <div class="mt-4 rounded-xl bg-sunken p-4 text-sm">
        <p>Fitur jaringan lokal masih mati.</p>
        <button class="btn-soft mt-3 h-9" onclick={openSettings}><Wifi class="size-4" /> Nyalakan di Pengaturan</button>
      </div>
    {:else if store.peers.length === 0}
      <div class="mt-4 flex items-start gap-3 rounded-xl bg-sunken p-4 text-sm text-muted">
        <LoaderCircle class="mt-0.5 size-4 shrink-0 animate-spin" />
        <p>Mencari perangkat… Buka TontonanKu di perangkat lain di jaringan yang sama dan nyalakan "Berbagi di jaringan lokal" di sana.</p>
      </div>
    {:else}
      <div class="mt-4 flex flex-col gap-2">
        {#each store.peers as p (p.id)}
          {const joined = $derived(store.party?.members.includes(p.name) ?? false)}
          <label class="flex cursor-pointer items-center gap-3 rounded-xl border p-3 {picked.includes(p.id) ? 'border-accent/50 bg-accent-soft' : 'border-line'}">
            <input type="checkbox" checked={picked.includes(p.id)} onchange={() => toggle(p.id)} disabled={joined} class="size-4 accent-[var(--accent)]" />
            {#if p.os === "macos"}<Laptop class="size-5 text-muted" />{:else}<Monitor class="size-5 text-muted" />{/if}
            <span class="min-w-0 flex-1 truncate text-sm font-medium">{p.name}</span>
            {#if joined}<span class="text-xs text-accent">sudah ikut</span>{/if}
          </label>
        {/each}
      </div>
    {/if}
    <div class="mt-6 flex justify-end gap-2">
      {#if store.party?.role === "host"}
        <button class="btn-ghost text-accent" onclick={() => (store.endParty(), onclose())}>Akhiri</button>
      {/if}
      <button class="btn-ghost" onclick={onclose}>Tutup</button>
      <button class="btn-primary" onclick={invite} disabled={!picked.length || busy}>
        {#if busy}<LoaderCircle class="size-4 animate-spin" />{/if} Undang
      </button>
    </div>
  {/if}
</Modal>
