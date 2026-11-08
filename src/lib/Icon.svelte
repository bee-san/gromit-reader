<script lang="ts" module>
  /** Stroke icons on a 24-unit grid, from the design canvas. */
  const PATHS: Record<string, string> = {
    books: "M5 4v16M9 4v16M13.5 4.5l4 15M3 20h18",
    highlighter: "M14.5 4.5l5 5L11 18H6v-5zM4 21h9",
    bars: "M5 20v-6M12 20V6M19 20v-9",
    sync: "M19.5 10A8 8 0 0 0 5.6 7.2M5 3.5v4h4M4.5 14a8 8 0 0 0 13.9 2.8M19 20.5v-4h-4",
    "book-open": "M12 6.5C10 5 7 4.5 4 5v13c3-.5 6 0 8 1.5 2-1.5 5-2 8-1.5V5c-3-.5-6 0-8 1.5zM12 6.5v13",
    search: "M10.5 17a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13zM15.5 15.5 20 20",
    "zoom-in": "M10.5 17a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13zM15.5 15.5 20 20M7.5 10.5h6M10.5 7.5v6",
    "zoom-out": "M10.5 17a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13zM15.5 15.5 20 20M7.5 10.5h6",
    monitor: "M3 4h18v12H3zM8 20h8M12 16v4",
    ereader: "M6 3h12v18H6zM10 17h4",
    flame: "M12 3c1 3.5 5 5.5 5 10a5 5 0 0 1-10 0c0-2.5 1.5-4 2.5-5 .3 1.6 1 2.6 2 3 0-3 .5-5.5.5-8z",
    calendar: "M4 6h16v14H4zM4 10h16M8 3v5M16 3v5",
    play: "M8 5.5v13l10.5-6.5z",
    plus: "M12 5v14M5 12h14",
    chevron: "m9 6 6 6-6 6",
    "chevron-left": "m15 6-6 6 6 6",
    check: "m5 12.5 4.5 4.5L19 7.5",
    x: "M6 6l12 12M18 6 6 18",
    star: "m12 3.5 2.6 5.4 5.9.8-4.3 4.1 1 5.8L12 16.9l-5.2 2.7 1-5.8-4.3-4.1 5.9-.8z",
    bolt: "M13 3 5 14h6l-1 7 8-11h-6z",
    clock: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2",
    download: "M12 4v11M7 10.5l5 5 5-5M5 20h14",
    trash: "M5 7h14M10 7V4.5h4V7M7 7l1 13h8l1-13",
    note: "M6 3.5h10.5a2 2 0 0 1 2 2v13a2 2 0 0 1-2 2H6zM6 3.5v17M9.5 8h5.5M9.5 11.5h5.5",
    bookmark: "M6.5 3.5h11v17L12 16.5l-5.5 4z",
    sparkles: "M10 3l1.6 4.4L16 9l-4.4 1.6L10 15l-1.6-4.4L4 9l4.4-1.6zM18 13l.9 2.1L21 16l-2.1.9L18 19l-.9-2.1L15 16l2.1-.9z",
    bubble: "M4 5h16v10H10l-6 4z",
    waves: "M3 9c3-3 6 3 9 0s6 3 9 0M3 15c3-3 6 3 9 0s6 3 9 0",
    cards: "M8 4h11v14H8zM5 7v13h11",
    scan: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5M9 9h6M12 9v7",
    glyphs: "M4 6h7M7.5 4v2M5 13c2.5-1 4-3.5 4.5-7M6 9c1 2.5 3 4 5 4.5M14 20l3.5-9 3.5 9M15.2 17h4.6",
    music: "M9 18V5l11-2v13M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM20 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z",
    image: "M4 5h16v14H4zM4 16l5-5 4 4 2-2 5 5M15 9.5a1.5 1.5 0 1 0 0-.01",
    pause: "M8 5v14M16 5v14",
    prev: "M6 5v14M19 5 9 12l10 7z",
    next: "M18 5v14M5 5l10 7-10 7z",
    expand: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5",
    shrink: "M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5",
    sliders: "M4 7h10M18 7h2M4 17h4M12 17h8M16 5v4M10 15v4",
    folder: "M3 6h6l2 2h10v11H3z",
    eye: "M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12zM12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z",
    link: "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1",
    volume: "M4 9.5h3.5L12 6v12l-4.5-3.5H4zM15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11",
    "volume-off": "M4 9.5h3.5L12 6v12l-4.5-3.5H4zM16 9.5l5 5M21 9.5l-5 5",
    cloud: "M7 18h10a4 4 0 0 0 .5-8 6 6 0 0 0-11.5 1.5A3.3 3.3 0 0 0 7 18z",
    page: "M7 4h10v16H7z",
    spread: "M3 5h8.5v14H3zM12.5 5H21v14h-8.5z",
    shift: "M4 8.5h14M14.5 5l3.5 3.5-3.5 3.5M20 15.5H6M9.5 12 6 15.5 9.5 19",
  };
  export type IconName = keyof typeof PATHS;
</script>

<script lang="ts">
  interface Props {
    name: string;
    size?: number;
    stroke?: string;
    width?: number;
    fill?: string;
  }
  let { name, size = 18, stroke = "currentColor", width = 2.2, fill = "none" }: Props = $props();
</script>

<svg
  viewBox="0 0 24 24"
  width={size}
  height={size}
  {fill}
  {stroke}
  stroke-width={width}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <path d={PATHS[name] ?? ""} />
</svg>
