<script setup lang="ts">
import { ref, watch } from 'vue';
import { Trash2 } from 'lucide-vue-next';
import { backend, friendlyError, type SessionSummary } from '@/composables/useBackend';
import { historyTime } from '@/core/workspace/history';

const props = defineProps<{ root: string | null; showSessions?: boolean }>();
const emit = defineEmits<{ changed: [] }>();
const enabled = ref<boolean | null>(null);
const confirming = ref(false);
const busy = ref(false);
const sessions = ref<SessionSummary[]>([]);
const note = ref('');
let generation = 0;

async function update(action?: 'toggle' | 'clear') {
  const id = ++generation;
  const root = props.root;
  busy.value = true;
  confirming.value = false;
  note.value = '';
  sessions.value = [];
  try {
    const removed = action === 'clear' ? await backend.clearLocalHistory(root) : null;
    const active = await backend.chatHistoryEnabled(root, action === 'toggle' ? !enabled.value : undefined);
    const rows = active && props.showSessions ? await backend.listEpisodicSessions(root) : [];
    if (id !== generation || root !== props.root) return;
    enabled.value = active;
    sessions.value = rows;
    if (removed !== null) note.value = `Cleared ${removed} saved ${removed === 1 ? 'turn' : 'turns'}. Older project files were left in place.`;
    if (action) emit('changed');
  } catch (e) {
    if (id === generation) {
      enabled.value = null;
      note.value = friendlyError(e);
    }
  } finally {
    if (id === generation) busy.value = false;
  }
}

watch(() => props.root, () => {
  enabled.value = null;
  void update();
}, { immediate: true });
</script>

<template>
  <div class="history-controls" :aria-busy="busy">
    <label>
      Save and recall model chats on this device
      <input type="checkbox" :checked="enabled === true" :disabled="busy || enabled === null" @change="update('toggle')" />
    </label>
    <p>Applies to all models and modes for {{ root || 'chats without a folder' }}. Turning this off hides saved chats, including older sessions in project files.</p>
    <ul v-if="sessions.length">
      <li v-for="s in sessions" :key="s.id">
        <strong>{{ s.preview }}</strong>
        <span>{{ historyTime(s.updated_at) }} · {{ s.turns }} {{ s.turns === 1 ? 'turn' : 'turns' }}</span>
      </li>
    </ul>
    <div v-if="confirming" class="confirm">
      <strong>Remove all saved turns for {{ root || 'chats without a folder' }} from this device?</strong>
      <p>Open chats, notes, files and checkpoints will stay intact.</p>
      <div class="actions">
        <button type="button" @click="confirming = false">Keep</button>
        <button type="button" class="danger" @click="update('clear')">Remove local turns</button>
      </div>
    </div>
    <button v-else type="button" class="clear" :disabled="busy" @click="confirming = true">
      <Trash2 :size="14" />Clear local history
    </button>
    <p v-if="note" role="status">{{ note }}</p>
    <button v-if="enabled === null && !busy" type="button" @click="update()">Try again</button>
  </div>
</template>

<style scoped>
.history-controls { display:grid; gap:10px; color:var(--text); font:400 13px/1.5 var(--sans); overflow-wrap:anywhere; }
label, button, .actions { display:flex; align-items:center; gap:8px; }
label { justify-content:space-between; font-weight:550; cursor:pointer; }
input {
  appearance:none;
  flex:none;
  margin:0;
  background:var(--line2);
  width:36px;
  height:21px;
  padding:3px;
  border-radius:12px;
  cursor:pointer;
}
input::before { content:''; display:block; width:15px; height:15px; border-radius:50%; background:var(--text); }
input:checked { background:var(--acc); }
input:checked::before { transform:translateX(15px); background:var(--on-acc); }
button:focus-visible, input:focus-visible { outline:2px solid var(--accent-ink); outline-offset:2px; }
p, li span { font-size:12px; color:var(--text3); margin:0; user-select:text; }
ul { margin:0; padding:0; overflow:auto; max-height:220px; }
li { display:grid; gap:3px; border-top:1px solid var(--line); padding:10px 0; }
li strong { font-weight:550; }
button { justify-self:start; color:var(--text); background:var(--chip); cursor:pointer; border:0; border-radius:8px; padding:9px 12px; font:550 12px var(--sans); }
button:enabled:hover { box-shadow:0 0 0 1px var(--line2); }
button:disabled, input:disabled { opacity:.55; cursor:default; }
.clear, .danger { color:var(--err); }
.clear { background:none; padding-inline:5px; }
.clear:enabled:hover, .danger { background:var(--err-bg); }
.confirm { border-top:1px solid var(--line); padding-top:14px; display:grid; gap:8px; }
.actions { justify-content:flex-end; flex-wrap:wrap; }
</style>
