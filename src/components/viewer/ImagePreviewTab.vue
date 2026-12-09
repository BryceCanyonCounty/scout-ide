<script setup lang="ts">
import { ref } from 'vue';
import { ZoomIn, ZoomOut, RotateCcw, Copy, Check } from 'lucide-vue-next';

const props = defineProps<{
  name: string;
  path: string;
  dataUrl: string;
}>();

const zoom = ref(100);
const dims = ref<{ w: number; h: number } | null>(null);
const copied = ref(false);

function onLoad(ev: Event) {
  const img = ev.target as HTMLImageElement;
  dims.value = { w: img.naturalWidth, h: img.naturalHeight };
}

async function copyNuiPath() {
  await navigator.clipboard.writeText(props.path.replace(/\\/g, '/'));
  copied.value = true;
  window.setTimeout(() => (copied.value = false), 1400);
}
</script>

<template>
  <div class="img-viewer">
    <div class="img-toolbar">
      <span class="mono name">{{ name }}</span>
      <span v-if="dims" class="kbd">{{ dims.w }} × {{ dims.h }} px</span>
      <div class="spacer"></div>
      <button class="tool-btn" @click="zoom = Math.max(25, zoom - 25)" title="Zoom out">
        <ZoomOut :size="14" />
      </button>
      <span class="mono zoom-lbl">{{ zoom }}%</span>
      <button class="tool-btn" @click="zoom = Math.min(400, zoom + 25)" title="Zoom in">
        <ZoomIn :size="14" />
      </button>
      <button class="tool-btn" @click="zoom = 100" title="Reset zoom">
        <RotateCcw :size="13" />
      </button>
      <button class="tool-btn" @click="copyNuiPath" title="Copy file path">
        <Check v-if="copied" :size="13" class="ok" />
        <Copy v-else :size="13" />
        <span>Path</span>
      </button>
    </div>

    <div class="img-stage">
      <img
        v-if="dataUrl"
        :src="dataUrl"
        :alt="name"
        class="preview-img"
        :style="{ transform: `scale(${zoom / 100})` }"
        @load="onLoad"
      />
      <div v-else class="empty-msg">No image data loaded.</div>
    </div>
  </div>
</template>

<style scoped>
.img-viewer {
  display: flex;
  flex-direction: column;
  height: 100%;
  background: var(--code);
}
.img-toolbar {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 12px;
  background: var(--bar);
  border-bottom: 1px solid var(--line);
}
.name { font-size: 12px; color: var(--text); }
.mono { font-family: var(--mono); }
.zoom-lbl { font-size: 11.5px; color: var(--muted); min-width: 38px; text-align: center; }
.spacer { flex: 1; }
.ok { color: var(--ok); }
.tool-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 4px 8px;
  border-radius: 6px;
  background: var(--subtle);
  border: 1px solid var(--line2);
  color: var(--text2);
  font-size: 11.5px;
  cursor: pointer;
}
.tool-btn:hover { border-color: var(--acc-border); color: var(--text); }
.img-stage {
  flex: 1;
  overflow: auto;
  display: grid;
  place-items: center;
  padding: 24px;
  background-image:
    linear-gradient(45deg, rgba(128, 128, 128, 0.12) 25%, transparent 25%),
    linear-gradient(-45deg, rgba(128, 128, 128, 0.12) 25%, transparent 25%),
    linear-gradient(45deg, transparent 75%, rgba(128, 128, 128, 0.12) 75%),
    linear-gradient(-45deg, transparent 75%, rgba(128, 128, 128, 0.12) 75%);
  background-size: 20px 20px;
  background-position: 0 0, 0 10px, 10px -10px, -10px 0;
}
.preview-img {
  max-width: 90%;
  max-height: 90%;
  image-rendering: auto;
  transition: transform 140ms var(--ease);
  box-shadow: 0 12px 40px rgba(0, 0, 0, 0.45);
}
.empty-msg { color: var(--muted); font-size: 12.5px; }
</style>
