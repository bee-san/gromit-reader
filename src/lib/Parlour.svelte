<!-- Teatime's backdrop: a terraced-house parlour wall. Striped floral
     wallpaper, a lamp's glow, a dado rail and wood panelling down to the
     skirting board. Anchored to the bottom, as Sky's hills are. -->
<svg class="parlour" viewBox="0 0 1440 960" preserveAspectRatio="xMidYMax slice" aria-hidden="true">
  <defs>
    <pattern id="ttWall" width="120" height="150" patternUnits="userSpaceOnUse">
      <rect width="120" height="150" fill="#d7a356" />
      <rect x="60" width="60" height="150" fill="#cb9447" />
      <rect x="57" width="3" height="150" fill="#e9c47e" opacity="0.7" />
      <rect x="117" width="3" height="150" fill="#e9c47e" opacity="0.7" />
      <path d="M90 0 C 78 25 102 50 90 75 C 78 100 102 125 90 150" fill="none" stroke="#7d8a3e" stroke-width="2" opacity="0.6" />
      <g fill="#7d8a3e" opacity="0.7">
        <ellipse cx="81" cy="20" rx="6" ry="2.6" transform="rotate(-35 81 20)" />
        <ellipse cx="99" cy="62" rx="6" ry="2.6" transform="rotate(35 99 62)" />
        <ellipse cx="81" cy="95" rx="6" ry="2.6" transform="rotate(-35 81 95)" />
        <ellipse cx="99" cy="137" rx="6" ry="2.6" transform="rotate(35 99 137)" />
      </g>
      <g transform="translate(90 40)">
        <g fill="#f8e8c0">
          {#each [0, 60, 120, 180, 240, 300] as angle (angle)}
            <ellipse cy="-6" rx="3.4" ry="6" transform="rotate({angle})" />
          {/each}
        </g>
        <circle r="3.6" fill="#b4472f" />
      </g>
      <g transform="translate(90 115) scale(0.7)">
        <g fill="#f8e8c0">
          {#each [0, 60, 120, 180, 240, 300] as angle (angle)}
            <ellipse cy="-6" rx="3.4" ry="6" transform="rotate({angle})" />
          {/each}
        </g>
        <circle r="3.6" fill="#b4472f" />
      </g>
      <g fill="#e9c47e" opacity="0.85">
        <circle cx="30" cy="20" r="2.2" />
        <circle cx="30" cy="95" r="2.2" />
        <circle cx="25" cy="57" r="1.5" /><circle cx="35" cy="57" r="1.5" /><circle cx="30" cy="52" r="1.5" /><circle cx="30" cy="62" r="1.5" />
        <circle cx="25" cy="132" r="1.5" /><circle cx="35" cy="132" r="1.5" /><circle cx="30" cy="127" r="1.5" /><circle cx="30" cy="137" r="1.5" />
      </g>
    </pattern>
    <radialGradient id="ttLamp" cx="0.1" cy="0" r="0.9">
      <stop offset="0" stop-color="#ffebc0" stop-opacity="0.55" />
      <stop offset="0.6" stop-color="#ffebc0" stop-opacity="0" />
    </radialGradient>
    <radialGradient id="ttVignette" cx="0.5" cy="0.4" r="0.85">
      <stop offset="0.55" stop-color="#3b1f0a" stop-opacity="0" />
      <stop offset="1" stop-color="#3b1f0a" stop-opacity="0.32" />
    </radialGradient>
    <filter id="ttGrain" x="0" y="0" width="100%" height="100%">
      <feTurbulence type="fractalNoise" baseFrequency="0.85" numOctaves="2" stitchTiles="stitch" />
      <feColorMatrix type="saturate" values="0" />
    </filter>
  </defs>
  <rect width="1440" height="960" fill="url(#ttWall)" />
  <rect width="1440" height="960" fill="url(#ttLamp)" />
  <!-- Dado rail, panelling and skirting board -->
  <rect y="772" width="1440" height="18" fill="#7a4a26" />
  <rect y="772" width="1440" height="4" fill="#a87444" />
  <rect y="790" width="1440" height="170" fill="#8a5632" />
  <rect y="790" width="1440" height="6" fill="#000000" opacity="0.18" />
  <g fill="#7c4b2a" stroke="#5e3519" stroke-width="3">
    {#each [24, 264, 504, 744, 984, 1224] as x (x)}
      <rect {x} y="812" width="192" height="100" rx="6" />
    {/each}
  </g>
  <rect y="922" width="1440" height="38" fill="#5a3519" />
  <rect y="922" width="1440" height="5" fill="#7a4a26" />
  <rect width="1440" height="960" fill="url(#ttVignette)" />
  <rect class="grain" width="1440" height="960" filter="url(#ttGrain)" />
</svg>

<style>
  .parlour {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    z-index: 0;
    pointer-events: none;
  }
  .grain {
    opacity: 0.08;
    mix-blend-mode: multiply;
  }
</style>
