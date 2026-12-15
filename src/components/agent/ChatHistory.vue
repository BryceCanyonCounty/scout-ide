<script setup lang="ts">
import { nextTick, onMounted, ref, watch } from 'vue';
import { Pencil, Trash2, X, Search, MessageSquare, Settings, FileClock } from 'lucide-vue-next';
import { friendlyError, isTauriRuntime, type CheckpointSummary, type SessionSummary } from '@/composables/useBackend';
import { chats, type ChatScope, type SavedTurn } from '@/core/agent/chats';
import HistorySettings from './HistorySettings.vue';
import CheckpointHistory from '@/components/workspace/CheckpointHistory.vue';
import { historyTime } from '@/core/workspace/history';

const props = defineProps<{ scope: ChatScope; current: string }>();
const emit = defineEmits<{
  close: [];
  resume: [id: string, turns: SavedTurn[]];
  deleted: [id: string];
  inspect: [cp: CheckpointSummary];
}>();
const dialog = ref<HTMLDialogElement>();
const query = ref('');
const rows = ref<SessionSummary[]>([]);
const disabled = ref(false);
const busy = ref(false);
const loading = ref(true);
const section = ref<'chats' | 'changes' | 'settings'>('chats');
const error = ref('');
const editing = ref('');
const deleting = ref('');
const title = ref('');
let generation = 0;
async function refresh() {
  const version = ++generation;
  loading.value = true;
  error.value = '';
  try {
    const result = await chats.list(props.scope, query.value);
    if (version !== generation) return;
    disabled.value = result === null;
    rows.value = result ?? [];
  } catch (e) {
    if (version === generation) {
      rows.value = [];
      error.value = friendlyError(e);
    }
  } finally {
    if (version === generation) loading.value = false;
  }
}
onMounted(() => { dialog.value?.showModal(); void refresh(); });
watch(query, (_, __, cleanup) => {
  generation++;
  reset();
  const timer = setTimeout(refresh, 150);
  cleanup(() => clearTimeout(timer));
});
function reset() {
  editing.value = deleting.value = '';
}
async function rename(row: SessionSummary) {
  reset();
  editing.value = row.id;
  title.value = row.preview;
  await nextTick();
  dialog.value?.querySelector<HTMLInputElement>('.title-edit')?.select();
}
async function act(id: string, action: 'open' | 'delete' | 'rename') {
  if (busy.value) return;
  busy.value = true;
  error.value = '';
  try {
    if (action === 'open') {
      if (id === props.current) return emit('close');
      const turns = await chats.open(props.scope, id);
      if (!turns?.length) throw Error('This chat is no longer available.');
      emit('resume', id, turns);
      return;
    }
    if (action === 'delete') {
      if (await chats.remove(props.scope, id)) emit('deleted', id);
    } else await chats.rename(props.scope, id, title.value.trim());
    reset();
    await refresh();
  } catch (e) {
    error.value = friendlyError(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <dialog ref="dialog" aria-labelledby="chat-heading" @cancel.prevent="emit('close')" @keydown.stop>
    <header>
      <div>
        <h2 id="chat-heading">{{ section === 'settings' ? 'History settings' : section === 'changes' ? 'File history' : 'Chat history' }}</h2>
        <p>{{ scope.workspaceRoot?.split(/[\\/]/).filter(Boolean).pop() || 'No folder' }} <template v-if="section === 'chats'">· {{ scope.local ? 'Local model' : 'Current cloud model' }}</template></p>
      </div>
      <button class="icon" :aria-label="section === 'chats' ? 'Close chat history' : 'Close history'" @click="emit('close')"><X :size="17" /></button>
    </header>
    <div v-if="scope.workspaceRoot && isTauriRuntime() && section !== 'settings'" role="group" aria-label="History view" class="segments">
      <button :aria-pressed="section === 'chats'" @click="section = 'chats'">
        <MessageSquare :size="15" />Chats
      </button>
      <button :aria-pressed="section === 'changes'" :disabled="busy" @click="reset(); section = 'changes'">
        <FileClock :size="15" />File changes
      </button>
    </div>
    <template v-if="section === 'chats'">
      <label v-if="!disabled" class="search">
        <Search :size="16" aria-hidden="true" />
        <input v-model="query" type="search" autofocus placeholder="Search titles and messages" aria-label="Search chats" />
      </label>
      <p v-if="error" role="alert">{{ error }}</p>
      <p v-else-if="disabled" class="empty">Saving and recall are off for this folder. You can turn them on in History settings.</p>
      <p v-else-if="!rows.length" class="empty" role="status">
        {{ loading ? 'Loading chats…' : query ? 'No matching conversations.' : 'No saved chats here yet.' }}
      </p>
      <div class="rows" :aria-busy="loading">
        <div v-for="row in rows" :key="row.id" class="row">
          <form v-if="editing === row.id" @submit.prevent="act(row.id, 'rename')">
            <input class="title-edit" aria-label="Chat title" v-model="title" maxlength="90" required @keydown.esc.prevent="reset" />
            <button type="button" @click="reset">Cancel</button>
            <button class="save" :disabled="!title.trim() || busy">Save</button>
          </form>
          <div v-else-if="deleting === row.id" class="confirm">
            <div>
              <strong>Delete “{{ row.preview }}”?</strong>
              <p>Files and checkpoints stay intact.</p>
            </div>
            <button @click="reset">Cancel</button>
            <button class="danger" :disabled="busy" @click="act(row.id, 'delete')">Delete chat</button>
          </div>
          <template v-else>
            <button class="open" :aria-current="row.id === current" :disabled="busy" @click="act(row.id, 'open')">
              <MessageSquare :size="16" aria-hidden="true" />
              <span>
                <strong :title="row.preview">{{ row.preview }}</strong>
                <small>{{ row.id === current ? 'Current · ' : '' }}{{ historyTime(row.updated_at) }} · {{ row.turns }} {{ row.turns === 1 ? 'turn' : 'turns' }}</small>
              </span>
            </button>
            <button class="icon" :aria-label="'Rename ' + row.preview" title="Rename" @click="rename(row)"><Pencil :size="15" /></button>
            <button class="icon delete" :aria-label="'Delete ' + row.preview" title="Delete" @click="reset(); deleting = row.id"><Trash2 :size="15" /></button>
          </template>
        </div>
      </div>
    </template>
    <div v-else-if="section === 'settings'" class="preferences">
      <HistorySettings :root="scope.workspaceRoot" @changed="refresh" />
    </div>
    <CheckpointHistory v-else :root="scope.workspaceRoot" @inspect="emit('inspect', $event)" />
    <footer>
      <p v-if="section === 'changes'">Choose a checkpoint to compare it with the current file.</p>
      <button v-else-if="section === 'settings'" @click="section = 'chats'">
        <MessageSquare :size="14" />Back to chats
      </button>
      <button v-else-if="isTauriRuntime()" :disabled="busy" @click="reset(); section = 'settings'"><Settings :size="14" />History settings</button>
      <p v-else>Preview chats last until you reload this page.</p>
    </footer>
  </dialog>
</template>

<style scoped>
dialog {
  width:min(520px,92vw);
  height:min(460px,80vh);
  padding:0;
  border:1px solid var(--line2);
  border-radius:18px;
  background:var(--surface);
  color:var(--text);
  font:400 13px/1.45 var(--sans);
  box-shadow:var(--shadow);
}
dialog[open] { display:flex; flex-direction:column; }
dialog::backdrop { background:oklch(12% .005 65 / .52); }
header,.row,form,.search,button,.confirm { display:flex; align-items:center; }
header { justify-content:space-between; gap:12px; padding:20px 18px 16px 22px; }
h2 { margin:0 0 3px; font:650 19px/1.3 var(--sans); letter-spacing:-.025em; }
p,small { color:var(--text3); margin:0; font-size:12px; overflow-wrap:anywhere; }
.search,.title-edit { background:var(--chip); padding:10px 12px; border-radius:10px; color:var(--text3); }
.search { gap:8px; margin:0 20px 10px; }
.search:focus-within,button:focus-visible,.title-edit:focus-visible { outline:2px solid var(--accent-ink); outline-offset:1px; }
input,form,.open,.confirm div { flex:1; min-width:0; }
input { font:inherit; background:transparent; color:var(--text); border:0; }
input::placeholder { color:var(--muted); }
.search input { outline:none; }
.segments { display:flex; flex:none; background:var(--chip); border-radius:11px; margin:0 20px 14px; padding:3px; }
.segments button { flex:1; justify-content:center; min-height:32px; }
.preferences { overflow:auto; padding:10px 22px 18px; }
.segments button[aria-pressed="true"] svg { color:var(--accent-ink); }
.segments button[aria-pressed="true"], .segments button[aria-pressed="true"]:hover { background:var(--surface); color:var(--text); font-weight:600; box-shadow:0 1px 4px #0002,inset 0 0 0 1px var(--line2); }
.checkpoints { padding:0 14px 10px; }
.rows { overflow:auto; padding:3px 12px 10px; }
.row { padding:3px 6px; gap:3px; border-radius:10px; }
.row:hover,.row:focus-within { background:var(--subtle); }
button { gap:8px; font:500 12px var(--sans); color:var(--text2); padding:8px; background:none; border:0; border-radius:8px; cursor:pointer; }
button:disabled { cursor:default; opacity:.65; }
button:enabled:hover { background:var(--chip); color:var(--text); }
.icon { color:var(--muted); }
.open,.open:enabled:hover { background:none; text-align:left; gap:13px; padding:10px 6px; }
.open svg { flex-shrink:0; color:var(--muted); }
.open[aria-current="true"] svg { color:var(--accent-ink); }
.open span { min-width:0; display:grid; gap:4px; }
strong { font:600 13px/1.4 var(--sans); overflow:hidden; white-space:nowrap; text-overflow:ellipsis; }
.confirm,form { gap:6px; width:100%; padding:6px 0; flex-wrap:wrap; }
.confirm strong { display:block; white-space:normal; overflow-wrap:anywhere; }
.confirm div,.title-edit { flex-basis:170px; }
.danger,.delete:enabled:hover { color:var(--err); background:var(--err-bg); }
.save { color:var(--on-acc); background:var(--acc); }
.empty,[role="alert"] { padding:24px; text-align:center; }
[role="alert"] { color:var(--err); }
footer { margin-top:auto; padding:9px 14px; border-top:1px solid var(--line); }
footer p { padding:6px; }
</style>
