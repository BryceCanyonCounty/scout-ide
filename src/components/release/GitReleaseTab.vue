<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import {
  GitBranch,
  RefreshCw,
  Check,
  Plus,
  Minus,
  ShieldCheck,
  AlertTriangle,
  AlertCircle,
  Info,
  Package,
  FolderOpen,
  Sparkles,
  History,
  CheckCircle2,
} from 'lucide-vue-next';
import {
  backend,
  type GitStatusSummary,
  type PackageZipResult,
  type ReleaseAuditReport,
  type ResourceInfo,
} from '@/composables/useBackend';
import {
  activeModelId,
  activeProviderId,
  agentConfig,
} from '@/composables/useAgentConfig';

const props = defineProps<{
  workspaceRoot: string | null;
  resources: ResourceInfo[];
}>();

const emit = defineEmits<{
  (e: 'open-file', path: string, line?: number): void;
  (e: 'toast', msg: string): void;
}>();

const activeSubTab = ref<'git' | 'release'>('git');

// ---------- Visual Git ----------
const gitLoading = ref(false);
const gitStatus = ref<GitStatusSummary | null>(null);
const selectedFile = ref<string | null>(null);
const diffText = ref('');
const commitMsg = ref('');
const committing = ref(false);
const draftingMsg = ref(false);

async function loadGit() {
  if (!props.workspaceRoot) {
    gitStatus.value = null;
    return;
  }
  gitLoading.value = true;
  try {
    gitStatus.value = await backend.gitStatus(props.workspaceRoot);
    if (gitStatus.value.files.length > 0 && !selectedFile.value) {
      await selectDiffFile(gitStatus.value.files[0].path);
    } else if (selectedFile.value) {
      await selectDiffFile(selectedFile.value);
    } else {
      diffText.value = '';
    }
  } catch (err) {
    emit('toast', `Git error: ${String(err)}`);
  } finally {
    gitLoading.value = false;
  }
}

async function selectDiffFile(relPath: string) {
  if (!props.workspaceRoot) return;
  selectedFile.value = relPath;
  try {
    diffText.value = await backend.gitDiff(props.workspaceRoot, relPath);
  } catch (err) {
    diffText.value = String(err);
  }
}

async function toggleStage(relPath: string, unstage: boolean) {
  if (!props.workspaceRoot) return;
  try {
    await backend.gitStage(props.workspaceRoot, relPath, unstage);
    await loadGit();
  } catch (err) {
    emit('toast', String(err));
  }
}

async function stageAll() {
  if (!props.workspaceRoot) return;
  try {
    await backend.gitStage(props.workspaceRoot, '.', false);
    await loadGit();
    emit('toast', 'Staged all workspace changes');
  } catch (err) {
    emit('toast', String(err));
  }
}

async function commitStaged() {
  if (!props.workspaceRoot || !commitMsg.value.trim()) return;
  committing.value = true;
  try {
    await backend.gitCommit(props.workspaceRoot, commitMsg.value.trim());
    commitMsg.value = '';
    await loadGit();
    emit('toast', 'Committed changes cleanly!');
  } catch (err) {
    emit('toast', String(err));
  } finally {
    committing.value = false;
  }
}

async function draftAiCommitMessage() {
  if (!props.workspaceRoot || draftingMsg.value) return;
  draftingMsg.value = true;
  try {
    const fullDiff = await backend.gitDiff(props.workspaceRoot, null);
    const res = await backend.runScoutAgent({
      provider: activeProviderId.value,
      base_url:
        agentConfig.mode === 'slm'
          ? 'http://127.0.0.1:47322/v1'
          : agentConfig.byokProvider === 'custom'
            ? agentConfig.customBaseUrl || null
            : null,
      model: activeModelId.value,
      api_key: agentConfig.mode === 'byok' ? agentConfig.apiKey || null : null,
      workspace_root: props.workspaceRoot,
      execution_mode: 'plan',
      thinking_mode: 'fast',
      history: [],
      prompt: `Write ONE concise Conventional Commit message (max 72 chars, no markdown quotes or explanation) for this RedM git diff:\n\n${fullDiff.slice(0, 3500)}`,
    });
    commitMsg.value = res.reply.trim().split('\n')[0].replace(/^[`"'*]+|[`"'*]+$/g, '');
  } catch {
    const changed = gitStatus.value?.files.map((f) => f.path.split('/').pop()).slice(0, 3).join(', ');
    commitMsg.value = changed ? `feat(redm): update ${changed}` : 'chore(redm): update resource files';
  } finally {
    draftingMsg.value = false;
  }
}

const diffLines = computed(() =>
  diffText.value.split('\n').map((line) => ({
    text: line,
    kind: line.startsWith('+') && !line.startsWith('+++')
      ? 'add'
      : line.startsWith('-') && !line.startsWith('---')
        ? 'del'
        : line.startsWith('@@')
          ? 'hunk'
          : 'ctx',
  }))
);

// ---------- Escrow Validator & Release Packager ----------
const selectedTargetDir = ref<string>('');
const auditReport = ref<ReleaseAuditReport | null>(null);
const auditing = ref(false);
const packaging = ref(false);
const lastZip = ref<PackageZipResult | null>(null);

const targetOptions = computed(() => {
  const opts: Array<{ label: string; path: string }> = [];
  if (props.workspaceRoot) {
    opts.push({
      label: `Workspace Root (${props.workspaceRoot.split(/[\\/]/).pop()})`,
      path: props.workspaceRoot,
    });
  }
  for (const r of props.resources) {
    opts.push({ label: `Resource: ${r.name}`, path: r.path });
  }
  return opts;
});

watch(
  targetOptions,
  (opts) => {
    if (!selectedTargetDir.value && opts.length > 0) {
      selectedTargetDir.value = opts[opts.length > 1 ? 1 : 0].path;
    }
  },
  { immediate: true }
);

async function runAudit() {
  const target = selectedTargetDir.value || props.workspaceRoot;
  if (!target) {
    emit('toast', 'Open a workspace folder first to run Escrow & Release Audit');
    return;
  }
  auditing.value = true;
  try {
    auditReport.value = await backend.auditRelease(target);
  } catch (err) {
    emit('toast', `Audit failed: ${String(err)}`);
  } finally {
    auditing.value = false;
  }
}

async function buildReleaseZip() {
  const target = selectedTargetDir.value || props.workspaceRoot;
  if (!target) return;
  packaging.value = true;
  try {
    lastZip.value = await backend.packageResourceZip(target);
    emit(
      'toast',
      `Packaged ${lastZip.value.files_included} clean files -> ${lastZip.value.zip_path.split(/[\\/]/).pop()}`
    );
  } catch (err) {
    emit('toast', `Package failed: ${String(err)}`);
  } finally {
    packaging.value = false;
  }
}

async function revealZip() {
  if (!lastZip.value) return;
  try {
    await backend.revealInExplorer(lastZip.value.zip_path);
  } catch (err) {
    emit('toast', String(err));
  }
}

watch(() => props.workspaceRoot, loadGit);
onMounted(() => {
  loadGit();
  if (selectedTargetDir.value) runAudit();
});
</script>

<template>
  <div class="gr-shell">
    <header class="gr-header">
      <div class="gr-brand">
        <ShieldCheck :size="15" class="gr-ico" />
        <span class="gr-title">Git, Escrow Validator &amp; Release Packager</span>
        <span v-if="gitStatus?.is_git_repo" class="gr-branch">
          <GitBranch :size="11" /> {{ gitStatus.branch }}
        </span>
      </div>
      <div class="gr-tabs">
        <button :class="{ active: activeSubTab === 'git' }" @click="activeSubTab = 'git'">
          <GitBranch :size="12" /> Visual Git ({{ gitStatus?.files.length ?? 0 }})
        </button>
        <button :class="{ active: activeSubTab === 'release' }" @click="activeSubTab = 'release'; if (!auditReport) runAudit()">
          <Package :size="12" /> Escrow Audit &amp; Zip Packager
        </button>
      </div>
    </header>

    <!-- SUB-TAB 1: VISUAL GIT -->
    <div v-if="activeSubTab === 'git'" class="gr-git">
      <aside class="git-left">
        <div class="git-bar">
          <strong>Changes</strong>
          <div class="git-bar-actions">
            <button class="sm-btn" title="Stage all" @click="stageAll"><Plus :size="11" /> Stage All</button>
            <button class="sm-btn" title="Refresh Git status" @click="loadGit">
              <RefreshCw :size="11" :class="{ spin: gitLoading }" />
            </button>
          </div>
        </div>

        <div class="git-commit-box">
          <textarea
            v-model="commitMsg"
            rows="2"
            placeholder="Commit message (e.g. feat(bounty): add Valentine polyzone)…"
          ></textarea>
          <div class="git-commit-actions">
            <button class="sm-btn" :disabled="draftingMsg || !gitStatus?.is_git_repo" @click="draftAiCommitMessage">
              <Sparkles :size="11" /> {{ draftingMsg ? 'Drafting…' : 'AI Draft' }}
            </button>
            <button
              class="sm-btn primary"
              :disabled="committing || !commitMsg.trim() || !gitStatus?.is_git_repo"
              @click="commitStaged"
            >
              <Check :size="11" /> Commit
            </button>
          </div>
        </div>

        <div v-if="!workspaceRoot" class="git-empty">Open a RedM workspace folder to inspect Git changes.</div>
        <div v-else-if="gitStatus && !gitStatus.is_git_repo" class="git-empty">
          This folder is not a Git repository yet.
        </div>
        <div v-else class="git-files">
          <div v-if="gitStatus?.files.length === 0" class="git-empty">Working tree clean!</div>
          <div
            v-for="f in gitStatus?.files ?? []"
            :key="f.path"
            class="git-file"
            :class="{ active: selectedFile === f.path }"
            @click="selectDiffFile(f.path)"
          >
            <span class="gf-code" :class="{ staged: f.staged, untracked: f.untracked }">{{ f.code || '?' }}</span>
            <span class="gf-path" :title="f.path">{{ f.path }}</span>
            <button
              v-if="f.staged"
              class="gf-act"
              title="Unstage"
              @click.stop="toggleStage(f.path, true)"
            >
              <Minus :size="11" />
            </button>
            <button
              v-else
              class="gf-act"
              title="Stage"
              @click.stop="toggleStage(f.path, false)"
            >
              <Plus :size="11" />
            </button>
          </div>
        </div>

        <div v-if="gitStatus?.commits.length" class="git-history">
          <div class="gh-head"><History :size="11" /> Recent Commits</div>
          <div v-for="c in gitStatus.commits" :key="c.hash" class="gh-row">
            <span class="gh-hash">{{ c.hash }}</span>
            <span class="gh-sub" :title="c.subject">{{ c.subject }}</span>
            <span class="gh-date">{{ c.relative_date }}</span>
          </div>
        </div>
      </aside>

      <section class="git-diff-pane">
        <div class="gd-head">
          <span>{{ selectedFile || 'Unified Diff Preview' }}</span>
        </div>
        <div class="gd-lines">
          <div v-for="(ln, idx) in diffLines" :key="idx" class="gd-line" :class="ln.kind">
            {{ ln.text }}
          </div>
        </div>
      </section>
    </div>

    <!-- SUB-TAB 2: ESCROW VALIDATOR & RELEASE PACKAGER -->
    <div v-else class="gr-release">
      <div class="rel-top">
        <label class="rel-pick">
          <span>Target Resource / Folder</span>
          <select v-model="selectedTargetDir">
            <option v-for="opt in targetOptions" :key="opt.path" :value="opt.path">{{ opt.label }}</option>
          </select>
        </label>
        <button class="rel-btn" :disabled="auditing" @click="runAudit">
          <ShieldCheck :size="13" /> {{ auditing ? 'Scanning…' : 'Run Escrow & Secret Audit' }}
        </button>
        <button class="rel-btn primary" :disabled="packaging || !selectedTargetDir" @click="buildReleaseZip">
          <Package :size="13" /> {{ packaging ? 'Packaging…' : '1-Click Build Clean Release .zip' }}
        </button>
      </div>

      <div v-if="lastZip" class="zip-banner">
        <CheckCircle2 :size="15" class="ok" />
        <div>
          <strong>Release Zip Ready!</strong>
          <span>{{ lastZip.zip_path }} ({{ lastZip.files_included }} clean files · {{ (lastZip.size_bytes / 1024).toFixed(1) }} KB)</span>
        </div>
        <button class="sm-btn" @click="revealZip"><FolderOpen :size="12" /> Show in Explorer</button>
      </div>

      <div v-if="auditReport" class="rel-grid">
        <div class="score-card">
          <div class="score-ring" :class="auditReport.score >= 85 ? 'good' : auditReport.score >= 60 ? 'warn' : 'bad'">
            {{ auditReport.score }}
          </div>
          <div class="score-meta">
            <h3>{{ auditReport.resource_name }}</h3>
            <p>{{ auditReport.file_count }} scanned files · Tebex / Cfx Keymaster Readiness</p>
            <div class="score-pills">
              <span class="sp" :class="auditReport.has_fxmanifest ? 'ok' : 'bad'">fxmanifest.lua</span>
              <span class="sp" :class="auditReport.has_rdr3_warning ? 'ok' : 'bad'">rdr3_warning</span>
              <span class="sp" :class="auditReport.has_lua54 ? 'ok' : 'warn'">lua54 'yes'</span>
              <span class="sp" :class="auditReport.has_escrow_ignore ? 'ok' : 'warn'">escrow_ignore</span>
            </div>
          </div>
        </div>

        <div class="issues-card">
          <h4>Audit Findings ({{ auditReport.issues.length }})</h4>
          <div v-if="auditReport.issues.length === 0" class="ok-banner">
            <CheckCircle2 :size="15" /> Zero Escrow, Manifest, or Secret Leak issues! Ready to ship.
          </div>
          <button
            v-for="(iss, idx) in auditReport.issues"
            :key="idx"
            class="iss-row"
            :class="`sev-${iss.severity}`"
            @click="emit('open-file', iss.file_path, iss.line)"
          >
            <AlertCircle v-if="iss.severity === 'error'" :size="13" />
            <AlertTriangle v-else-if="iss.severity === 'warning'" :size="13" />
            <Info v-else :size="13" />
            <span class="iss-cat">{{ iss.category }}</span>
            <span class="iss-msg">{{ iss.message }}</span>
            <span class="iss-loc">{{ iss.file_path.split(/[\\/]/).pop() }}:{{ iss.line }}</span>
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.gr-shell {
  display: flex;
  flex-direction: column;
  height: 100%;
  background: var(--bg-0);
  color: var(--text-1);
}
.gr-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 8px 14px;
  background: var(--bg-1);
  border-bottom: 1px solid var(--border);
}
.gr-brand { display: flex; align-items: center; gap: 8px; }
.gr-ico { color: var(--accent); }
.gr-title { font-size: 13px; font-weight: 700; }
.gr-branch {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 11px;
  font-family: var(--font-mono);
  padding: 2px 7px;
  border-radius: 5px;
  background: rgba(52, 211, 153, 0.14);
  color: #34d399;
}
.gr-tabs { display: flex; gap: 6px; }
.gr-tabs button {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 5px 11px;
  border-radius: 7px;
  border: 1px solid var(--border);
  background: var(--bg-2);
  color: var(--text-2);
  font-size: 11.5px;
  font-weight: 600;
  cursor: pointer;
}
.gr-tabs button.active {
  background: rgba(235, 111, 108, 0.16);
  border-color: rgba(235, 111, 108, 0.45);
  color: var(--accent);
}

.gr-git {
  flex: 1;
  min-height: 0;
  display: flex;
}
.git-left {
  width: 340px;
  flex-shrink: 0;
  border-right: 1px solid var(--border);
  background: var(--bg-1);
  display: flex;
  flex-direction: column;
  min-height: 0;
}
.git-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 8px 10px;
  border-bottom: 1px solid var(--border);
  font-size: 12px;
}
.git-bar-actions { display: flex; gap: 5px; }
.git-commit-box {
  padding: 8px 10px;
  border-bottom: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.git-commit-box textarea {
  background: var(--bg-0);
  border: 1px solid var(--border);
  border-radius: 6px;
  color: var(--text-1);
  padding: 6px 8px;
  font-size: 11.5px;
  resize: none;
  outline: none;
}
.git-commit-actions { display: flex; justify-content: space-between; gap: 6px; }
.sm-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 4px 8px;
  border-radius: 6px;
  border: 1px solid var(--border);
  background: var(--bg-2);
  color: var(--text-1);
  font-size: 11px;
  font-weight: 600;
  cursor: pointer;
}
.sm-btn.primary { background: var(--accent); border-color: var(--accent); color: #140f0f; }
.sm-btn:disabled { opacity: 0.45; cursor: not-allowed; }
.git-files { flex: 1; overflow-y: auto; padding: 6px; }
.git-empty { padding: 14px; text-align: center; font-size: 11.5px; color: var(--text-3); }
.git-file {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 5px 7px;
  border-radius: 6px;
  cursor: pointer;
  font-size: 11.5px;
}
.git-file:hover { background: var(--bg-2); }
.git-file.active { background: rgba(235, 111, 108, 0.14); }
.gf-code {
  width: 22px;
  text-align: center;
  font-family: var(--font-mono);
  font-size: 10px;
  font-weight: 700;
  color: var(--gold);
}
.gf-code.staged { color: #34d399; }
.gf-code.untracked { color: #60a5fa; }
.gf-path { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-family: var(--font-mono); font-size: 11px; }
.gf-act {
  background: var(--bg-2);
  border: 1px solid var(--border);
  border-radius: 4px;
  color: var(--text-2);
  padding: 2px 4px;
  cursor: pointer;
}
.git-history {
  border-top: 1px solid var(--border);
  max-height: 185px;
  overflow-y: auto;
  padding: 6px 8px;
}
.gh-head {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: 10.5px;
  text-transform: uppercase;
  color: var(--text-3);
  margin-bottom: 5px;
}
.gh-row { display: flex; gap: 6px; font-size: 10.5px; padding: 3px 0; align-items: center; }
.gh-hash { font-family: var(--font-mono); color: var(--gold); }
.gh-sub { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.gh-date { color: var(--text-3); font-size: 10px; }

.git-diff-pane { flex: 1; min-width: 0; display: flex; flex-direction: column; }
.gd-head {
  padding: 8px 12px;
  background: var(--bg-1);
  border-bottom: 1px solid var(--border);
  font-family: var(--font-mono);
  font-size: 11.5px;
  color: var(--text-2);
}
.gd-lines {
  flex: 1;
  overflow: auto;
  padding: 10px 0;
  font-family: var(--font-mono);
  font-size: 12px;
  line-height: 1.5;
  background: #100d0d;
}
.gd-line { padding: 0 14px; white-space: pre; }
.gd-line.add { background: rgba(52, 211, 153, 0.13); color: #86efac; }
.gd-line.del { background: rgba(239, 68, 68, 0.14); color: #fca5a5; }
.gd-line.hunk { background: rgba(96, 165, 250, 0.12); color: #93c5fd; }

/* Release & Escrow */
.gr-release {
  flex: 1;
  overflow-y: auto;
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.rel-top { display: flex; align-items: flex-end; gap: 10px; flex-wrap: wrap; }
.rel-pick { display: flex; flex-direction: column; gap: 4px; flex: 1; min-width: 260px; }
.rel-pick span { font-size: 11px; color: var(--text-3); }
.rel-pick select {
  background: var(--bg-1);
  border: 1px solid var(--border);
  border-radius: 7px;
  color: var(--text-1);
  padding: 7px 10px;
  font-size: 12px;
}
.rel-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 8px 13px;
  border-radius: 7px;
  border: 1px solid var(--border);
  background: var(--bg-2);
  color: var(--text-1);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}
.rel-btn.primary { background: var(--accent); border-color: var(--accent); color: #140f0f; }
.zip-banner {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 14px;
  border-radius: 8px;
  background: rgba(52, 211, 153, 0.12);
  border: 1px solid rgba(52, 211, 153, 0.35);
}
.zip-banner strong { display: block; font-size: 12.5px; }
.zip-banner span { font-size: 11px; font-family: var(--font-mono); color: var(--text-2); }
.zip-banner .sm-btn { margin-left: auto; }
.ok { color: #34d399; }

.rel-grid { display: flex; flex-direction: column; gap: 14px; }
.score-card {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 16px;
  border-radius: 10px;
  background: var(--bg-1);
  border: 1px solid var(--border);
}
.score-ring {
  width: 64px;
  height: 64px;
  border-radius: 50%;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 22px;
  font-weight: 800;
  border: 4px solid #34d399;
  color: #34d399;
  flex-shrink: 0;
}
.score-ring.warn { border-color: #f59e0b; color: #f59e0b; }
.score-ring.bad { border-color: #ef4444; color: #ef4444; }
.score-meta h3 { margin: 0; font-size: 16px; font-family: var(--font-mono); }
.score-meta p { margin: 3px 0 8px; font-size: 11.5px; color: var(--text-3); }
.score-pills { display: flex; gap: 6px; flex-wrap: wrap; }
.sp {
  font-size: 10.5px;
  font-family: var(--font-mono);
  padding: 2px 8px;
  border-radius: 5px;
}
.sp.ok { background: rgba(52, 211, 153, 0.14); color: #34d399; }
.sp.warn { background: rgba(245, 158, 11, 0.15); color: #f59e0b; }
.sp.bad { background: rgba(239, 68, 68, 0.16); color: #f87171; }

.issues-card {
  padding: 14px;
  border-radius: 10px;
  background: var(--bg-1);
  border: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.issues-card h4 { margin: 0 0 6px; font-size: 12px; color: var(--text-2); }
.ok-banner {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 12px;
  border-radius: 7px;
  background: rgba(52, 211, 153, 0.12);
  color: #34d399;
  font-size: 12px;
}
.iss-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 10px;
  border-radius: 7px;
  border: 1px solid var(--border);
  background: var(--bg-2);
  color: var(--text-1);
  font-size: 11.5px;
  text-align: left;
  cursor: pointer;
}
.iss-row:hover { border-color: var(--accent); }
.iss-row.sev-error { border-left: 3px solid #ef4444; }
.iss-row.sev-warning { border-left: 3px solid #f59e0b; }
.iss-row.sev-info { border-left: 3px solid #60a5fa; }
.iss-cat {
  font-size: 10px;
  text-transform: uppercase;
  font-family: var(--font-mono);
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--bg-0);
  color: var(--gold);
}
.iss-msg { flex: 1; }
.iss-loc { font-family: var(--font-mono); font-size: 10.5px; color: var(--text-3); }
.spin { animation: spin 1s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }
</style>
