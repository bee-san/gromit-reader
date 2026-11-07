<!-- The Aero backdrop from the design canvas: sky, sun glow, hills, bubbles. -->
<svg class="sky" viewBox="0 0 1440 960" preserveAspectRatio="xMidYMax slice" aria-hidden="true">
  <defs>
    <linearGradient id="bgSky" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#0a78c8" />
      <stop offset="0.38" stop-color="#4cbcf0" />
      <stop offset="0.7" stop-color="#b6e8fc" />
      <stop offset="1" stop-color="#ecfbff" />
    </linearGradient>
    <radialGradient id="bgSun" cx="0.86" cy="0.04" r="0.55">
      <stop offset="0" stop-color="#ffffff" stop-opacity="1" />
      <stop offset="0.18" stop-color="#ffffff" stop-opacity="0.55" />
      <stop offset="0.5" stop-color="#e6f8ff" stop-opacity="0.15" />
      <stop offset="1" stop-color="#ffffff" stop-opacity="0" />
    </radialGradient>
    <linearGradient id="bgHillA" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#c8f38c" />
      <stop offset="1" stop-color="#5fb52e" />
    </linearGradient>
    <linearGradient id="bgHillB" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#8fdc4f" />
      <stop offset="1" stop-color="#2f8a1c" />
    </linearGradient>
    <linearGradient id="bgRibbon" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0" stop-color="#ffffff" stop-opacity="0" />
      <stop offset="0.45" stop-color="#ffffff" stop-opacity="0.75" />
      <stop offset="1" stop-color="#ffffff" stop-opacity="0" />
    </linearGradient>
    <radialGradient id="bgBubble" cx="0.32" cy="0.28" r="0.75">
      <stop offset="0" stop-color="#ffffff" stop-opacity="0.95" />
      <stop offset="0.22" stop-color="#ffffff" stop-opacity="0.25" />
      <stop offset="0.7" stop-color="#d8f6ff" stop-opacity="0.08" />
      <stop offset="1" stop-color="#ffffff" stop-opacity="0.6" />
    </radialGradient>
  </defs>
  <rect width="1440" height="960" fill="url(#bgSky)" />
  <rect width="1440" height="960" fill="url(#bgSun)" />
  <path d="M-40 520 C 300 430 640 610 980 500 C 1180 436 1340 470 1480 430" fill="none" stroke="url(#bgRibbon)" stroke-width="26" opacity="0.6" />
  <path d="M-40 560 C 320 480 660 650 1000 548 C 1200 488 1350 520 1480 486" fill="none" stroke="url(#bgRibbon)" stroke-width="10" opacity="0.5" />
  <circle cx="1180" cy="250" r="54" fill="url(#bgBubble)" />
  <circle cx="1290" cy="370" r="26" fill="url(#bgBubble)" />
  <circle cx="160" cy="300" r="38" fill="url(#bgBubble)" />
  <circle cx="240" cy="420" r="16" fill="url(#bgBubble)" />
  <path d="M0 790 C 260 710 560 720 840 780 C 1080 830 1280 800 1440 750 L1440 960 L0 960 Z" fill="url(#bgHillA)" />
  <path d="M0 880 C 300 820 600 830 860 885 C 1100 935 1300 900 1440 870 L1440 960 L0 960 Z" fill="url(#bgHillB)" />
</svg>

<style>
  .sky {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    z-index: 0;
    pointer-events: none;
  }
</style>
