<script>
  import {
    Cable,
    Castle,
    CloudMoon,
    Coffee,
    Droplet,
    Flame,
    Flower2,
    Leaf,
    Monitor,
    Moon,
    MoonStar,
    Mountain,
    Orbit,
    Palette,
    Snowflake,
    Sparkles,
    Sun,
    Sunrise,
    Waves,
    Wind,
    Zap,
  } from '@lucide/svelte';
  import { THEMES } from '$lib/themes/themeStore.svelte.js';

  let { theme } = $props();

  // Icon name from the registry to Lucide component
  const ICONS = {
    monitor: Monitor,
    sun: Sun,
    moon: Moon,
    coffee: Coffee,
    droplet: Droplet,
    'moon-star': MoonStar,
    'cloud-moon': CloudMoon,
    sparkles: Sparkles,
    castle: Castle,
    flame: Flame,
    sunrise: Sunrise,
    palette: Palette,
    zap: Zap,
    orbit: Orbit,
    mountain: Mountain,
    waves: Waves,
    wind: Wind,
    snowflake: Snowflake,
    cable: Cable,
    leaf: Leaf,
    flower: Flower2,
  };

  let info = $derived(THEMES[theme]);
  let Icon = $derived(ICONS[info?.icon] ?? Palette);
</script>

<Icon size={18} style={info?.color ? `color: ${info.color}` : undefined} />
