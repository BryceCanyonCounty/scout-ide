<script setup lang="ts">
import InventoryPicker from './InventoryPicker.vue'
import ExtensionChoices from './ExtensionChoices.vue'
import { computed, ref } from 'vue'
import { Plus, Copy, Trash2, ArrowUp, ArrowDown } from 'lucide-vue-next'
import { newProduct, uuid, type Product } from '@/core/studio/interaction'
import {
  interaction,
  activeProduct as product,
  framework,
  selectedProductId,
} from '@/composables/useResourceProject'
defineProps<{ developer: boolean; root?: string | null; diskRevision?: number }>()
const emit = defineEmits<{ jump: [target: { filePath: string; line: number }] }>()
const removing = ref('')
const products = computed(() => interaction.value?.products ?? [])
function add(copy?: Product) {
  const recipe = interaction.value?.recipe
  const p = copy
    ? { ...copy, id: uuid(), label: copy.label + ' copy' }
    : recipe === 'dialogue'
      ? { ...newProduct('New question', 'question', 0), answer: '' }
      : recipe === 'rental'
        ? newProduct('New horse', 'a_c_horse_morgan_bay', 10)
        : newProduct('New item', 'item', recipe === 'craft' ? 0 : 1)
  products.value.push(p)
  selectedProductId.value = p.id
}
function move(offset: number) {
  const index = products.value.findIndex((p) => p.id === product.value?.id)
  if (index < 0 || index + offset < 0 || index + offset >= products.value.length) return
  products.value.splice(index + offset, 0, ...products.value.splice(index, 1))
}
function remove() {
  if (!interaction.value || !product.value) return
  interaction.value.products = products.value.filter((p) => p.id !== product.value?.id)
  selectedProductId.value = products.value[0]?.id ?? ''
  removing.value = ''
}
</script>
<template>
  <section v-if="interaction" class="catalog">
    <div class="section-heading">
      <h3>
        {{
          interaction.recipe === 'dialogue'
            ? 'Questions'
            : interaction.recipe === 'delivery'
              ? 'Reward'
              : 'Catalog'
        }}
      </h3>
      <button
        v-if="interaction.recipe !== 'delivery'"
        type="button"
        :disabled="products.length >= 100"
        @click="add()"
      >
        <Plus :size="14" /> Add choice
      </button>
    </div>
    <div v-if="interaction.recipe !== 'delivery'" class="products">
      <button
        v-for="p in products"
        :key="p.id"
        type="button"
        :aria-pressed="product?.id === p.id"
        @click="selectedProductId = p.id"
      >
        <span
          >{{ p.label || 'Unnamed' }}<small v-if="developer">{{ p.item }}</small></span
        >
        <span v-if="p.price && interaction.recipe !== 'dialogue'">${{ p.price }}</span>
      </button>
    </div>
    <div v-if="product">
      <InventoryPicker
        v-if="root && ['shop', 'craft'].includes(interaction.recipe)"
        :root="root"
        :disk-revision="diskRevision"
        @jump="emit('jump', $event)"
      />
      <div class="fields">
        <label
          >{{ interaction.recipe === 'dialogue' ? 'Question' : 'Player sees'
          }}<input v-model="product.label" maxlength="90"
        /></label>
        <ExtensionChoices
          v-if="!['dialogue', 'delivery'].includes(interaction.recipe)"
          v-model="product.item"
          :field="interaction.recipe === 'rental' ? 'model' : 'item'"
        />
        <label v-if="!['dialogue', 'delivery'].includes(interaction.recipe)"
          >{{ interaction.recipe === 'rental' ? 'Horse model' : 'Inventory item'
          }}<input v-model.trim="product.item" maxlength="64" spellcheck="false"
        /></label>
        <label v-if="interaction.recipe === 'dialogue'"
          >Answer<textarea v-model="product.answer" maxlength="350" />
        </label>
        <label v-if="interaction.recipe !== 'dialogue'"
          >{{ interaction.recipe === 'delivery' ? 'Payout ($)' : 'Total price ($)'
          }}<input v-model.number="product.price" type="number" min="0" step="1"
        /></label>
        <label v-if="['shop', 'craft'].includes(interaction.recipe)"
          >Items per order<input v-model.number="product.quantity" type="number" min="1" max="1000"
        /></label>
        <template v-if="interaction.recipe === 'shop' && framework !== 'feather'">
          <label class="check"
            ><input
              type="checkbox"
              :checked="product.stock != null"
              @change="product.stock = product.stock == null ? 20 : null"
            />
            Limit sales</label
          >
          <label v-if="product.stock != null"
            >Total orders in stock<input v-model.number="product.stock" type="number" min="0"
          /></label>
        </template>
        <label v-if="interaction.recipe === 'shop' && framework === 'feather'"
          >Feather offer ID<input v-model.trim="product.offerId"
        /></label>
      </div>
      <p v-if="developer">
        <code>{{ product.id }}</code> · Stable product ID
      </p>
      <div v-if="interaction.recipe !== 'delivery'" class="activity-actions">
        <button type="button" :disabled="products.length >= 100" @click="add(product)">
          <Copy :size="13" /> Duplicate
        </button>
        <button type="button" :disabled="product.id === products[0]?.id" aria-label="Move up" @click="move(-1)">
          <ArrowUp :size="14" />
        </button>
        <button
          type="button"
          :disabled="product.id === products.at(-1)?.id"
          aria-label="Move down"
          @click="move(1)"
        >
          <ArrowDown :size="14" />
        </button>
        <button v-if="removing !== product.id" type="button" @click="removing = product.id">
          <Trash2 :size="14" /> Remove
        </button>
        <template v-else
          ><button type="button" @click="remove">Confirm removal</button
          ><button type="button" @click="removing = ''">Cancel</button></template
        >
      </div>
    </div>
    <p v-else>Add a choice to give the menu a working button.</p>
  </section>
</template>
<style scoped>
.products {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(136px, 100%), 1fr));
  gap: 6px;
  margin-bottom: 14px;
}
.products button {
  justify-content: space-between;
  text-align: left;
  overflow-wrap: anywhere;
  white-space: normal;
}
.products small {
  display: block;
  font-family: var(--mono);
  font-size: 11px;
  color: var(--muted);
}
</style>
