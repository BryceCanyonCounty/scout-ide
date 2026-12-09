<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import {
  Cpu,
  KeyRound,
  Brain,
  Sparkles,
  Palette,
  Database,
  ShieldCheck,
  Play,
  Square,
  RefreshCw,
  Eye,
  EyeOff,
  Trash2,
  Plus,
  Check,
  Zap,
  FileText,
  X,
  Keyboard,
  RotateCcw,
} from 'lucide-vue-next';
import Scout from '@/components/scout/Scout.vue';
import { ACCENT_SWATCHES, prefs } from '@/composables/usePreferences';
import {
  BUILTIN_CANVAS_SHORTCUTS,
  eventToShortcutString,
  getShortcutKeys,
  keybindingOverrides,
  resetAllShortcuts,
  resetShortcut,
  setShortcutKeys,
  SHORTCUT_CATALOG,
  type ShortcutActionId,
} from '@/composables/useKeybindings';
import {
  agentConfig,
  BYOK_PRESETS,
  enabledSkillNames,
  memories,
  providerHealth,
  refreshAgentHealth,
  refreshMemoryAndSkills,
  scoutMdText,
  sessions,
  skills,
  slmStatus,
  toggleSkillEnabled,
  type ByokProvider,
} from '@/composables/useAgentConfig';
import { backend, type RedLookupStats, type ScoutSkill } from '@/composables/useBackend';

export type SettingsSection = 'ai' | 'memory' | 'skills' | 'editor' | 'shortcuts' | 'redlookup';

const props = defineProps<{
  initialSection?: SettingsSection;
  stats: RedLookupStats | null;
  workspaceRoot: string | null;
  autoHmrOnSave: boolean;
}>();

const emit = defineEmits<{
  (e: 'stats-updated', stats: RedLookupStats): void;
  (e: 'toggle-auto-hmr', val: boolean): void;
  (e: 'install-hmr'): void;
  (e: 'toast', msg: string): void;
}>();

const section = ref<SettingsSection>(props.initialSection ?? 'ai');
watch(
  () => props.initialSection,
  (next) => {
    if (next) section.value = next;
  }
);

const showKey = ref(false);
const syncing = ref(false);
const generatingStubs = ref(false);
const customDataDir = ref(props.stats?.source_dir ?? 'C:\\Users\\blood\\Development\\redlookup\\public\\data');

// Memory form
const memFilter = ref('');
const newMemCategory = ref('fact');
const newMemTitle = ref('');
const newMemContent = ref('');

// Skill viewer & creator
const previewSkill = ref<ScoutSkill | null>(null);
const creatingSkill = ref(false);
const newSkillName = ref('');
const newSkillDesc = ref('');
const newSkillBody = ref('# Custom RedM Skill\n\n1. Describe your server conventions or patterns here.\n');

// Keyboard Shortcut Recorder
const shortcutFilter = ref('');
const recordingAction = ref<ShortcutActionId | null>(null);

const filteredShortcuts = computed(() => {
  const q = shortcutFilter.value.trim().toLowerCase();
  if (!q) return SHORTCUT_CATALOG;
  return SHORTCUT_CATALOG.filter(
    (s) =>
      s.label.toLowerCase().includes(q) ||
      s.category.toLowerCase().includes(q) ||
      getShortcutKeys(s.id).toLowerCase().includes(q)
  );
});

function startRecordingShortcut(id: ShortcutActionId) {
  recordingAction.value = id;
  const onCapture = (ev: KeyboardEvent) => {
    ev.preventDefault();
    ev.stopPropagation();
    if (ev.key === 'Escape') {
      recordingAction.value = null;
      window.removeEventListener('keydown', onCapture, true);
      return;
    }
    const combo = eventToShortcutString(ev);
    if (!combo) return;
    setShortcutKeys(id, combo);
    recordingAction.value = null;
    window.removeEventListener('keydown', onCapture, true);
    emit('toast', `Updated shortcut → ${combo}`);
  };
  window.addEventListener('keydown', onCapture, true);
}

const filteredMemories = computed(() => {
  const q = memFilter.value.trim().toLowerCase();
  if (!q) return memories.value;
  return memories.value.filter(
    (m) =>
      m.title.toLowerCase().includes(q) ||
      m.content.toLowerCase().includes(q) ||
      m.category.toLowerCase().includes(q)
  );
});

function selectByokProvider(id: ByokProvider) {
  agentConfig.byokProvider = id;
  agentConfig.byokModel = BYOK_PRESETS[id].defaultModel;
}

async function toggleLocalScout() {
  try {
    if (slmStatus.value?.running) {
      slmStatus.value = await backend.stopSlm();
      emit('toast', 'Stopped Scout 1.0 local runtime');
    } else {
      slmStatus.value = await backend.startSlm();
      emit('toast', `Started ${slmStatus.value.model_tier} (${slmStatus.value.execution_mode})`);
    }
  } catch (err) {
    emit('toast', String(err));
  }
}

async function addMemory() {
  if (!newMemTitle.value.trim() || !newMemContent.value.trim()) return;
  try {
    const saved = await backend.saveMemory(
      props.workspaceRoot,
      newMemCategory.value,
      newMemTitle.value.trim(),
      newMemContent.value.trim()
    );
    memories.value = [saved, ...memories.value.filter((m) => m.id !== saved.id)];
    newMemTitle.value = '';
    newMemContent.value = '';
    emit('toast', `Saved memory "${saved.title}"`);
  } catch (err) {
    emit('toast', String(err));
  }
}

async function removeMemory(id: number) {
  try {
    await backend.deleteMemory(id, props.workspaceRoot);
    memories.value = memories.value.filter((m) => m.id !== id);
    emit('toast', 'Deleted memory');
  } catch (err) {
    emit('toast', String(err));
  }
}

function insertScoutMdStarter() {
  scoutMdText.value = `# RedM Server Rules (SCOUT.md)\n\n- **Primary Framework:** Feather Core + bcc-utils (or VORP Core)\n- **SQL:** Always use parameterized \`MySQL.prepare.await\` with \`?\` placeholders\n- **Performance:** Keep idle client \`resmon\` at 0.00ms via adaptive \`Wait(sleep)\`\n- **HMR Safety:** Clean up prompts, blips, peds, objects & \`SetNuiFocus(false, false)\` in \`onResourceStop\`\n`;
}

async function saveScoutMd() {
  if (!props.workspaceRoot) {
    emit('toast', 'Open a RedM workspace folder first to save SCOUT.md');
    return;
  }
  try {
    const p = await backend.saveScoutMd(props.workspaceRoot, scoutMdText.value);
    emit('toast', `Saved ${p}`);
  } catch (err) {
    emit('toast', String(err));
  }
}

async function inspectSkill(name: string) {
  const full = await backend.readSkill(name, props.workspaceRoot);
  if (full) {
    previewSkill.value = full;
  } else {
    const sum = skills.value.find((s) => s.name === name);
    if (sum) {
      previewSkill.value = {
        ...sum,
        body: `# ${sum.name}\n\n${sum.description}\n\n*(Full procedural SKILL.md markdown loads automatically in desktop mode when Scout calls \`load_skill\`.)*`,
      };
    }
  }
}

async function createSkill() {
  if (!props.workspaceRoot) {
    emit('toast', 'Open a RedM workspace folder first to create a custom .scout/skills/ SKILL.md');
    return;
  }
  if (!newSkillName.value.trim() || !newSkillDesc.value.trim()) return;
  try {
    const p = await backend.createWorkspaceSkill(
      props.workspaceRoot,
      newSkillName.value.trim(),
      newSkillDesc.value.trim(),
      newSkillBody.value
    );
    creatingSkill.value = false;
    newSkillName.value = '';
    newSkillDesc.value = '';
    await refreshMemoryAndSkills(props.workspaceRoot);
    emit('toast', `Created workspace skill at ${p}`);
  } catch (err) {
    emit('toast', String(err));
  }
}

async function resyncDb() {
  syncing.value = true;
  try {
    const next = await backend.syncRedLookupData(customDataDir.value);
    emit('stats-updated', next);
    emit('toast', `Indexed ${next.total.toLocaleString()} RedLookup entries into local SQLite FTS5`);
  } catch (err) {
    emit('toast', `Sync failed: ${String(err)}`);
  } finally {
    syncing.value = false;
  }
}

async function generateStubs() {
  if (!props.workspaceRoot) {
    emit('toast', 'Open a RedM workspace first to generate .scout/rdr3_natives.lua');
    return;
  }
  generatingStubs.value = true;
  try {
    const msg = await backend.generateLuaLsDefs(props.workspaceRoot);
    emit('toast', msg);
  } catch (err) {
    emit('toast', String(err));
  } finally {
    generatingStubs.value = false;
  }
}

onMounted(() => {
  refreshAgentHealth();
  refreshMemoryAndSkills(props.workspaceRoot);
});
</script>

<template>
  <div class="settings-shell">
    <!-- Left Navigation Rail -->
    <aside class="settings-nav">
      <div class="nav-brand">
        <Scout :size="26" mood="idle" />
        <div>
          <div class="nav-title">Settings</div>
          <div class="nav-sub">Scout IDE · RedLookup</div>
        </div>
      </div>

      <nav class="nav-list">
        <button :class="{ active: section === 'ai' }" @click="section = 'ai'">
          <Cpu :size="15" />
          <span>Scout AI &amp; Models</span>
        </button>
        <button :class="{ active: section === 'memory' }" @click="section = 'memory'">
          <Brain :size="15" />
          <span>Memory &amp; SCOUT.md</span>
          <span class="nav-count">{{ memories.length }}</span>
        </button>
        <button :class="{ active: section === 'skills' }" @click="section = 'skills'">
          <Sparkles :size="15" />
          <span>RedM Skills</span>
          <span class="nav-count">{{ enabledSkillNames.length }}/{{ skills.length }}</span>
        </button>
        <button :class="{ active: section === 'editor' }" @click="section = 'editor'">
          <Palette :size="15" />
          <span>Appearance &amp; Editor</span>
        </button>
        <button :class="{ active: section === 'shortcuts' }" @click="section = 'shortcuts'">
          <Keyboard :size="15" />
          <span>Keyboard Shortcuts</span>
        </button>
        <button :class="{ active: section === 'redlookup' }" @click="section = 'redlookup'">
          <Database :size="15" />
          <span>RedLookup &amp; HMR</span>
        </button>
      </nav>
    </aside>

    <!-- Main Spacious Settings Pane -->
    <div class="settings-main">
      <div class="settings-container">
        <!-- 1. SCOUT AI & MODELS -->
        <template v-if="section === 'ai'">
          <div class="sec-head">
            <div>
              <h1>Scout AI &amp; Models</h1>
              <p>Choose between our built-in local RedM model (<strong>Scout 1.0</strong>) or Bring Your Own Key (BYOK).</p>
            </div>
            <button class="btn-ghost" @click="refreshAgentHealth">
              <RefreshCw :size="13" /> Refresh Status
            </button>
          </div>

          <!-- Active Engine Choice -->
          <section class="card">
            <div class="card-head">
              <h3>Active AI Engine</h3>
              <div class="seg-inline">
                <button :class="{ active: agentConfig.mode === 'slm' }" @click="agentConfig.mode = 'slm'">
                  <Cpu :size="13" /> Built-in Scout 1.0
                </button>
                <button :class="{ active: agentConfig.mode === 'byok' }" @click="agentConfig.mode = 'byok'">
                  <KeyRound :size="13" /> BYOK Cloud
                </button>
              </div>
            </div>
            <p class="desc">
              All Scout Agent tools — 29,967-entry RedLookup lookup, Lua 5.4 syntax auto-verify, headless Cfx simulator, 4-pillar memory, and RedM skills — work identically on both engines.
            </p>
          </section>

          <!-- Built-in Scout 1.0 Card -->
          <section class="card" :class="{ highlighted: agentConfig.mode === 'slm' }">
            <div class="card-head">
              <div class="title-row">
                <span class="status-dot" :class="{ live: slmStatus?.running }"></span>
                <div>
                  <h3>Scout 1.0 — Built-in Local RedM Model</h3>
                  <div class="sub">Trained exclusively on RedLookup, Cfx.re internals, Feather, BCC, VORP, RSG, RedEM, jo_libs &amp; rdr3_discoveries</div>
                </div>
              </div>
              <button class="btn-primary" @click="toggleLocalScout">
                <Square v-if="slmStatus?.running" :size="12" />
                <Play v-else :size="12" />
                {{ slmStatus?.running ? 'Stop Runtime' : 'Start Scout 1.0' }}
              </button>
            </div>

            <div class="tier-grid">
              <button
                class="tier-card"
                :class="{ active: agentConfig.slmModel === 'scout-1' }"
                @click="agentConfig.slmModel = 'scout-1'; agentConfig.mode = 'slm'"
              >
                <div class="tier-top">
                  <strong>Scout 1.0</strong>
                  <span class="pill ok">Recommended</span>
                </div>
                <span class="muted">Full RedM coding, tool-calling, screenshot vision &amp; 32K context (~2.6 GB local).</span>
              </button>
              <button
                class="tier-card"
                :class="{ active: agentConfig.slmModel === 'scout-1-lite' }"
                @click="agentConfig.slmModel = 'scout-1-lite'; agentConfig.mode = 'slm'"
              >
                <div class="tier-top">
                  <strong>Scout 1.0 Lite</strong>
                  <span class="pill">Ultra-Fast / CPU</span>
                </div>
                <span class="muted">Lightweight tier ideal for low-VRAM laptops or CPU-only mode while RedM runs (~1.3 GB).</span>
              </button>
            </div>

            <div class="meta-strip">
              <span class="pill" :class="{ warn: slmStatus?.rdr2_running, ok: !slmStatus?.rdr2_running }">
                <ShieldCheck :size="12" />
                {{ slmStatus?.rdr2_running ? 'RDR2 / RedM Active — CPU VRAM Guard On' : 'GPU Free — Full CUDA Offload Ready' }}
              </span>
              <span class="pill" :class="{ ok: slmStatus?.llama_server_present }">
                Runtime: {{ slmStatus?.llama_server_present ? 'Installed' : 'Not found' }}
              </span>
              <span class="pill" :class="{ ok: slmStatus?.model_present }">
                Model: {{ slmStatus?.model_present ? 'Ready' : 'Not installed' }}
              </span>
            </div>
          </section>

          <!-- BYOK Cloud Card -->
          <section class="card" :class="{ highlighted: agentConfig.mode === 'byok' }">
            <div class="card-head">
              <div>
                <h3>BYOK Cloud Providers</h3>
                <div class="sub">API keys stay strictly in session memory — never written to disk or git.</div>
              </div>
              <span class="pill" :class="{ ok: agentConfig.apiKey.trim().length > 0 }">
                {{ agentConfig.apiKey.trim() ? 'Key Active' : 'No Key Set' }}
              </span>
            </div>

            <div class="provider-grid">
              <button
                v-for="(cfg, id) in BYOK_PRESETS"
                :key="id"
                class="prov-chip"
                :class="{ active: agentConfig.byokProvider === id }"
                @click="selectByokProvider(id as ByokProvider); agentConfig.mode = 'byok'"
              >
                {{ cfg.label }}
              </button>
            </div>

            <div class="form-grid">
              <div class="field">
                <label>Model ID</label>
                <input v-model="agentConfig.byokModel" class="input" placeholder="e.g. claude-sonnet-4-20250514" />
                <div v-if="BYOK_PRESETS[agentConfig.byokProvider].models.length" class="preset-row">
                  <button
                    v-for="m in BYOK_PRESETS[agentConfig.byokProvider].models"
                    :key="m"
                    class="mini-chip"
                    :class="{ active: agentConfig.byokModel === m }"
                    @click="agentConfig.byokModel = m"
                  >
                    {{ m }}
                  </button>
                </div>
              </div>

              <div class="field">
                <label>API Key (RAM only)</label>
                <div class="input-with-btn">
                  <input
                    v-model="agentConfig.apiKey"
                    :type="showKey ? 'text' : 'password'"
                    class="input"
                    :placeholder="BYOK_PRESETS[agentConfig.byokProvider].placeholderKey"
                  />
                  <button class="eye-btn" :title="showKey ? 'Hide key' : 'Show key'" @click="showKey = !showKey">
                    <EyeOff v-if="showKey" :size="14" />
                    <Eye v-else :size="14" />
                  </button>
                </div>
              </div>

              <div v-if="agentConfig.byokProvider === 'custom'" class="field full">
                <label>Custom OpenAI-Compatible Base URL</label>
                <input v-model="agentConfig.customBaseUrl" class="input" placeholder="https://api.example.com/v1" />
              </div>
            </div>
          </section>

          <!-- RedLookup MCP -->
          <section class="card">
            <div class="card-head">
              <div>
                <h3>RedLookup MCP Server</h3>
                <div class="sub">Connects Scout directly to live redlookup.com MCP tools alongside your offline 29,967-entry DB.</div>
              </div>
              <span class="pill" :class="{ ok: providerHealth?.redlookup_mcp_online }">
                {{ providerHealth?.redlookup_mcp_online ? 'Connected Live' : 'Using Local DB' }}
              </span>
            </div>
            <input
              v-model="agentConfig.mcpUrl"
              class="input"
              placeholder="http://localhost:3001/mcp or https://redlookup.com/mcp"
            />
          </section>
        </template>

        <!-- 2. MEMORY & SCOUT.MD -->
        <template v-else-if="section === 'memory'">
          <div class="sec-head">
            <div>
              <h1>Memory &amp; SCOUT.md</h1>
              <p>Persistent 4-pillar memory: workspace rules (<code>SCOUT.md</code>), SQLite FTS5 semantic facts, and saved episodic sessions.</p>
            </div>
          </div>

          <section class="card">
            <div class="card-head">
              <div>
                <h3>Project Instructions (SCOUT.md)</h3>
                <div class="sub">Automatically loaded at the start of every Scout session for this workspace.</div>
              </div>
              <div class="row-actions">
                <button class="btn-ghost" @click="insertScoutMdStarter">
                  <FileText :size="13" /> Starter Template
                </button>
                <button class="btn-primary" @click="saveScoutMd">
                  <Check :size="13" /> Save SCOUT.md
                </button>
              </div>
            </div>
            <textarea
              v-model="scoutMdText"
              rows="6"
              class="textarea"
              placeholder="# Server conventions, DB schemas, custom framework rules…"
            ></textarea>
          </section>

          <section class="card">
            <div class="card-head">
              <div>
                <h3>Semantic Memory Store ({{ memories.length }})</h3>
                <div class="sub">Learned RedM pitfalls, preferences, and schema notes indexed via SQLite FTS5 &amp; mirrored to <code>.scout/memory/MEMORY.md</code>.</div>
              </div>
              <input v-model="memFilter" class="input search-mini" placeholder="Filter memories…" />
            </div>

            <div class="mem-form">
              <div class="mem-form-row">
                <select v-model="newMemCategory" class="input cat-select">
                  <option value="fact">fact</option>
                  <option value="framework">framework</option>
                  <option value="pitfall">pitfall</option>
                  <option value="schema">schema</option>
                  <option value="preference">preference</option>
                </select>
                <input v-model="newMemTitle" class="input flex1" placeholder="Short memory title…" />
              </div>
              <div class="mem-form-row">
                <input v-model="newMemContent" class="input flex1" placeholder="Exact fact, native hash, or rule to remember…" @keydown.enter="addMemory" />
                <button class="btn-primary" @click="addMemory"><Plus :size="13" /> Add Memory</button>
              </div>
            </div>

            <div class="mem-grid">
              <div v-for="m in filteredMemories" :key="m.id" class="mem-card">
                <div class="mem-card-top">
                  <span class="cat-pill">{{ m.category }}</span>
                  <strong>{{ m.title }}</strong>
                  <button class="icon-del" title="Delete memory" @click="removeMemory(m.id)">
                    <Trash2 :size="13" />
                  </button>
                </div>
                <p>{{ m.content }}</p>
              </div>
              <div v-if="filteredMemories.length === 0" class="empty-note">
                No matching semantic memories yet. Scout saves discoveries automatically via <code>memory_save</code>.
              </div>
            </div>
          </section>

          <section v-if="sessions.length" class="card">
            <h3>Past Episodic Sessions ({{ sessions.length }})</h3>
            <div class="session-list">
              <div v-for="s in sessions" :key="s.id" class="session-row">
                <span class="mono">{{ s.id }}</span>
                <span class="muted flex1">{{ s.preview }}</span>
                <span class="pill">{{ s.turns }} turns</span>
              </div>
            </div>
          </section>
        </template>

        <!-- 3. REDM SKILLS (SKILL.MD) -->
        <template v-else-if="section === 'skills'">
          <div class="sec-head">
            <div>
              <h1>RedM Procedural Skills (SKILL.md)</h1>
              <p>Progressive disclosure: Scout only sees a tiny 1-line index and loads full skill guides on demand when relevant.</p>
            </div>
            <button class="btn-primary" @click="creatingSkill = !creatingSkill">
              <Plus :size="13" /> New Workspace Skill
            </button>
          </div>

          <section v-if="creatingSkill" class="card highlighted">
            <div class="card-head">
              <h3>Create Custom Workspace SKILL.md</h3>
              <button class="icon-del" @click="creatingSkill = false"><X :size="15" /></button>
            </div>
            <div class="form-grid">
              <div class="field">
                <label>Skill Name (slug)</label>
                <input v-model="newSkillName" class="input" placeholder="e.g. my-server-economy" />
              </div>
              <div class="field">
                <label>One-Line Trigger Description</label>
                <input v-model="newSkillDesc" class="input" placeholder="Custom economy & banking conventions for our server" />
              </div>
              <div class="field full">
                <label>Markdown Instructions</label>
                <textarea v-model="newSkillBody" rows="5" class="textarea"></textarea>
              </div>
            </div>
            <div class="row-actions" style="justify-content: flex-end;">
              <button class="btn-primary" @click="createSkill">Write .scout/skills/SKILL.md</button>
            </div>
          </section>

          <div class="skills-grid">
            <div
              v-for="sk in skills"
              :key="sk.name"
              class="skill-card"
              :class="{ disabled: agentConfig.disabledSkills.includes(sk.name) }"
            >
              <div class="skill-card-top">
                <div class="skill-title-wrap">
                  <span class="mono skill-title">{{ sk.name }}</span>
                  <span class="pill">{{ sk.source }}</span>
                </div>
                <label class="switch">
                  <input
                    type="checkbox"
                    :checked="!agentConfig.disabledSkills.includes(sk.name)"
                    @change="toggleSkillEnabled(sk.name)"
                  />
                  <span class="slider"></span>
                </label>
              </div>
              <p class="desc">{{ sk.description }}</p>
              <button class="link-btn" @click="inspectSkill(sk.name)">Inspect SKILL.md →</button>
            </div>
          </div>

          <section v-if="previewSkill" class="card highlighted">
            <div class="card-head">
              <div>
                <h3 class="mono">{{ previewSkill.name }}</h3>
                <div class="sub">{{ previewSkill.description }}</div>
              </div>
              <button class="icon-del" @click="previewSkill = null"><X :size="15" /></button>
            </div>
            <pre class="skill-preview">{{ previewSkill.body }}</pre>
          </section>
        </template>

        <!-- 4. APPEARANCE & EDITOR -->
        <template v-else-if="section === 'editor'">
          <div class="sec-head">
            <div>
              <h1>Appearance &amp; Editor</h1>
              <p>Match Scout IDE to your favorite RedLookup palette and Lua 5.4 formatting workflow.</p>
            </div>
          </div>

          <section class="card">
            <h3>Theme &amp; Accent</h3>
            <div class="pref-row">
              <div>
                <strong>Color Theme</strong>
                <div class="sub">Full CodeMirror 6 syntax theme switches automatically.</div>
              </div>
              <div class="seg-inline">
                <button :class="{ active: prefs.theme === 'dark' }" @click="prefs.theme = 'dark'">Saloon Dark</button>
                <button :class="{ active: prefs.theme === 'light' }" @click="prefs.theme = 'light'">Parchment Light</button>
              </div>
            </div>

            <div class="pref-row">
              <div>
                <strong>Accent Swatch</strong>
                <div class="sub">Highlights active tabs, focus rings, and Scout badges.</div>
              </div>
              <div class="swatches">
                <button
                  v-for="s in ACCENT_SWATCHES"
                  :key="s.id"
                  class="swatch"
                  :class="{ active: prefs.accent === s.id }"
                  @click="prefs.accent = s.id"
                >
                  <span class="dot" :style="{ background: s.hex }"></span>
                  <span>{{ s.label }}</span>
                </button>
              </div>
            </div>

            <div class="pref-row">
              <div>
                <strong>Scout Mascot</strong>
                <div class="sub">Choose how lively Scout appears in the workbench.</div>
              </div>
              <div class="seg-inline">
                <button :class="{ active: prefs.scoutVisibility === 'lively' }" @click="prefs.scoutVisibility = 'lively'">Lively</button>
                <button :class="{ active: prefs.scoutVisibility === 'logo' }" @click="prefs.scoutVisibility = 'logo'">Logo only</button>
                <button :class="{ active: prefs.scoutVisibility === 'hidden' }" @click="prefs.scoutVisibility = 'hidden'">Hidden</button>
              </div>
            </div>

            <div class="pref-row">
              <div>
                <strong>Auto-Format on Save (Ctrl+S)</strong>
                <div class="sub">Automatically format Lua 5.4 &amp; JSON documents whenever you save.</div>
              </div>
              <div class="seg-inline">
                <button :class="{ active: prefs.formatOnSave }" @click="prefs.formatOnSave = true">Enabled</button>
                <button :class="{ active: !prefs.formatOnSave }" @click="prefs.formatOnSave = false">Manual (Shift+Alt+F)</button>
              </div>
            </div>
          </section>

          <section class="card">
            <h3>RedLookup Code Generation Preferences</h3>
            <div class="pref-row">
              <strong>Default Snippet Language</strong>
              <div class="seg-inline">
                <button :class="{ active: prefs.snippetLang === 'lua' }" @click="prefs.snippetLang = 'lua'">Lua</button>
                <button :class="{ active: prefs.snippetLang === 'invoke' }" @click="prefs.snippetLang = 'invoke'">InvokeNative</button>
                <button :class="{ active: prefs.snippetLang === 'js' }" @click="prefs.snippetLang = 'js'">JS</button>
                <button :class="{ active: prefs.snippetLang === 'cs' }" @click="prefs.snippetLang = 'cs'">C#</button>
              </div>
            </div>
            <div class="pref-row">
              <strong>Hash Display Format</strong>
              <div class="seg-inline">
                <button :class="{ active: prefs.hashFormat === 'hex' }" @click="prefs.hashFormat = 'hex'">Hex</button>
                <button :class="{ active: prefs.hashFormat === 'signed' }" @click="prefs.hashFormat = 'signed'">Signed</button>
                <button :class="{ active: prefs.hashFormat === 'unsigned' }" @click="prefs.hashFormat = 'unsigned'">Unsigned</button>
              </div>
            </div>
            <div class="pref-row">
              <strong>Native Naming Case</strong>
              <div class="seg-inline">
                <button :class="{ active: prefs.nativeCase === 'pascal' }" @click="prefs.nativeCase = 'pascal'">CreateObject</button>
                <button :class="{ active: prefs.nativeCase === 'screaming' }" @click="prefs.nativeCase = 'screaming'">CREATE_OBJECT</button>
              </div>
            </div>
          </section>
        </template>

        <!-- 5. KEYBOARD SHORTCUTS EDITOR -->
        <template v-else-if="section === 'shortcuts'">
          <div class="sec-head">
            <div>
              <h1>Keyboard Shortcuts</h1>
              <p>Click any binding to record a custom key combo. Changes apply immediately across Scout IDE.</p>
            </div>
            <button
              class="btn-ghost"
              @click="resetAllShortcuts(); emit('toast', 'Reset all keyboard shortcuts to defaults')"
            >
              <RotateCcw :size="13" /> Reset All Defaults
            </button>
          </div>

          <section class="card">
            <div class="card-head">
              <h3>Customizable Workbench Shortcuts</h3>
              <input
                v-model="shortcutFilter"
                class="input compact-search"
                placeholder="Filter commands or keys (e.g. Ctrl+P, Map, Save)…"
              />
            </div>

            <div class="shortcut-list">
              <div v-for="sc in filteredShortcuts" :key="sc.id" class="shortcut-row">
                <div class="sc-info">
                  <span class="sc-cat">{{ sc.category }}</span>
                  <span class="sc-label">{{ sc.label }}</span>
                </div>
                <div class="sc-controls">
                  <button
                    class="sc-record-btn"
                    :class="{ recording: recordingAction === sc.id, customized: Boolean(keybindingOverrides[sc.id]) }"
                    title="Click to record a new shortcut (Esc to cancel)"
                    @click="startRecordingShortcut(sc.id)"
                  >
                    {{ recordingAction === sc.id ? 'Press keys… (Esc)' : getShortcutKeys(sc.id) }}
                  </button>
                  <button
                    v-if="keybindingOverrides[sc.id]"
                    class="sc-reset-btn"
                    title="Reset to default"
                    @click="resetShortcut(sc.id); emit('toast', `Reset ${sc.label} to ${sc.defaultKeys}`)"
                  >
                    <RotateCcw :size="12" />
                  </button>
                </div>
              </div>
            </div>
          </section>

          <section class="card">
            <h3>Editor &amp; Visual NUI Canvas Shortcuts</h3>
            <div class="shortcut-list">
              <div v-for="b in BUILTIN_CANVAS_SHORTCUTS" :key="b.label" class="shortcut-row">
                <div class="sc-info">
                  <span class="sc-cat">{{ b.category }}</span>
                  <span class="sc-label">{{ b.label }}</span>
                </div>
                <span class="kbd">{{ b.keys }}</span>
              </div>
            </div>
          </section>
        </template>

        <!-- 6. REDLOOKUP & HMR -->
        <template v-else-if="section === 'redlookup'">
          <div class="sec-head">
            <div>
              <h1>RedLookup Engine &amp; 4-Tier HMR</h1>
              <p>Local SQLite FTS5 index, LuaLS RDR3 native definitions, and zero-relog RedM hot reload.</p>
            </div>
          </div>

          <section class="card">
            <h3>Local RedLookup SQLite FTS5 Index</h3>
            <div v-if="stats" class="stats-grid">
              <div class="stat-tile"><span class="mono big">{{ stats.total.toLocaleString() }}</span><span class="muted">Total</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.natives.toLocaleString() }}</span><span class="muted">Natives</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.objects.toLocaleString() }}</span><span class="muted">Objects</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.peds.toLocaleString() }}</span><span class="muted">Peds</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.controls.toLocaleString() }}</span><span class="muted">Controls</span></div>
              <div class="stat-tile"><span class="mono big">{{ stats.blips.toLocaleString() }}</span><span class="muted">Blips</span></div>
            </div>
            <div class="field">
              <label>RedLookup JSON Data Directory</label>
              <input v-model="customDataDir" class="input" placeholder="Path to redlookup/public/data" />
            </div>
            <div class="row-actions">
              <button class="btn-ghost" :disabled="syncing" @click="resyncDb">
                <RefreshCw :size="13" :class="{ spin: syncing }" />
                {{ syncing ? 'Indexing…' : 'Sync RedLookup Data' }}
              </button>
              <button class="btn-primary" :disabled="generatingStubs" @click="generateStubs">
                <Sparkles :size="13" />
                {{ generatingStubs ? 'Writing…' : 'Generate LuaLS RDR3 Stubs' }}
              </button>
            </div>
          </section>

          <section class="card">
            <div class="card-head">
              <div>
                <h3>Zero-Relog RedM HMR Companion</h3>
                <div class="sub">Auto-cleans prompts/blips/entities/NUI focus and replays character sessions on every save.</div>
              </div>
              <button class="btn-primary" @click="emit('install-hmr')">
                <Zap :size="13" /> Install scout-hmr
              </button>
            </div>
            <div class="pref-row">
              <strong>Auto-HMR on Lua Save (Ctrl+S)</strong>
              <div class="seg-inline">
                <button :class="{ active: autoHmrOnSave }" @click="emit('toggle-auto-hmr', true)">Enabled</button>
                <button :class="{ active: !autoHmrOnSave }" @click="emit('toggle-auto-hmr', false)">Paused</button>
              </div>
            </div>
          </section>

          <section class="card">
            <h3>Keyboard Shortcuts</h3>
            <div class="kbd-grid">
              <div><span>Search RedLookup (29,967 entries)</span><kbd>Ctrl+K</kbd></div>
              <div><span>Command Palette</span><kbd>Ctrl+Shift+P</kbd></div>
              <div><span>Quick Open File</span><kbd>Ctrl+P</kbd></div>
              <div><span>Open Settings Tab</span><kbd>Ctrl+,</kbd></div>
              <div><span>Format Document</span><kbd>Shift+Alt+F</kbd></div>
              <div><span>Simulate Lua 5.4 in Cfx VM</span><kbd>F5</kbd></div>
              <div><span>Scout 1.0 Inline Ghost Text</span><kbd>Alt+\</kbd></div>
              <div><span>Workspace Text Search</span><kbd>Ctrl+Shift+F</kbd></div>
            </div>
          </section>
        </template>
      </div>
    </div>
  </div>
</template>

<style scoped>
.settings-shell {
  display: grid;
  grid-template-columns: 215px 1fr;
  height: 100%;
  min-height: 0;
  background: var(--bg);
  color: var(--text);
}
.settings-nav {
  border-right: 1px solid var(--line);
  background: var(--bar);
  padding: 16px 10px;
  display: flex;
  flex-direction: column;
  gap: 16px;
}
.nav-brand {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 2px 8px;
}
.nav-title {
  font-family: var(--slab);
  font-size: 15px;
  letter-spacing: 0.02em;
}
.nav-sub {
  font-size: 11px;
  color: var(--muted);
}
.nav-list {
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.nav-list button {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 8px 10px;
  border: none;
  border-radius: 8px;
  background: transparent;
  color: var(--text2);
  font-size: 12.5px;
  cursor: pointer;
  text-align: left;
}
.nav-list button:hover {
  background: var(--subtle);
  color: var(--text);
}
.nav-list button.active {
  background: var(--acc-soft);
  color: var(--acc);
  font-weight: 600;
}
.nav-count {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 10.5px;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--code);
  color: var(--muted);
}

.settings-main {
  overflow-y: auto;
  padding: 26px 32px 48px;
}
.settings-container {
  max-width: 780px;
  margin: 0 auto;
  display: flex;
  flex-direction: column;
  gap: 16px;
}
.sec-head {
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
  gap: 14px;
  margin-bottom: 4px;
}
.sec-head h1 {
  margin: 0 0 4px;
  font-family: var(--slab);
  font-size: 20px;
  font-weight: 400;
}
.sec-head p {
  margin: 0;
  font-size: 13px;
  color: var(--muted);
}

.card {
  padding: 18px;
  border-radius: 12px;
  background: var(--surface);
  border: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.card.highlighted {
  border-color: var(--acc-border);
}
.card-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}
.card h3 {
  margin: 0;
  font-size: 14px;
  font-weight: 600;
}
.sub {
  font-size: 12px;
  color: var(--muted);
  margin-top: 2px;
}
.desc {
  margin: 0;
  font-size: 12.5px;
  color: var(--text2);
  line-height: 1.5;
}
.title-row {
  display: flex;
  align-items: center;
  gap: 10px;
}
.status-dot {
  width: 9px;
  height: 9px;
  border-radius: 50%;
  background: var(--faint);
  flex-shrink: 0;
}
.status-dot.live {
  background: var(--ok);
  box-shadow: 0 0 8px var(--ok);
}

.tier-grid {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  gap: 10px;
}
.tier-card {
  padding: 12px;
  border-radius: 9px;
  background: var(--subtle);
  border: 1px solid var(--line2);
  color: var(--text);
  text-align: left;
  display: flex;
  flex-direction: column;
  gap: 6px;
  cursor: pointer;
}
.tier-card.active {
  border-color: var(--acc);
  background: var(--acc-soft);
}
.tier-top {
  display: flex;
  justify-content: space-between;
  align-items: center;
  font-size: 13px;
}

.meta-strip,
.provider-grid,
.preset-row,
.row-actions,
.swatches {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  align-items: center;
}
.pill {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 8px;
  border-radius: 999px;
  font-family: var(--mono);
  font-size: 10.5px;
  background: var(--chip);
  color: var(--muted);
  border: 1px solid var(--line2);
}
.pill.ok { background: var(--ok-bg); color: var(--ok); border-color: var(--ok-line); }
.pill.warn { background: var(--warn-bg); color: var(--warn); border-color: var(--warn-line); }

.prov-chip {
  padding: 6px 11px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line2);
  color: var(--text2);
  font-size: 12px;
  cursor: pointer;
}
.prov-chip.active {
  background: var(--acc-soft);
  border-color: var(--acc);
  color: var(--acc);
  font-weight: 600;
}

.form-grid {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  gap: 12px;
}
.field {
  display: flex;
  flex-direction: column;
  gap: 5px;
}
.field.full {
  grid-column: 1 / -1;
}
.field label {
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--faint);
}
.input,
.textarea {
  width: 100%;
  padding: 8px 10px;
  border-radius: 7px;
  background: var(--code);
  border: 1px solid var(--line2);
  color: var(--text);
  font-family: var(--mono);
  font-size: 12px;
  outline: none;
}
.input:focus,
.textarea:focus {
  border-color: var(--acc);
}
.input-with-btn {
  display: flex;
  gap: 6px;
}
.eye-btn {
  width: 34px;
  border-radius: 7px;
  background: var(--subtle);
  border: 1px solid var(--line2);
  color: var(--muted);
  cursor: pointer;
  display: inline-flex;
  align-items: center;
  justify-content: center;
}
.mini-chip {
  padding: 2px 7px;
  border-radius: 5px;
  background: var(--subtle);
  border: 1px solid var(--line2);
  color: var(--muted);
  font-family: var(--mono);
  font-size: 10.5px;
  cursor: pointer;
}
.mini-chip.active {
  background: var(--acc-soft);
  border-color: var(--acc-border);
  color: var(--acc);
}

.seg-inline {
  display: inline-flex;
  gap: 3px;
  padding: 3px;
  border-radius: 8px;
  background: var(--code);
  border: 1px solid var(--line);
}
.seg-inline button {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 10px;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  cursor: pointer;
}
.seg-inline button.active {
  background: var(--acc-soft);
  color: var(--acc);
  font-weight: 600;
}

.btn-primary,
.btn-ghost {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 7px 12px;
  border-radius: 8px;
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
  white-space: nowrap;
  flex-shrink: 0;
}
.btn-primary {
  background: var(--acc);
  color: var(--on-acc);
  border: none;
}
.btn-ghost {
  background: var(--subtle);
  color: var(--text);
  border: 1px solid var(--line2);
}

.search-mini { max-width: 210px; }
.mem-form {
  display: flex;
  flex-direction: column;
  gap: 7px;
}
.mem-form-row {
  display: flex;
  gap: 7px;
  align-items: center;
}
.cat-select { width: 130px; flex-shrink: 0; }
.flex1 { flex: 1; }
.flex2 { flex: 2; }
.mem-grid {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.mem-card {
  padding: 10px 12px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line);
}
.mem-card-top {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 4px;
  font-size: 12.5px;
}
.mem-card p {
  margin: 0;
  font-size: 12px;
  color: var(--text2);
}
.cat-pill {
  font-family: var(--mono);
  font-size: 10px;
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--acc-soft);
  color: var(--acc);
}
.icon-del {
  margin-left: auto;
  background: transparent;
  border: none;
  color: var(--faint);
  cursor: pointer;
  padding: 3px;
}
.icon-del:hover { color: var(--err); }
.empty-note { font-size: 12px; color: var(--muted); padding: 8px 0; }

.session-list { display: flex; flex-direction: column; gap: 6px; }
.session-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 7px 10px;
  border-radius: 7px;
  background: var(--subtle);
  font-size: 12px;
}

.skills-grid {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  gap: 10px;
}
.skill-card {
  padding: 14px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.skill-card.disabled { opacity: 0.55; }
.skill-card-top {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 8px;
}
.skill-title-wrap { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
.skill-title { font-size: 12.5px; font-weight: 600; }
.link-btn {
  align-self: flex-start;
  border: none;
  background: transparent;
  color: var(--acc);
  font-size: 11.5px;
  padding: 0;
  cursor: pointer;
}
.skill-preview {
  margin: 0;
  padding: 12px;
  border-radius: 8px;
  background: var(--code);
  border: 1px solid var(--line);
  font-family: var(--mono);
  font-size: 11.5px;
  white-space: pre-wrap;
  line-height: 1.5;
  max-height: 280px;
  overflow-y: auto;
}

/* Modern toggle switch */
.switch {
  position: relative;
  width: 34px;
  height: 19px;
  flex-shrink: 0;
}
.switch input { opacity: 0; width: 0; height: 0; }
.slider {
  position: absolute;
  inset: 0;
  border-radius: 999px;
  background: var(--code);
  border: 1px solid var(--line2);
  cursor: pointer;
  transition: background 150ms;
}
.slider::before {
  content: '';
  position: absolute;
  width: 13px;
  height: 13px;
  left: 2px;
  top: 2px;
  border-radius: 50%;
  background: var(--muted);
  transition: transform 150ms, background 150ms;
}
.switch input:checked + .slider {
  background: var(--acc-soft);
  border-color: var(--acc);
}
.switch input:checked + .slider::before {
  transform: translateX(15px);
  background: var(--acc);
}

.pref-row {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 16px;
  padding: 10px 0;
  border-top: 1px solid var(--line);
}
.pref-row:first-of-type { border-top: none; padding-top: 2px; }
.swatch {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 5px 10px;
  border-radius: 999px;
  background: var(--subtle);
  border: 1px solid var(--line);
  color: var(--text2);
  font-size: 12px;
  cursor: pointer;
}
.swatch.active { border-color: var(--acc); background: var(--acc-soft); color: var(--text); }
.dot { width: 9px; height: 9px; border-radius: 50%; }

.stats-grid {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 8px;
}
.stat-tile {
  padding: 10px 12px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.big { font-size: 16px; font-weight: 700; }
.kbd-grid {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  gap: 8px;
}
.kbd-grid > div {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 7px 10px;
  border-radius: 7px;
  background: var(--subtle);
  font-size: 12px;
}
.kbd-grid kbd {
  font-family: var(--mono);
  font-size: 11px;
  padding: 2px 6px;
  border-radius: 5px;
  background: var(--code);
  border: 1px solid var(--line2);
  color: var(--acc);
}

.compact-search {
  max-width: 280px;
}
.shortcut-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.shortcut-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 8px 10px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line);
}
.sc-info {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}
.sc-cat {
  font-family: var(--mono);
  font-size: 10px;
  text-transform: uppercase;
  padding: 2px 6px;
  border-radius: 5px;
  background: var(--chip);
  color: var(--muted);
  flex-shrink: 0;
}
.sc-label {
  font-size: 12.5px;
  color: var(--text);
}
.sc-controls {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}
.sc-record-btn {
  padding: 4px 10px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text2);
  font-family: var(--mono);
  font-size: 11.5px;
  cursor: pointer;
}
.sc-record-btn:hover { border-color: var(--acc-border); color: var(--text); }
.sc-record-btn.customized { border-color: var(--acc-border); color: var(--acc); background: var(--acc-soft); }
.sc-record-btn.recording { border-color: var(--acc); background: var(--acc); color: var(--on-acc); font-weight: 600; }
.sc-reset-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.sc-reset-btn:hover { color: var(--warn); border-color: var(--warn-line); }

.mono { font-family: var(--mono); }
.muted { color: var(--muted); font-size: 12px; }
.spin { animation: spin 1s linear infinite; }
@keyframes spin { from { transform: rotate(0); } to { transform: rotate(360deg); } }
</style>
