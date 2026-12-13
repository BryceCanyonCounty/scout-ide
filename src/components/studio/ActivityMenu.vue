<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { RefreshCcw, Monitor, Smartphone } from 'lucide-vue-next'
import { compiledActivity, interaction, framework, selectedProductId } from '@/composables/useResourceProject'
import { usePlayTests } from '@/composables/usePlayTests'
import { isTauriRuntime } from '@/composables/useBackend'
import { convertFileSrc, invoke } from '@tauri-apps/api/core'
const menu = ref<HTMLIFrameElement | null>(null)
const narrow = ref(false)
const canSimulate = computed(
  () => isTauriRuntime() && framework.value !== 'feather' && interaction.value?.recipe === 'shop'
)
const mode = ref(canSimulate.value ? 'simulation' : 'sample')
watch([canSimulate, () => interaction.value?.id], ([enabled]) => {
  mode.value = enabled ? 'simulation' : 'sample'
})
const replies = ['sample', 'empty', 'loading', 'sold', 'low', 'full', 'recovery', 'timeout', 'storage']
const { runTests, testing, latest, selectedCase, problem } = usePlayTests()
const source = computed(() => compiledActivity.value?.html || '')
const hint = ref('')
const desktop = isTauriRuntime()
const menuUrl = ref('')
let session = 0
let port: MessagePort | undefined
const initialized = new WeakSet<HTMLIFrameElement>()
function disconnect() {
  port?.close()
  port = undefined
  session++
}
// A language or style edit replaces the document. Retire the old frame before
// any preview updates or pending simulation results can reach its replacement.
watch(source, () => {
  disconnect()
  menuUrl.value = ''
})
// A srcdoc would inherit the desktop editor's CSP and block the menu script.
if (desktop) {
  watch(source, async (html, _, onCleanup) => {
    let current = true
    onCleanup(() => { current = false })
    try {
      const path = await invoke<string>('set_studio_menu_cmd', { html })
      if (current) menuUrl.value = convertFileSrc('', 'scout-preview').replace(/\/?$/, '/') + path
    } catch {
      if (current) {
        menuUrl.value = ''
        hint.value = 'Could not load the player menu. Reopen Studio to retry.'
      }
    }
  }, { immediate: true })
}
function loaded(event: Event) {
  const frame = menu.value
  if (!frame?.contentWindow || event.target !== frame) return
  disconnect()
  // Never reconnect a frame that navigated away from its generated document.
  if (initialized.has(frame)) return
  initialized.add(frame)
  const channel = new MessageChannel()
  port = channel.port1
  port.onmessage = fromMenu
  // A sandbox without allow-same-origin has an opaque origin. Transfer only
  // the endpoint here. All menu data travels over the document's own port.
  frame.contentWindow.postMessage('scout-connect', '*', [channel.port2])
  open()
}
function send(data: unknown) {
  port?.postMessage(JSON.parse(JSON.stringify(data)))
}
function open() {
  session++
  const d = interaction.value
  if (!d) return
  hint.value = ''
  const products =
    mode.value === 'empty'
      ? []
      : mode.value === 'sold'
        ? d.products.map((p) => ({ ...p, stock: 0 }))
        : d.products
  send({ action: 'open', products, title: d.title, waiting: mode.value === 'loading' })
}
watch([mode, () => compiledActivity.value?.revision], open)
async function fromMenu(e: MessageEvent) {
  const d = interaction.value
  if (!port || !d || e.target !== port || e.data?.type !== 'scout-menu') return
  if (e.data.name === 'close') {
    session++
    hint.value = 'Closed. Choose Reopen to try another item.'
    return
  }
  if (e.data.name !== d.callback) return
  const p = d.products.find((v) => v.id === e.data.body?.productId)
  if (!p) return
  if (mode.value === 'simulation' && testing.value) {
    hint.value = 'Another simulation is running. Try this product once it finishes.'
    send({ action: 'result', result: { ok: false, code: 'busy', productId: p.id } })
    return
  }
  selectedProductId.value = p.id
  if (mode.value === 'simulation') {
    const attempt = ++session
    const rev = compiledActivity.value?.revision
    hint.value = 'Checking the menu, Lua callback and server reply…'
    selectedCase.value = 'exact'
    await runTests(['exact'])
    if (session !== attempt || rev !== compiledActivity.value?.revision || mode.value !== 'simulation') return
    const r = latest.value.find((s) => s.id === 'exact')
    const reply = r?.result.evidence?.observations.find(
      (o) => o.kind === 'client' && o.name.endsWith(':result')
    )?.args[1]
    hint.value = r?.passed
      ? 'Observed one simulated purchase with exact cash.'
      : r?.summary || problem.value || 'Simulation unavailable. Check the design.'
    send({
      action: 'result',
      result: (r?.passed && reply) || { ok: false, code: 'unavailable', message: hint.value },
    })
  } else {
    const ok = mode.value === 'sample'
    hint.value = 'Sample reply only. No Lua or server ran.'
    send({
      action: 'result',
      result: { ok, code: ok ? 'complete' : mode.value, productId: p.id, price: p.price, message: p.answer },
    })
  }
}
onBeforeUnmount(disconnect)
</script>
<template>
  <section v-if="interaction" class="menu-preview">
    <div class="section-heading">
      <h3>Player view</h3>
      <span class="scope">{{ mode === 'simulation' ? 'Local simulation' : 'Sample only' }}</span>
    </div>
    <div class="activity-actions">
      <button type="button" :aria-pressed="!narrow" @click="narrow = false"><Monitor :size="14" /> Fill</button>
      <button type="button" :aria-pressed="narrow" @click="narrow = true">
        <Smartphone :size="14" /> Narrow
      </button>
      <button type="button" @click="open"><RefreshCcw :size="14" /> Reopen</button>
      <select v-model="mode" aria-label="Preview result">
        <option v-if="canSimulate" value="simulation">Simulate exact cash</option>
        <option v-for="r in replies" :key="r" :value="r">Sample · {{ r === 'sample' ? 'success' : r }}</option>
      </select>
    </div>
    <iframe
      v-if="!desktop || menuUrl"
      :key="desktop ? menuUrl : source"
      ref="menu"
      title="Generated player menu"
      :class="{ narrow }"
      :src="desktop ? menuUrl : undefined"
      :srcdoc="desktop ? undefined : source"
      sandbox="allow-scripts"
      @load="loaded"
    />
    <p aria-live="polite">{{ hint || 'Try a button. Use Tab, arrows and Escape to check navigation.' }}</p>
  </section>
</template>
<style scoped>
iframe {
  display: block;
  width: 100%;
  height: clamp(340px, 48vh, 580px);
  margin: 12px auto 0;
  border-radius: 8px;
  border: 1px solid var(--line);
  background: repeating-linear-gradient(
    135deg,
    var(--subtle),
    var(--subtle) 8px,
    var(--chip) 8px,
    var(--chip) 16px
  );
}
iframe.narrow {
  max-width: 320px;
}
</style>
