<script setup lang="ts">
import { computed } from 'vue'
import { studioFields } from '@/core/studio/extensions'
const props = defineProps<{ field: 'item' | 'role' | 'ingredient' | 'model' }>()
const model = defineModel<string>()
const available = computed(() => studioFields.value.filter((s) => s.field === props.field))
</script>
<template>
  <label v-for="s in available" :key="s.ref"
    >{{ s.label }}
    <select
      :value="s.choices.some((o) => o.value === model) ? model : ''"
      @change="model = ($event.target as HTMLSelectElement).value"
    >
      <option value="" disabled>Choose from {{ s.owner }}</option>
      <option v-for="o in s.choices" :key="o.value" :value="o.value">{{ o.label }} · {{ o.value }}</option>
    </select>
  </label>
</template>
