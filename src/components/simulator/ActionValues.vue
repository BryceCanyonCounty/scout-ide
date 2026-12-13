<script setup lang="ts">
import { ref } from 'vue'
import { fieldValues, readValues, toFields, type ValueEntry } from '@/core/studio/casebook'

const input = defineModel<ValueEntry>({ required: true })
const props = defineProps<{ label: string; menu?: boolean; command?: boolean }>()
const error = ref('')

function toggle() {
  try {
    const draft = input.value
    if (draft.raw) {
      const args = readValues(draft.text)
      if (
        props.menu &&
        (args.length > 1 || (args.length && (typeof args[0] !== 'object' || Array.isArray(args[0]))))
      ) {
        throw Error('Use one object for a menu, such as [{"id":"bread"}].')
      }
      if (props.command && args.some((v) => typeof v !== 'string')) throw Error('Commands use text arguments.')
      draft.fields = toFields(args, props.menu)
    } else {
      draft.text = JSON.stringify(fieldValues(draft.fields, props.menu))
    }
    draft.raw = !draft.raw
    error.value = ''
  } catch (err) {
    error.value = String((err as Error).message)
  }
}
</script>

<template>
  <fieldset>
    <legend>{{ label }}</legend>
    <div v-if="input.raw" class="line">
      <input v-model="input.text" :aria-label="label + ' JSON'" placeholder="[&quot;bread&quot;, 1]" spellcheck="false" />
    </div>
    <template v-else>
      <div v-for="(field, i) in input.fields" :key="i" class="line">
        <input
          v-if="menu"
          v-model="field.key"
          :aria-label="label + ' field ' + (i + 1)"
          placeholder="Field name"
        />
        <span v-else>{{ i + 1 }}</span>
        <select
          v-if="!command"
          v-model="field.type"
          :aria-label="label + ' type ' + (i + 1)"
          @change="field.value = field.type === 'boolean' ? 'true' : field.type === 'object' ? '{}' : ''"
        >
          <option value="text">Text</option>
          <option value="number">Number</option>
          <option value="boolean">True or false</option>
          <option value="object">JSON</option>
        </select>
        <select v-if="field.type === 'boolean'" v-model="field.value" :aria-label="label + ' value ' + (i + 1)">
          <option value="true">True</option>
          <option value="false">False</option>
        </select>
        <input v-else v-model="field.value" :aria-label="label + ' value ' + (i + 1)" placeholder="Value" />
        <button
          type="button"
          :aria-label="'Remove ' + label + ' value ' + (i + 1)"
          @click="input.fields.splice(i, 1)"
        >
          Remove
        </button>
      </div>
      <button type="button" @click="input.fields.push({ type: 'text', key: '', value: '' })">
        {{ menu ? 'Add menu field' : 'Add value' }}
      </button>
    </template>
    <button
      type="button"
      :aria-label="(input.raw ? 'Use fields for ' : 'Use JSON for ') + label"
      @click="toggle"
    >
      {{ input.raw ? 'Use fields' : 'Use JSON' }}
    </button>
    <span v-if="error" role="alert">{{ error }}</span>
  </fieldset>
</template>

<style scoped>
fieldset {
  border: none;
  padding: 0;
  margin: 0;
  min-inline-size: 0;
}
legend {
  color: var(--muted);
  padding: 0 0 2px;
}
button + button {
  margin-left: 6px;
}
input {
  flex: 1;
  min-width: 6rem;
}
</style>
