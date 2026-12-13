<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type { Observation, Registration, RunScope, TestAction } from '@/core/studio/simulation'
import {
  entry,
  followEvent,
  inputValues,
  outputs,
  outputTypes,
  readCases,
  removeCase,
  saveCase,
  validateAction,
  type OutputType,
  type SavedCase,
} from '@/core/studio/casebook'
import ActionValues from './ActionValues.vue'

const props = defineProps<{ scope: RunScope }>()
const emit = defineEmits<{ run: [test: TestAction] }>()
const selected = ref(0)
const title = ref('')
const input = ref(entry())
const expected = ref<OutputType | ''>('')
const name = ref('')
const count = ref(1)
const checkValues = ref(false)
const values = ref(entry())
const saved = ref<SavedCase[]>([])
const chosen = ref('')
const error = ref('')
const status = ref('')
const missing = ref<Registration>()
const calls = computed(() => outputs(props.scope))
const items = computed(() => props.scope.registrations || [])
const action = computed(() => (selected.value === -1 ? missing.value : items.value[selected.value]))
const menu = computed(() => action.value?.kind === 'nui')

function attempt(fn: () => void) {
  status.value = error.value = ''
  try {
    fn()
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Could not read tests on this device.'
  }
}

function configure(check?: TestAction['step']['expect'][number]) {
  expected.value = (check?.kind as OutputType) || ''
  name.value = check?.name || ''
  count.value = check?.count ?? 1
  checkValues.value = !!check?.args
  values.value = entry(check?.args)
}

function choose(test?: TestAction) {
  missing.value = undefined
  if (test) {
    selected.value = items.value.findIndex(
      (a) => a.kind === test.step.kind && a.side === test.side && a.name === test.step.name
    )
    if (selected.value === -1) missing.value = { side: test.side, kind: test.step.kind, name: test.step.name }
  }
  title.value = test?.title || ''
  chosen.value = saved.value.find((t) => t.title === title.value)?.title || ''
  input.value = entry(test?.step.args, menu.value)
  configure(test?.step.expect[0])
}

watch(
  () => props.scope,
  (scope) => {
    saved.value = []
    attempt(() => {
      saved.value = readCases(localStorage, scope.root)
    })
    selected.value = 0
    choose(scope.test)
  },
  { immediate: true }
)

function build(): TestAction {
  const a = action.value
  if (!a) throw Error('Choose a registered action.')
  const args = inputValues(input.value, menu.value)
  const test: TestAction = { side: a.side, step: { kind: a.kind, name: a.name, args, expect: [] } }
  if (expected.value) {
    const effect = expected.value
    const target = effect === 'print' ? '' : effect === 'reply' && menu.value ? a.name : name.value.trim()
    test.step.expect.push({
      kind: effect,
      name: target,
      count: count.value,
      args: checkValues.value ? inputValues(values.value) : undefined,
    })
  }
  if (title.value.trim()) test.title = title.value.trim()
  validateAction(test)
  return test
}

function save() {
  attempt(() => {
    const item = { ...build(), title: title.value.trim() }
    saved.value = saveCase(localStorage, props.scope.root, item)
    chosen.value = item.title
    status.value = 'Saved on this device for ' + props.scope.resource + '.'
  })
}

function remove() {
  attempt(() => {
    saved.value = removeCase(localStorage, props.scope.root, chosen.value)
    chosen.value = ''
    status.value = 'Removed from this device. You can save the open details again.'
  })
}

function useCall(call: Observation) {
  attempt(() => {
    configure({ ...call, count: 1 })
    status.value = 'Check the values below before saving this as the expected result.'
  })
}
</script>

<template>
  <section class="action-tests" aria-label="Test an action">
    <div v-if="saved.length" class="line">
      <label
        >Saved tests
        <select v-model="chosen" @change="choose(saved.find((t) => t.title === chosen))">
          <option disabled value="">Load a test</option>
          <option v-for="item in saved" :key="item.title" :value="item.title">{{ item.title }}</option>
        </select>
      </label>
      <button type="button" :disabled="!chosen" @click="remove">Remove saved test</button>
    </div>

    <div v-if="scope.test && calls.length" class="observations">
      <p>What the handler did</p>
      <div v-for="(call, i) in calls.slice(0, 32)" :key="i" class="line">
        <code>{{ call.kind }} {{ call.name }} {{ JSON.stringify(call.args).slice(0, 500) }}</code>
        <button type="button" @click="useCall(call)">Use as check</button>
        <button
          v-if="call.kind === 'server' || call.kind === 'client'"
          type="button"
          @click="attempt(() => emit('run', followEvent(call)))"
        >
          Follow on {{ call.kind }}
        </button>
      </div>
      <small v-if="calls.length > 32">First 32 calls shown. Expand the full trace above for more.</small>
    </div>
    <form v-if="action" @submit.prevent="attempt(() => emit('run', build()))">
      <div class="line">
        <label
          >Registered action
          <select v-model="selected" @change="choose()">
            <option v-if="missing" :value="-1">
              {{ missing.side }} · {{ missing.kind }} {{ missing.name }} · missing
            </option>
            <option v-for="(a, i) in items" :key="i" :value="i">
              {{ a.side }} · {{ a.kind }} {{ a.name }}
            </option>
          </select>
        </label>
        <button type="submit" class="primary-action">{{ expected ? 'Run check' : 'Try action' }}</button>
      </div>
      <p v-if="missing">
        This registration is missing. Running the test can confirm whether the handler exists.
      </p>

      <ActionValues
        :key="selected"
        v-model="input"
        label="Send"
        :menu="menu"
        :command="action.kind === 'command'"
      />

      <div class="line">
        <label
          >Expected result
          <select v-model="expected" @change="configure(expected ? { kind: expected } : undefined)">
            <option value="">Just show what happened</option>
            <option v-for="(label, key) in outputTypes" :key="key" :value="key">{{ label }}</option>
          </select>
        </label>
        <template v-if="expected">
          <label v-if="expected !== 'print' && (expected !== 'reply' || !menu)"
            >Name
            <input
              v-model="name"
              aria-label="Expected name"
              :placeholder="expected === 'state' ? 'Shop.sold' : 'bakery:buy'"
            />
          </label>
          <label>Times <input v-model.number="count" type="number" min="0" max="500" /></label>
          <label><input v-model="checkValues" type="checkbox" /> Check values</label>
        </template>
      </div>
      <template v-if="expected">
        <template v-if="checkValues">
          <ActionValues v-model="values" label="Expect" />
          <small
            >Values must be in order. Objects check the fields you list. Messages to a player start with the
            player ID, usually 1.</small
          >
        </template>
        <div class="line">
          <label>Test name <input v-model="title" maxlength="80" placeholder="Bread costs $5" /></label>
          <button type="button" @click="save">Save test</button>
        </div>
        <small>Saved only on this device. Use sample values and leave out private details.</small>
      </template>
    </form>
    <p v-if="error" role="alert">{{ error }}</p>
    <p v-if="status" role="status">{{ status }}</p>
  </section>
</template>

<style scoped>
.action-tests:empty {
  display: none;
}
.action-tests {
  display: grid;
  gap: 8px;
  margin: 6px 0;
}
form {
  display: grid;
  gap: 6px;
  min-width: 0;
}
:deep(.line) {
  display: flex;
  gap: 6px;
  align-items: center;
  flex-wrap: wrap;
  min-width: 0;
}
:deep(button),
:deep(input),
:deep(select) {
  max-width: 100%;
  font: inherit;
  color: inherit;
  background: var(--code);
  border: 1px solid var(--line);
  border-radius: 5px;
  padding: 4px 7px;
}
:deep(button:not(:disabled)) {
  cursor: pointer;
}
:deep(button:hover),
button.primary-action {
  border-color: var(--accent);
}
:deep(button:disabled) {
  opacity: 0.6;
}
:deep([role='alert']) {
  color: var(--warn);
}
code {
  flex: 1 1 240px;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
p {
  margin: 0;
}
label {
  min-width: 0;
}
small {
  color: var(--muted);
  font-size: 12px;
}
.observations {
  border-left: 2px solid var(--accent);
  padding-left: 8px;
}
input[type='number'] {
  width: 5em;
}
</style>
