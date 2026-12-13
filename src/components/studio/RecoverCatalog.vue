<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { ArrowRight } from 'lucide-vue-next'
import { resourceName, resourcePath, startCatalogPractice } from '@/composables/useResourceProject'
import { nuiDesignWidgets } from '@/components/nui/nuiDesignerModel'
import { flowNodes, flowEdges } from '@/components/flow/flowModel'
import { mapFeatures } from '@/components/map/mapStudioModel'
import { fixedCheckoutIssues, menuOffers, practiceIds, type MenuOffer } from '@/core/studio/menuCatalog'

const props = defineProps<{ confirmDiscard?: () => boolean | Promise<boolean> }>()
const source = computed(() => menuOffers(nuiDesignWidgets.value))
const issues = computed(() => fixedCheckoutIssues(nuiDesignWidgets.value, flowNodes.value, flowEdges.value))
const spots = computed(() => mapFeatures.value.filter((p) => p.kind === 'blip'))
const rows = ref<MenuOffer[]>([])
const target = ref('')
const place = ref('')
const issue = ref('')
const pending = ref(false)
const sample = ref(false)
watch(
  [source, resourcePath, resourceName],
  () => {
    target.value = resourceName.value.slice(0, 56) + '-catalog'
    rows.value = source.value.map((row) => ({ ...row }))
    place.value = ''
    issue.value = ''
    sample.value = false
  },
  { immediate: true }
)

function fill() {
  rows.value = practiceIds(rows.value)
  sample.value = true
}
async function begin() {
  issue.value = ''
  const offers = source.value
  const path = resourcePath.value
  pending.value = true
  try {
    if (props.confirmDiscard && !(await props.confirmDiscard())) return
    if (offers !== source.value || path !== resourcePath.value)
      throw Error('The original script changed. Review the items again.')
    startCatalogPractice(target.value, rows.value, place.value)
  } catch (e) {
    issue.value = e instanceof Error ? e.message : String(e)
  } finally {
    pending.value = false
  }
}
</script>
<template>
  <section v-if="source.length" class="recover">
    <p v-for="error in issues" :key="error" class="issue">{{ error }}</p>
    <details :open="issues.length > 0">
      <summary>Reuse menu items in a connected shop · {{ source.length }}</summary>
      <p>
        Review buttons with an item name and price. Only the choices below move to a new practice script. Your
        saved layout, code and accounts stay in the original.
      </p>
      <div class="slots">
        <label>New script name<input v-model.trim="target" maxlength="64" /></label>
        <label
          >Counter location
          <select v-model="place">
            <option value="">Practice counter in Valentine</option>
            <option v-for="p in spots" :key="p.id" :value="p.id">{{ p.label }}</option>
          </select>
        </label>
      </div>
      <fieldset v-for="(row, i) in rows" :key="row.id" :disabled="pending">
        <legend>{{ row.button }}</legend>
        <p class="issue" v-if="source[i].price === null">
          {{ row.sent ? 'The button sends $' + row.sent + '.' : 'The button has no usable price.' }}
          Enter the whole price the player should pay.
        </p>
        <div class="slots">
          <label>Product name<input v-model="row.name" /></label>
          <label
            >Inventory ID<input v-model.trim="row.item" maxlength="64" placeholder="Choose or use practice IDs"
          /></label>
          <label
            >Price ($)<input v-model.number="row.price" type="number" min="1" max="1000000" step="1"
          /></label>
          <label
            >Quantity<input v-model.number="row.quantity" type="number" min="1" max="1000" step="1"
          /></label>
        </div>
      </fieldset>
      <p v-if="sample" role="status">
        Practice IDs work in this separate bag. Check your server’s item names before switching frameworks.
      </p>
      <p v-else>
        The practice bag can use temporary item names. Choose the real inventory IDs before using a framework.
      </p>
      <div class="activity-actions">
        <button type="button" :disabled="pending || rows.every((r) => r.item)" @click="fill">
          Fill missing practice IDs
        </button>
        <button type="button" class="primary" :disabled="pending" @click="begin">
          Create practice shop <ArrowRight :size="14" />
        </button>
      </div>
      <p v-if="issue" role="alert" class="issue">{{ issue }}</p>
    </details>
  </section>
</template>
<style scoped>
.recover {
  padding: 15px;
  border: 1px solid var(--line2);
  border-radius: 10px;
  background: var(--surface);
  margin-top: 20px;
}
summary {
  font-size: 14px;
  font-weight: 600;
  cursor: pointer;
}
.slots {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(170px, 100%), 1fr));
  gap: 10px;
}
.slots label {
  display: grid;
  gap: 4px;
  min-width: 0;
}
.slots label > * {
  min-width: 0;
  width: 100%;
}
fieldset {
  min-width: 0;
  margin: 12px 0 0;
  border: 0;
  border-top: 1px solid var(--line2);
  padding: 10px 0;
}
legend {
  color: var(--text);
  padding-right: 10px;
  font-weight: 600;
}
</style>
