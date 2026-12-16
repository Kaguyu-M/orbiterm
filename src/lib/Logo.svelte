<script lang="ts">
  // Orbiterm logo: a terminal prompt on a planet with an orbit ring (see static/orbiterm-mark.svg).
  let { size = 32 }: { size?: number } = $props();
  const id = $props.id();
</script>

<svg width={size} height={size} viewBox="0 0 128 128" aria-hidden="true">
  <defs>
    <clipPath id="{id}p"><circle cx="64" cy="64" r="36" /></clipPath>
    <mask id="{id}g" maskUnits="userSpaceOnUse" x="0" y="0" width="128" height="128">
      <rect width="128" height="128" fill="#fff" />
      <path d="M-56 0A56 18 0 0 0 56 0" transform="translate(64 64) rotate(-25)" fill="none" stroke="#000" stroke-width="16" stroke-linecap="round" />
    </mask>
  </defs>
  <path d="M-56 0A56 18 0 0 1 56 0" transform="translate(64 64) rotate(-25)" fill="none" stroke="#f5a524" stroke-width="7" stroke-linecap="round" />
  <g mask="url(#{id}g)">
    <circle cx="64" cy="64" r="36" fill="#1d4ed8" />
    <circle cx="57" cy="57" r="36" fill="#3b82f6" clip-path="url(#{id}p)" />
    <g fill="none" stroke="#fff" stroke-width="6.5" stroke-linecap="round" stroke-linejoin="round">
      <path d="M47 47L57 57L47 67M62 68H75" />
    </g>
  </g>
  <path d="M-56 0A56 18 0 0 0 56 0" transform="translate(64 64) rotate(-25)" fill="none" stroke="#f5a524" stroke-width="7" stroke-linecap="round" />
</svg>
