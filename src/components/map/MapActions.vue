<script setup lang="ts">
import { computed, ref } from 'vue'
import { mapFeatures, mapStudioState, snapshotMapHistory, canEditMapField } from './mapStudioModel'
import { interaction, promptItems, activityRequest, resourceName } from '@/composables/useResourceProject'
import { latestMark } from '@/core/studio/liveTrace'
import { snap } from '@/core/studio/places'
const props = defineProps<{ id: string }>()
const point = computed(() => mapFeatures.value.find((p) => p.id === props.id))
const linked = computed(() => interaction.value?.locationId === props.id)
const triggers = computed(() => promptItems.value.filter((p) => p.locationId === props.id))
const distance = ref(1)
const range = computed(() =>
  point.value?.kind === 'blip' || point.value?.kind === 'circle' ? (point.value.radius ?? 2.5) : 0
)
const assets = computed(() => mapFeatures.value.filter((p) => p.kind === 'blip' && p.anchorId === props.id))
const canPosition = computed(
  () =>
    !!point.value &&
    point.value.kind !== 'polyzone' &&
    ['x', 'y', 'z'].every((k) => canEditMapField(point.value!, k))
)
function placeHere() {
  mapStudioState.anchorId = props.id
  mapStudioState.assetRequest++
}
function moveActivity() {
  const d = interaction.value
  if (!d || point.value?.kind !== 'blip') return
  d.locationId = props.id
  const input = promptItems.value.find((p) => p.id === d.promptId)
  if (input) input.locationId = props.id
  if (!point.value.source) point.value.radius ??= 2.5
}
function useMark() {
  const mark = latestMark.value,
    p = point.value
  if (!mark || !p || p.kind === 'polyzone' || !canPosition.value) return
  snapshotMapHistory()
  if (p.kind === 'box') {
    p.minZ += mark.z - p.z
    p.maxZ += mark.z - p.z
  }
  p.x = snap(mark.x, 0)
  p.y = snap(mark.y, 0)
  p.z = snap(mark.z, 0)
  if (p.kind === 'blip' || p.kind === 'box') {
    if (canEditMapField(p, 'heading')) p.heading = snap(mark.heading, 0)
    if (p.kind === 'blip') p.elevation = 'live'
  }
  mapStudioState.focusRequestId++
}
function event(key: 'enter' | 'exit' | 'interact', e: Event) {
  if (!point.value) return
  const next = { ...point.value.events }
  const v = (e.target as HTMLInputElement).value.trim()
  if (v) next[key] = v
  else delete next[key]
  point.value.events = Object.keys(next).length ? next : undefined
  if (point.value.kind === 'blip' && v) point.value.radius ??= 2.5
}
function focusAsset(id: string) {
  mapStudioState.selectedId = id
  mapStudioState.focusRequestId++
}
</script>
<template>
  <section v-if="point" class="place-actions" aria-label="What happens here?">
    <strong>What happens here?</strong>
    <button v-if="linked" type="button" @click="activityRequest++">
      {{ interaction?.title }} · See activity
    </button>
    <button v-else-if="interaction && point.kind === 'blip'" type="button" @click="moveActivity">
      Move {{ interaction.title }} here
    </button>
    <p v-for="input in triggers" :key="input.id">
      {{ input.mode === 'tap' ? 'Tap' : 'Hold' }} {{ input.keyHint }} · {{ input.label }}
    </p>
    <p v-if="!linked && !triggers.length && !point.events && point.kind !== 'blip'">
      {{
        point.source
          ? 'Check zone listeners in the original script.'
          : 'Zone data only. No action is connected.'
      }}
    </p>
    <label v-if="range && (triggers.length || linked || point.events)"
      >Approach preview · {{ distance }} m
      <input v-model.number="distance" type="range" min="0" :max="range * 2 + 2" step="0.1" />
      <output>{{ distance <= range ? 'Inside range' : 'Out of range' }} · limit {{ range }} m</output>
    </label>
    <template v-if="point.kind !== 'polyzone'">
      <p>
        {{
          point.source
            ? 'Position from source.'
            : point.kind === 'blip' && point.elevation === 'live'
              ? 'Height from a test player.'
              : 'Map height is approximate. Check ground level in game.'
        }}
      </p>
      <button type="button" :disabled="!latestMark || !canPosition" @click="useMark">
        Use live position {{ latestMark?.time }}
      </button>
      <small>Use scout_mark in the RedM console on a private server with Live Debug enabled.</small>
      <small v-if="latestMark"
        >{{ latestMark.x.toFixed(2) }}, {{ latestMark.y.toFixed(2) }}, {{ latestMark.z.toFixed(2) }}</small
      >
    </template>
    <template v-if="point.kind === 'blip'">
      <button v-if="!point.anchorId" type="button" @click="placeHere">Add character, sign or prop</button>
      <button
        v-for="a in assets"
        :key="a.id"
        type="button"
        @click="focusAsset(a.id)"
      >
        Linked · {{ a.kind === 'blip' && a.label }}
      </button>
      <template v-if="!point.source && point.model">
        <label>Model<input v-model.trim="point.model" maxlength="80" /></label>
        <label
          >Load within (m)<input v-model.number="point.streamDistance" type="number" min="5" max="500"
        /></label>
        <label
          >Remove<select v-model="point.cleanup">
            <option value="leave">When out of range</option>
            <option value="stop">When script stops</option>
          </select></label
        >
        <label><input v-model="point.freeze" type="checkbox" /> Keep in place</label>
        <p>Local scenery. Test the model and rotation in game.</p>
      </template>
      <button v-if="point.anchorId && !point.source" type="button" @click="point.anchorId = undefined">
        Detach from location
      </button>
    </template>
    <details v-if="point.source">
      <summary>Source ownership</summary>
      <div v-for="(field, key) in point.source.fields" :key="key">
        {{ key }} · {{ point.source.fileName }} · {{ field.raw }}
      </div>
      <p>Other fields are read-only. Edit their expressions in code.</p>
    </details>
    <template v-else>
      <label>Group<input v-model.trim="point.group" placeholder="e.g. Market" maxlength="48" /></label>
      <details>
        <summary>Custom local events</summary>
        <label v-for="key in ['enter', 'exit', 'interact'] as const" :key="key"
          >{{ key === 'enter' ? 'On entry' : key === 'exit' ? 'On exit' : 'On G press' }}
          <input
            :value="point.events?.[key]"
            :placeholder="resourceName + ':' + key"
            @change="event(key, $event)"
          />
        </label>
        <p>The event sends this location’s ID to client handlers. Add a listener in Logic.</p>
      </details>
    </template>
  </section>
</template>
<style scoped>
.place-actions {
  font-size: 12px;
  display: grid;
  gap: 8px;
  margin-block: 12px;
  border-top: 1px solid var(--line);
  padding-top: 12px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}
.place-actions label {
  display: block;
  margin-top: 6px;
  color: var(--text2);
}
.place-actions output,
.place-actions small {
  display: block;
  font-size: 12px;
  color: var(--text2);
}
.place-actions p {
  margin: 0;
  color: var(--text2);
}
.place-actions :is(input:not([type='checkbox']), select, button) {
  width: 100%;
  min-width: 0;
  min-height: 30px;
  background: var(--chip);
  color: var(--text);
  border: 1px solid var(--line2);
  padding: 5px 6px;
  border-radius: 5px;
  font: inherit;
}
.place-actions button,
.place-actions summary {
  cursor: pointer;
}
.place-actions button:disabled {
  opacity: 0.68;
  cursor: default;
}
.place-actions :focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 2px;
}
</style>
