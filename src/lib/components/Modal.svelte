<script lang="ts">
  import type { Snippet } from "svelte";
  import { fade, scale } from "svelte/transition";

  let { title, onclose, children, width = "max-w-md" }: { title: string; onclose: () => void; children: Snippet; width?: string } =
    $props();

  /** Pindahkan dialog ke <body> supaya selalu di tengah layar, apa pun induknya. */
  function portal(node: HTMLElement) {
    document.body.appendChild(node);
    return { destroy: () => node.remove() };
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      onclose();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="fixed inset-0 z-[90] grid place-items-center p-6" role="presentation" use:portal>
  <button class="absolute inset-0 bg-black/60 backdrop-blur-sm" transition:fade={{ duration: 180 }} onclick={onclose} aria-label="Tutup"></button>
  <div
    class="relative w-full {width} rounded-3xl border border-line bg-elevated p-6 shadow-card"
    transition:scale={{ start: 0.96, duration: 220 }}
    role="dialog"
    aria-modal="true"
    aria-label={title}
  >
    <h2 class="font-display text-lg font-semibold">{title}</h2>
    <div class="mt-4">{@render children()}</div>
  </div>
</div>
