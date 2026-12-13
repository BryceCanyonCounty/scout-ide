<script setup lang="ts">
import {
  activityNarrative,
  activityPath,
  stageResults,
  stageSource,
  type ActivitySide,
} from '@/core/studio/activityPath'
import { computed, ref, watch } from 'vue'
import {
  ArrowRight,
  MapPin,
  Workflow,
  PanelTop,
  Database,
  Keyboard,
  ClipboardCheck,
  ArrowUpRight,
} from 'lucide-vue-next'
import {
  activityInput,
  interaction as design,
  framework,
  activeProduct,
  compiledActivity as files,
  assembledFiles,
  updatePromptControl,
  RDR3_CONTROLS,
  type ResourcePartId,
} from '@/composables/useResourceProject'
import { flowStudioState } from '@/components/flow/flowModel'
import { mapFeatures, mapStudioState } from '@/components/map/mapStudioModel'
import { recipes, resolveInteraction, isMenu } from '@/core/studio/interaction'
import { studioAdapters } from '@/core/studio/extensions'
import type { Framework } from '@/core/studio/interaction'
import ExtensionChoices from './ExtensionChoices.vue'
import ProductCatalog from './ProductCatalog.vue'
import ActivityMenu from './ActivityMenu.vue'
import ActivityTraceViewer from './ActivityTraceViewer.vue'
import PlayTests from './PlayTests.vue'
import GuidedPurchase from './GuidedPurchase.vue'
import { usePlayTests } from '@/composables/usePlayTests'
import './activity.css'

const props = defineProps<{
  part: ResourcePartId
  developer: boolean
  root?: string | null
  diskRevision?: number
}>()
const emit = defineEmits<{
  navigate: [part: ResourcePartId]
  ask: [source: 'play' | 'live']
  save: []
  stage: [target: { line: number; side: ActivitySide }]
  jump: [target: { filePath: string; line: number }]
}>()
const account = computed({
  get: () => design.value?.adapter || framework.value,
  set: (v: string) => {
    if (!design.value) return
    if (studioAdapters.value.some((a) => a.ref === v)) {
      framework.value = 'standalone'
      design.value.adapter = v
    } else if (['standalone', 'vorp', 'feather', 'rsg', 'bcc'].includes(v)) {
      delete design.value.adapter
      framework.value = v as Framework
      if (v === 'standalone' || v === 'feather') design.value.role = ''
    }
  },
})
const resolved = computed(() => (activityInput.value ? resolveInteraction(activityInput.value) : null))
const location = computed(() => resolved.value?.location)
const prompt = computed(() => resolved.value?.prompt)
const places = computed(() => mapFeatures.value.filter((p) => p.kind === 'blip'))
const title = computed(() => recipes.find((r) => r.id === design.value?.recipe)?.label)
const { latest, selectedCase, playRequest, testing, runTests } = usePlayTests()
const testPanel = ref<HTMLElement>()
function tryIt() {
  testPanel.value?.focus({ preventScroll: true })
  testPanel.value?.scrollIntoView({ block: 'start' })
  void runTests([selectedCase.value])
}
watch(playRequest, tryIt, { flush: 'post' })
const evidence = computed(() => latest.value.find((r) => r.id === selectedCase.value))
const observed = computed(() =>
  stageResults(evidence.value, assembledFiles.value.res, files.value?.revision ?? '')
)
function openStage(stage: string) {
  const target = stageSource(stage, assembledFiles.value)
  if (target) emit('stage', target)
}
function point(id: string) {
  mapStudioState.selectedId = id
  mapStudioState.focusRequestId++
  emit('navigate', 'map')
}
function link(event: Event) {
  const id = (event.target as HTMLSelectElement).value
  if (design.value) design.value.locationId = id
  if (prompt.value) prompt.value.locationId = id
}
const narrative = computed(() =>
  design.value
    ? activityNarrative(design.value, framework.value, activeProduct.value, resolved.value?.destination?.label)
    : ''
)
const full = computed(() => props.part === 'overview')
const guide = computed(() =>
  full.value && !props.developer && design.value?.recipe === 'shop' && framework.value !== 'feather'
)
const menu = computed(() => design.value && isMenu(design.value.recipe))
const route = computed(() => design.value && activityPath(design.value, framework.value, activeProduct.value))
const localOnly = computed(() => ['zone', 'dialogue'].includes(design.value?.recipe ?? ''))
const missingOffers = computed(
  () =>
    design.value?.recipe === 'shop' &&
    framework.value === 'feather' &&
    (!design.value.shopId || design.value.products.some((p) => !p.offerId))
)
</script>

<template>
  <div v-if="design && files" :key="part" class="activity-studio">
    <article>
      <header class="section-heading">
        <div>
          <small class="eyeline">{{ title }} · {{ developer ? 'Developer' : 'Guided' }}</small>
          <h2>
            {{
              full
                ? design.title
                : part === 'logic'
                  ? 'What happens'
                  : part === 'database'
                    ? 'Saved records'
                    : part === 'interface'
                      ? 'Player menu'
                      : 'Player interaction'
            }}
          </h2>
        </div>
        <button v-if="!guide" class="primary" type="button" :disabled="testing" @click="tryIt">
          {{ testing ? 'Testing…' : design.recipe === 'shop' ? 'Try a purchase' : 'Try this activity' }}
          <ArrowUpRight :size="14" />
        </button>
      </header>
      <p class="intro">{{ narrative }}</p>
      <GuidedPurchase v-if="guide" @save="emit('save')" @details="testPanel?.focus()" />
      <nav class="activity-actions" aria-label="Connected activity">
        <button v-if="location" type="button" @click="point(location.id)">
          <MapPin :size="14" />{{ location.label }}
        </button>
        <ArrowRight v-if="prompt" :size="14" />
        <button v-if="prompt" type="button" @click="emit('navigate', 'prompts')">
          <Keyboard :size="14" />{{ prompt.mode === 'hold' ? 'Hold' : 'Tap' }} {{ prompt.keyHint }}
        </button>
        <button v-if="menu" type="button" @click="emit('navigate', 'interface')">
          <PanelTop :size="14" />Menu
        </button>
        <button type="button" @click="emit('navigate', 'logic')"><Workflow :size="14" />Logic</button>
        <button
          v-if="!['zone', 'dialogue'].includes(design.recipe)"
          type="button"
          @click="emit('navigate', 'database')"
        >
          <Database :size="14" />Records
        </button>
      </nav>
      <p v-for="issue in assembledFiles.errors" :key="issue" class="issue" role="alert">{{ issue }}</p>
      <div class="activity-columns">
        <div>
          <section v-if="full">
            <h3>Activity settings</h3>
            <div class="fields">
              <label>Display name<input v-model="design.title" maxlength="96" /></label>
              <label v-if="!localOnly"
                >Player accounts
                <select v-model="account">
                  <option
                    v-if="design.adapter && !studioAdapters.some((a) => a.ref === design?.adapter)"
                    :value="design.adapter"
                    disabled
                  >
                    Wallet unavailable
                  </option>
                  <option v-for="a in studioAdapters" :key="a.ref" :value="a.ref">
                    {{ a.label }} · {{ a.owner }}
                  </option>
                  <option value="standalone">Standalone</option>
                  <option value="vorp">VORP</option>
                  <option value="rsg">RSG</option>
                  <option value="bcc">BCC + VORP</option>
                  <option value="feather">Feather Shops</option>
                </select>
              </label>
              <label v-if="!localOnly && framework === 'standalone' && !design.adapter"
                >Starting credits<input v-model.number="design.startingCash" type="number" min="0"
              /></label>
              <label v-else-if="framework === 'feather' && design.recipe === 'shop'"
                >Feather shop ID<input v-model.trim="design.shopId"
              /></label>
              <label v-else-if="!['zone', 'dialogue'].includes(design.recipe)"
                >Required job<input v-model.trim="design.role" placeholder="Everyone"
              /></label>
              <ExtensionChoices
                v-if="!localOnly && framework !== 'feather' && (framework !== 'standalone' || design.adapter)"
                v-model="design.role"
                field="role"
              />
              <label v-if="design.recipe === 'rental'"
                >Minutes<input v-model.number="design.minutes" type="number" min="1" max="1440"
              /></label>
              <template v-if="design.recipe === 'craft'">
                <ExtensionChoices v-model="design.ingredient" field="ingredient" />
                <label>Ingredient<input v-model.trim="design.ingredient" /></label>
                <label>Units needed<input v-model.number="design.units" type="number" min="1" /></label>
              </template>
            </div>
            <p v-if="localOnly">This activity runs on the player’s client and does not use an account.</p>
            <p v-else-if="design.adapter">
              Requires the selected wallet resource and its account exports. Local tests simulate the API.
              Confirm a real purchase on a private server.
            </p>
            <p v-else-if="framework === 'standalone'">
              Uses this resource’s own saved wallet and bag. Your server economy stays separate.
            </p>
            <p v-if="missingOffers" class="issue" role="status">
              Checkout is blocked. Add a Feather shop ID and an offer ID for each product.
            </p>
            <p v-else-if="framework === 'feather' && design.recipe === 'shop'">
              Link matching Feather Shops offers. Checkout stops if the quote or inventory ID differs.
            </p>
            <p v-if="design.recipe === 'craft'">
              {{
                framework === 'standalone' && !design.adapter
                  ? 'New practice players start with enough ingredients for three batches.'
                  : 'Players need the ingredient in their bag. Check the inventory item names on your server.'
              }}
            </p>
            <label v-if="design.recipe === 'zone'"
              >Welcome message<textarea v-model="design.message" maxlength="220" />
            </label>
          </section>
          <ProductCatalog
            :root="root"
            :disk-revision="diskRevision"
            @jump="emit('jump', $event)"
            v-if="(full || part === 'interface') && design.recipe !== 'zone'"
            :developer="developer"
          />
          <section v-if="full || part === 'prompts'">
            <h3>Where players interact</h3>
            <div class="fields">
              <label
                >Location<select :value="design.locationId" @change="link">
                  <option v-for="p in places" :key="p.id" :value="p.id">{{ p.label }}</option>
                </select></label
              >
              <label v-if="design.recipe === 'delivery'"
                >Drop-off<select v-model="design.destinationId">
                  <option v-for="p in places" :key="p.id" :value="p.id">{{ p.label }}</option>
                </select></label
              >
              <template v-if="location">
                <label
                  >Distance (m)<input
                    v-model.number="location.radius"
                    type="number"
                    :disabled="!!location.source"
                    min=".1"
                    max="500"
                    step=".1"
                /></label>
                <label v-for="field in ['x', 'y', 'z'] as const" :key="field"
                  >{{ field.toUpperCase()
                  }}<input
                    v-model.number="location[field]"
                    :disabled="!!location.source"
                    type="number"
                    step=".01"
                /></label>
              </template>
            </div>
            <p v-if="location?.source">
              Linked to {{ location.source.fileName }}. Use Map to see which fields are editable.
            </p>
            <p v-else>Check ground height in game before opening to players.</p>
            <button v-if="location" type="button" @click="point(location.id)">
              Move on map <MapPin :size="14" />
            </button>
          </section>
          <section v-if="part === 'prompts' && prompt">
            <h3>What players see</h3>
            <label>On-screen text<input v-model="prompt.label" maxlength="80" /></label>
            <div class="fields">
              <label
                >Control<select
                  :value="prompt.controlHash"
                  @change="updatePromptControl(prompt, ($event.target as HTMLSelectElement).value)"
                >
                  <option v-for="k in RDR3_CONTROLS" :key="k.hash" :value="k.hash">
                    {{ k.key }} {{ developer ? k.name : '' }}
                  </option>
                </select></label
              >
              <label
                >Press type<select v-model="prompt.mode">
                  <option value="tap">Tap</option>
                  <option value="hold">Hold</option>
                </select></label
              >
              <label v-if="prompt.mode === 'hold'"
                >Hold time (ms)<input v-model.number="prompt.holdMs" type="number" min="100" step="50"
              /></label>
            </div>
            <p>
              {{ prompt.mode === 'tap' ? 'Tap' : 'Hold' }} {{ prompt.keyHint }} near {{ location?.label }} to
              {{ menu ? 'open the menu' : 'pick up or deliver a parcel' }}.
            </p>
          </section>
          <section v-if="part === 'interface' && menu">
            <h3>Appearance</h3>
            <div class="fields">
              <label
                >Anchor<select v-model="design.appearance.anchor">
                  <option>left</option>
                  <option>center</option>
                  <option>right</option>
                </select></label
              >
              <label
                >Width (px)<input v-model.number="design.appearance.width" type="number" min="240" max="960"
              /></label>
              <label
                >Screen margin (%)<input v-model.number="design.appearance.safe" type="number" min="0" max="20"
              /></label>
              <label>Price color<input v-model="design.appearance.accent" type="color" /></label>
              <label
                >Menu controls<select v-model="design.appearance.lang">
                  <option value="en">English</option>
                  <option value="es">Español</option>
                  <option value="fr">Français</option>
                </select></label
              >
              <label
                >Button verb<input v-model="design.appearance.button" placeholder="Automatic" maxlength="32"
              /></label>
              <label v-if="developer">Callback name<input v-model="design.callback" /></label>
            </div>
          </section>
          <section v-if="part === 'logic' && route">
            <h3>{{ design.recipe === 'shop' ? 'Purchase path' : 'Activity steps' }}</h3>
            <p>
              {{
                evidence
                  ? 'Recorded steps show what happened in this local test. Other steps have no observation.'
                  : 'Run a test to see which steps executed.'
              }}
            </p>
            <ol class="activity-path">
              <li
                v-for="s in route.steps"
                :key="s.stage"
                class="activity-step"
                :class="{ observed: observed.has(s.stage) }"
              >
                <button
                  v-if="s.link !== 'logic'"
                  type="button"
                  class="stage-link"
                  @click="emit('navigate', s.link)"
                >
                  <small>{{ s.side }}</small
                  ><span>{{ s.label }}</span
                  ><ArrowUpRight :size="13" />
                </button>
                <div v-else class="stage-link">
                  <small>{{ s.side }}</small
                  ><span>{{ s.label }}</span>
                </div>
                <span v-if="observed.has(s.stage)" class="stage-code">
                  Recorded ·
                  {{
                    s.stage === 'submit' || s.stage === 'answer'
                      ? activeProduct?.label
                      : observed.get(s.stage)?.join(', ')
                  }}
                </span>
                <button
                  v-if="developer && stageSource(s.stage, assembledFiles)"
                  type="button"
                  class="stage-code"
                  :aria-label="
                    'View source for ' +
                    s.label +
                    ' · ' +
                    stageSource(s.stage, assembledFiles)?.side +
                    ' · line ' +
                    stageSource(s.stage, assembledFiles)?.line
                  "
                  @click="openStage(s.stage)"
                >
                  {{ stageSource(s.stage, assembledFiles)?.side }} · line
                  {{ stageSource(s.stage, assembledFiles)?.line }}
                </button>
              </li>
            </ol>
            <h4>What happens on failure</h4>
            <p>{{ route.failure }}</p>
          </section>
          <section v-if="part === 'database' || (full && !['zone', 'dialogue'].includes(design.recipe))">
            <h3>
              {{
                design.recipe === 'shop' ? 'Remember purchases' : localOnly ? 'Saved records' : 'Save progress'
              }}
            </h3>
            <p v-if="['zone', 'dialogue'].includes(design.recipe)">
              This activity does not store player records.
            </p>
            <p v-else-if="framework === 'feather'">
              Feather Shops owns order storage. Verify its installed schema on the test server.
            </p>
            <template v-else>
              <label
                >Receipt storage<select v-model="design.receipt">
                  <option value="local">Local server journal</option>
                  <option value="sql">Journal and SQL</option>
                </select></label
              >
              <p>
                Orders and progress are kept in this resource’s server storage across restarts. Keep the
                resource name when updating.
              </p>
              <template v-if="design.receipt === 'sql'">
                <label
                  >Database library<select v-model="flowStudioState.dbDriver">
                    <option value="oxmysql">oxmysql</option>
                    <option value="feather-mysql">Feather MySQL</option>
                    <option value="feathersql">FeatherSQL (legacy, unverified)</option>
                  </select></label
                >
                <p class="issue">
                  SQL generated · installation unverified. Review install.sql and apply it before starting this
                  resource.
                </p>
                <details>
                  <summary>Migration and rollback</summary>
                  <pre>{{ files.sql }}</pre>
                </details>
              </template>
              <p v-if="activeProduct">
                Example · {{ activeProduct.label }} × {{ activeProduct.quantity }} · ${{ activeProduct.price }}
                · order pending
              </p>
            </template>
          </section>
        </div>
        <div>
          <ActivityMenu v-if="menu && (part === 'interface' || full)" />
          <div ref="testPanel" tabindex="-1" class="test-panel">
            <PlayTests :developer="developer" @ask="emit('ask', 'play')" />
          </div>
          <ActivityTraceViewer @ask="emit('ask', 'live')" @jump="emit('jump', $event)" />
          <section
            v-if="
              !['zone', 'dialogue'].includes(design.recipe) &&
              framework !== 'feather' &&
              (full || part === 'logic' || part === 'prompts')
            "
          >
            <h3>Opening hours</h3>
            <div class="fields">
              <label
                >Opens (UTC)<input v-model.number="design.hours.open" type="number" min="0" max="23"
              /></label>
              <label
                >Closes (UTC)<input v-model.number="design.hours.close" type="number" min="0" max="23"
              /></label>
            </div>
            <p>Use the same hour for both to stay open all day.</p>
          </section>
          <section>
            <h3>Before you enable it</h3>
            <p>
              {{
                files.dependencies.length
                  ? 'Requires ' + files.dependencies.join(', ')
                  : 'No external framework required.'
              }}
              Test the player action on a private server after saving.
            </p>
            <p v-if="developer">
              <code>Revision {{ files.revision }}</code>
            </p>
            <button type="button" @click="emit('save')"><ClipboardCheck :size="14" />Review changes</button>
          </section>
        </div>
      </div>
    </article>
  </div>
</template>
