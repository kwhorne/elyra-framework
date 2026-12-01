<!-- The few icons the components need, inline: no icon font, no dependency. -->
<script>
  let { name, size = 14 } = $props();
</script>

<svg
  class="elyra-icon"
  width={size}
  height={size}
  viewBox="0 0 16 16"
  fill="none"
  stroke="currentColor"
  stroke-width="1.75"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"
>
  {#if name === "pin"}
    <path d="M5.5 2.5h5M6.5 2.5v4L4.5 9h7l-2-2.5v-4M8 9v4.5" />
  {:else if name === "chevron-down"}
    <path d="M4 6l4 4 4-4" />
  {:else if name === "chevron-left"}
    <path d="M10 4L6 8l4 4" />
  {:else if name === "chevron-right"}
    <path d="M6 4l4 4-4 4" />
  {:else if name === "clock"}
    <circle cx="8" cy="8.5" r="5.5" /><path d="M8 5.5v3l2 1.5M3 2.5L1.75 3.75M13 2.5l1.25 1.25" />
  {:else if name === "eye"}
    <path d="M1.5 8s2.5-4.5 6.5-4.5S14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z" /><circle cx="8" cy="8" r="2" />
  {:else if name === "bell"}
    <path d="M4 11.5V7.25a4 4 0 018 0v4.25l1 1H3l1-1z" /><path d="M6.75 14a1.4 1.4 0 002.5 0" />
  {:else if name === "calendar"}
    <rect x="2.5" y="3.5" width="11" height="10" rx="1.5" /><path d="M2.5 6.75h11M5.5 2v3M10.5 2v3" />
  {:else if name === "check"}
    <path d="M3.5 8.5l3 3 6-7" />
  {:else if name === "close"}
    <path d="M4 4l8 8M12 4l-8 8" />
  {:else if name === "minus"}
    <path d="M4 8h8" />
  {:else if name === "filter"}
    <path d="M2.5 3.5h11l-4.25 5v4l-2.5 1.25V8.5z" />
  {:else if name === "search"}
    <circle cx="7" cy="7" r="4.25" /><path d="M10.25 10.25L13 13" />
  {/if}
</svg>

<style>
  .elyra-icon { flex: none; display: inline-block; vertical-align: middle; }
</style>
