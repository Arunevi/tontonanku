<script lang="ts">
  import { Clapperboard, Download, Ellipsis, Library, Rss } from "@lucide/svelte";
  import { store, type Route } from "../store.svelte";

  // Navigasi utama di HP, pengganti menu kiri. Yang jarang dibuka ada di "Lainnya" (MoreSheet).

  const collectionOpen = $derived(store.route === "gallery" && store.filter.collectionId != null);

  const tabs: { route: Route; label: string; icon: typeof Library }[] = [
    { route: "gallery", label: "Galeri", icon: Library },
    { route: "collections", label: "Koleksi", icon: Clapperboard },
    { route: "downloads", label: "Unduh", icon: Download },
    { route: "subscriptions", label: "Langganan", icon: Rss },
  ];

  /** Tab yang menyala. Isi koleksi memakai halaman galeri, tetapi dibukanya dari tab Koleksi. */
  const current = $derived.by(() => {
    if (store.moreOpen || store.route === "storage" || store.route === "settings") return "more";
    return collectionOpen ? "collections" : store.route;
  });

  /** Tab yang sedang terbuka ditekan lagi: gulir kembali ke atas. */
  function press(route: Route) {
    if (current === route && !collectionOpen) document.querySelector("main")?.scrollTo({ top: 0, behavior: "smooth" });
    store.go(route);
  }

  const badge = (route: Route) =>
    route === "downloads" ? store.activeDownloads : route === "subscriptions" ? store.subscriptionNew : 0;
</script>

{#snippet tab(id: string, label: string, Icon: typeof Library, count: number, dot: boolean, onclick: () => void)}
  {const active = $derived(current === id)}
  <button
    class="flex min-w-0 flex-1 flex-col items-center justify-center gap-1 outline-none transition-colors active:opacity-70 {active ? 'text-accent' : 'text-muted'}
      [@media(max-height:500px)]:flex-row [@media(max-height:500px)]:gap-2"
    {onclick}
    aria-current={active && id !== "more" ? "page" : undefined}
    aria-haspopup={id === "more" ? "dialog" : undefined}
    aria-expanded={id === "more" ? store.moreOpen : undefined}
  >
    <span class="relative grid h-7 w-14 place-items-center rounded-full transition-colors duration-200 {active ? 'bg-accent-soft' : ''}">
      <Icon class="size-[21px]" strokeWidth={active ? 2.3 : 2} />
      {#if count > 0}
        <span class="absolute -top-1 left-1/2 ml-1.5 grid h-4 min-w-4 place-items-center rounded-full bg-accent px-1 text-[10px] font-bold leading-none text-white tabular-nums">
          {count > 99 ? "99+" : count}
        </span>
      {:else if dot}
        <span class="absolute top-0.5 left-1/2 ml-2.5 size-2 rounded-full bg-accent ring-2 ring-surface"></span>
      {/if}
    </span>
    <span class="max-w-full truncate text-[11px] font-semibold leading-none">{label}</span>
  </button>
{/snippet}

<nav
  class="flex h-16 shrink-0 border-t border-line bg-surface px-1 [@media(max-height:500px)]:h-11"
  aria-label="Navigasi utama"
>
  {#each tabs as t (t.route)}
    {@render tab(t.route, t.label, t.icon, badge(t.route), false, () => press(t.route))}
  {/each}
  {@render tab("more", "Lainnya", Ellipsis, 0, !!store.update?.available, () => (store.moreOpen = !store.moreOpen))}
</nav>
