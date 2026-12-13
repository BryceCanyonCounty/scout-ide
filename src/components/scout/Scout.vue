<script setup lang="ts">
import { computed } from 'vue';

export type ScoutMood = 'idle' | 'fetching' | 'copied' | 'lost';

const props = withDefaults(
  defineProps<{
    size?: number;
    mood?: ScoutMood;
    lookX?: number;
    lookY?: number;
  }>(),
  {
    size: 30,
    mood: 'idle',
    lookX: 0,
    lookY: 0,
  }
);

const leftEyeCx = computed(() => 18.5 + props.lookX * 1.6);
const rightEyeCx = computed(() => 26.5 + props.lookX * 1.6);
const eyeCy = computed(() => {
  if (props.mood === 'lost') return 20.5;
  if (props.mood === 'copied') return 18;
  return 19 + props.lookY * 1.4;
});
</script>

<template>
  <svg
    class="scout"
    :class="[`scout--${mood}`]"
    :width="size"
    :height="size"
    viewBox="0 0 48 48"
    fill="none"
    role="img"
    aria-label="Scout, RedLookup mascot"
  >
    <!-- Warm cream outer badge ring + charcoal stroke -->
    <circle cx="24" cy="24" r="21" fill="#F4EDE1" stroke="#6E6B6B" stroke-width="4" />
    <!-- Saloon coral red inner face + dark outline -->
    <circle cx="24" cy="24" r="14.5" fill="#E04F4F" stroke="#111111" stroke-width="1.8" />
    <!-- Asymmetric expressive dot eyes -->
    <g class="scout-eyes">
      <circle class="scout-eye" :cx="leftEyeCx" :cy="eyeCy" r="3.2" fill="#111111" />
      <circle class="scout-eye" :cx="rightEyeCx" :cy="eyeCy" r="3.2" fill="#111111" />
    </g>
    <!-- Sweat drop when Scout spots an error / lost the trail -->
    <path
      v-if="mood === 'lost'"
      class="scout-sweat"
      d="M34.2 12.2 C34.2 12.2 37.2 16.4 37.2 18.2 C37.2 19.9 35.85 21.2 34.2 21.2 C32.55 21.2 31.2 19.9 31.2 18.2 C31.2 16.4 34.2 12.2 34.2 12.2 Z"
      fill="#7CC4FA"
      stroke="#1A0E0A"
      stroke-width="1.2"
    />
  </svg>
</template>

<style scoped>
.scout {
  display: inline-block;
  flex-shrink: 0;
  overflow: visible;
}

.scout-eye {
  transition: cx 260ms var(--spring), cy 260ms var(--spring);
  transform-box: fill-box;
  transform-origin: center;
  animation: rl-blink 5.5s infinite;
}

.scout--fetching {
  animation: rl-bob 1.6s ease-in-out infinite;
}

.scout--copied {
  animation: rl-pop 380ms var(--spring);
}

.scout-sweat {
  animation: rl-sweat 1.8s ease-in-out infinite;
}

@keyframes rl-blink {
  0%, 92%, 100% { transform: scaleY(1); }
  95% { transform: scaleY(0.12); }
}

@keyframes rl-bob {
  0%, 100% { transform: translateY(0px); }
  50% { transform: translateY(-3px); }
}

@keyframes rl-pop {
  0% { transform: scale(1); }
  45% { transform: scale(1.18); }
  100% { transform: scale(1); }
}

@keyframes rl-sweat {
  0%, 100% { transform: translateY(0px); opacity: 0.95; }
  50% { transform: translateY(2px); opacity: 0.7; }
}
</style>
