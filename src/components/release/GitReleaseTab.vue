<script setup lang="ts">
import StartupReview from './StartupReview.vue'
import { computed, nextTick, onMounted, ref, watch } from 'vue';
import {
  GitFork,
  FolderGit2,
  GitBranch,
  RefreshCw,
  Check,
  X,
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
  Github,
  ArrowUp,
  ArrowDown,
  ExternalLink,
} from 'lucide-vue-next';
import {
  backend,
  friendlyError,
  gitRemoteState,
  isTauriRuntime,
  markRemoteMine,
  type GitFileChange,
  type GitSetupInfo,
  type GitStatusSummary,
  type ScriptRepoList,
  type PackageZipResult,
  type ReleaseAuditReport,
  type ResourceInfo,
} from '@/composables/useBackend';
import {
  activeModelConfigured,
  activeModelId,
  activeProviderId,
  agentConfig,
  refreshAgentHealth,
  slmStatus,
} from '@/composables/useAgentConfig';

const props = defineProps<{
  workspaceRoot: string | null;
  resources: ResourceInfo[];
  preferredTarget?:string|null
  changedPaths?:string[]
  dirtyPaths?:string[]
}>();

const emit = defineEmits<{
  (e: 'open-file', path: string, line?: number): void;
  (e: 'toast', msg: string): void;
  /** A pull from GitHub finished, so files on disk may differ from what is open in tabs. */
  (e: 'pulled'): void;
  /** Open this folder (a script) as its own workspace, on the GitHub setup page. */
  (e: 'open-workspace', path: string): void;
}>();

export type GitView = 'git' | 'release' | 'setup' | 'scripts';
// Which view is showing. Parents can bind it (v-model:view) to deep-link straight to GitHub setup.
const activeSubTab = defineModel<GitView>('view', { default: 'git' });

// ---------- Visual Git ----------
const gitLoading = ref(false);
const gitStatus = ref<GitStatusSummary | null>(null);
const selectedFile = ref<string | null>(null);
const diffText = ref('');
const diffError = ref<string | null>(null);
const commitMsg = ref('');
const committing = ref(false);
const draftingMsg = ref(false);
// Why "Draft with Scout" did not write a message. Shown under the box until the next try.
const draftNote = ref<string | null>(null);

// ---------- Git & GitHub setup ----------
type SetupStep = 'init' | 'identity' | 'remote' | 'push' | 'pull' | 'makeown' | 'untrack';
const desktop = isTauriRuntime();
const setup = ref<GitSetupInfo | null>(null);
const setupBusy = ref<SetupStep | null>(null);
const idName = ref('');
const idEmail = ref('');
const remoteInput = ref('');

const SETUP_FAILED: Record<SetupStep, string> = {
  init: 'Could not start tracking this folder.',
  identity: 'Could not save your name and email.',
  remote: 'Could not connect to that repository.',
  push: 'Could not push to GitHub.',
  pull: 'Could not pull from GitHub.',
  makeown: 'Could not make this folder your own.',
  untrack: "Could not stop your server's repository from tracking this script.",
};

function baseName(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}

async function loadSetup() {
  if (!props.workspaceRoot || !desktop) {
    setup.value = null;
    return;
  }
  try {
    const info = await backend.gitSetupInfo(props.workspaceRoot);
    setup.value = info;
    if (!idName.value) idName.value = info.user_name;
    if (!idEmail.value) idEmail.value = info.user_email;
    // Only a real repository address of the user's own is worth showing as the starting value.
    if (!remoteInput.value && gitRemoteState(info, props.workspaceRoot).connected) remoteInput.value = info.remote_url;
  } catch (err) {
    emit('toast', `Could not check how Git is set up for this folder. ${friendlyError(err)}`);
  }
}

const identityDone = computed(() => Boolean(setup.value?.user_name && setup.value?.user_email));
const identityChanged = computed(
  () => idName.value.trim() !== (setup.value?.user_name ?? '') || idEmail.value.trim() !== (setup.value?.user_email ?? '')
);
// Bumped when the user says "It's Actually Mine", so the shared state below is read again.
const mineMarks = ref(0);
const remoteState = computed(() => {
  void mineMarks.value;
  return gitRemoteState(setup.value, props.workspaceRoot);
});
/** Connected to a real repository of the user's own, so Push and Pull can work. */
const remoteDone = computed(() => remoteState.value.connected);
/** Connected to someone else's repository (a copy of Cfx's or a framework's). */
const foreignActive = computed(() => remoteState.value.foreign);
/** Part of a repository whose top is a folder above this one (a script inside the server's repository). */
const insideOtherRepo = computed(() => Boolean(setup.value?.is_git_repo && !setup.value.workspace_is_repo_root));
/** This folder has its own history, but the repository around it still tracks it. */
const enclosingTracks = computed(() =>
  Boolean(setup.value?.workspace_is_repo_root && setup.value.enclosing_repo && !setup.value.enclosing_repo_ignores)
);
const remoteChanged = computed(() => remoteInput.value.trim() !== (setup.value?.remote_url ?? ''));
const setupComplete = computed(() =>
  Boolean(setup.value?.git_installed && setup.value.is_git_repo && identityDone.value && remoteDone.value)
);
/** "owner/repo" of the connected repository. */
const repoShortName = computed(() => remoteState.value.shortName || setup.value?.remote_url || '');
const folderName = computed(() => (props.workspaceRoot ? baseName(props.workspaceRoot) : ''));
const foreignSentence = computed(() =>
  insideOtherRepo.value
    ? `This folder is inside a copy of ${remoteState.value.foreignName}. You can't publish your changes there.`
    : `This folder is a copy of ${remoteState.value.foreignName}. You can't publish your changes there.`
);
const untrackSentence = (name: string) =>
  `Your server's repository will stop tracking ${name}; the script keeps its own history.`;
const repoWebUrl = computed(() => {
  const url = setup.value?.remote_url ?? '';
  if (url.startsWith('https://')) return url.replace(/\.git$/, '');
  const m = url.match(/^git@([^:]+):(.+?)(?:\.git)?$/);
  return m ? `https://${m[1]}/${m[2]}` : '';
});

async function runSetupStep(step: SetupStep, work: (root: string) => Promise<string>) {
  if (!props.workspaceRoot || setupBusy.value) return;
  setupBusy.value = step;
  try {
    emit('toast', await work(props.workspaceRoot));
  } catch (err) {
    emit('toast', `${SETUP_FAILED[step]} ${friendlyError(err)}`);
  } finally {
    setupBusy.value = null;
    await loadGit();
  }
}

const startTracking = () =>
  runSetupStep('init', async (root) => {
    await backend.gitInit(root);
    return 'Git is now tracking this folder.';
  });
const saveIdentity = () =>
  runSetupStep('identity', async (root) => {
    await backend.gitSetIdentity(root, idName.value, idEmail.value);
    return 'Saved your name and email for commits in this folder.';
  });
const connectRemote = () =>
  runSetupStep('remote', async (root) => {
    remoteInput.value = await backend.gitSetRemote(root, remoteInput.value);
    return 'Connected to your GitHub repository.';
  });
const pushToGithub = () => runSetupStep('push', (root) => backend.gitPush(root));
const pullFromGithub = () =>
  runSetupStep('pull', async (root) => {
    const msg = await backend.gitPull(root);
    // Files on disk may have changed. The parent re-reads what it has open.
    emit('pulled');
    return msg;
  });

// ---------- Someone else's repository: make it your own, or one repository per script ----------
const remoteInputEl = ref<HTMLInputElement | null>(null);
/** Which "stop tracking in the server" question is open: a script path, or this folder. */
const confirmUntrack = ref<string | null>(null);

const makeItYourOwn = () =>
  runSetupStep('makeown', async (root) => {
    await backend.gitMakeOwn(root);
    remoteInput.value = '';
    activeSubTab.value = 'setup';
    await loadSetup();
    await nextTick();
    remoteInputEl.value?.focus();
    return "Done. Their history stays here, so you can still get their updates. Now connect your own repository.";
  });

function markItsMine() {
  if (!props.workspaceRoot || !setup.value?.remote_url) return;
  markRemoteMine(props.workspaceRoot, setup.value.remote_url);
  mineMarks.value++;
  if (!remoteInput.value) remoteInput.value = setup.value.remote_url;
}

/** A name GitHub accepts for a new repository, from this folder's name. */
const suggestedRepoName = computed(
  () => folderName.value.replace(/[^A-Za-z0-9._-]+/g, '-').replace(/^[-.]+|-+$/g, '') || 'my-redm-server'
);
function createOnGithub() {
  void backend.openExternal(
    `https://github.com/new?name=${encodeURIComponent(suggestedRepoName.value)}&visibility=private`
  );
}

/** Give a folder inside the server's repository its own history: leave it out of the server's, then start one here. */
const startOwnHistory = () =>
  runSetupStep('init', async (root) => {
    const left = await backend.gitIgnoreInParentRepo(root);
    await backend.gitInit(root);
    confirmUntrack.value = null;
    return `${left} ${baseName(root)} now has its own history.`;
  });

const untrackThisFolder = () =>
  runSetupStep('untrack', async (root) => {
    const msg = await backend.gitIgnoreInParentRepo(root);
    confirmUntrack.value = null;
    return msg;
  });

// The list of scripts and their repositories.
const scriptList = ref<ScriptRepoList | null>(null);
const scriptsLoading = ref(false);
const scriptsError = ref<string | null>(null);
const scriptsHeading = ref<HTMLElement | null>(null);

async function loadScripts() {
  if (!props.workspaceRoot || !desktop) return;
  scriptsLoading.value = true;
  scriptsError.value = null;
  try {
    scriptList.value = await backend.gitListScripts(props.workspaceRoot);
  } catch (err) {
    scriptList.value = null;
    scriptsError.value = `Could not list the scripts in this folder. ${friendlyError(err)}`;
  } finally {
    scriptsLoading.value = false;
  }
}

async function showScripts() {
  activeSubTab.value = 'scripts';
  await nextTick();
  scriptsHeading.value?.focus();
}

function openScriptRepo(path: string) {
  emit('open-workspace', path);
}

async function untrackScript(path: string, name: string) {
  if (setupBusy.value) return;
  setupBusy.value = 'untrack';
  try {
    emit('toast', await backend.gitIgnoreInParentRepo(path));
    confirmUntrack.value = null;
  } catch (err) {
    emit('toast', `Could not stop your server's repository from tracking ${name}. ${friendlyError(err)}`);
  } finally {
    setupBusy.value = null;
    await loadScripts();
  }
}

/** Puts keyboard focus on the first button of a question as soon as it shows. */
const vFocusFirst = {
  mounted: (el: HTMLElement) => el.querySelector<HTMLButtonElement>('button')?.focus(),
};

watch(
  () => activeSubTab.value === 'scripts' && props.workspaceRoot,
  (show) => {
    if (show) void loadScripts();
  },
  { immediate: true }
);

async function loadGit() {
  if (!props.workspaceRoot) {
    gitStatus.value = null;
    setup.value = null;
    return;
  }
  gitLoading.value = true;
  void loadSetup();
  try {
    gitStatus.value = await backend.gitStatus(props.workspaceRoot);
    const files = gitStatus.value.files;
    const current = selectedFile.value;
    if (current && files.some((f) => f.path === current)) {
      await selectDiffFile(current);
    } else if (files.length > 0) {
      await selectDiffFile(files[0].path);
    } else {
      selectedFile.value = null;
      diffText.value = '';
      diffError.value = null;
    }
  } catch (err) {
    emit('toast', `Could not read the Git status of this folder. ${friendlyError(err)}`);
  } finally {
    gitLoading.value = false;
  }
}

async function selectDiffFile(relPath: string) {
  if (!props.workspaceRoot) return;
  selectedFile.value = relPath;
  diffError.value = null;
  try {
    const text = await backend.gitDiff(props.workspaceRoot, relPath);
    if (selectedFile.value !== relPath) return; // another file was picked while this loaded
    diffText.value = text;
  } catch (err) {
    if (selectedFile.value !== relPath) return;
    diffText.value = '';
    diffError.value = `Could not show the changes in ${baseName(relPath)}. ${friendlyError(err)}`;
  }
}

async function toggleStage(relPath: string, unstage: boolean) {
  if (!props.workspaceRoot) return;
  try {
    await backend.gitStage(props.workspaceRoot, relPath, unstage);
    await loadGit();
  } catch (err) {
    const what = unstage
      ? `Could not take ${baseName(relPath)} out of the next commit.`
      : `Could not add ${baseName(relPath)} to the next commit.`;
    emit('toast', `${what} ${friendlyError(err)}`);
  }
}

async function stageAll() {
  if (!props.workspaceRoot) return;
  try {
    await backend.gitStage(props.workspaceRoot, '.', false);
    await loadGit();
    emit('toast', 'Every change will be in the next commit.');
  } catch (err) {
    emit('toast', `Could not add every change to the next commit. ${friendlyError(err)}`);
  }
}

const commitHint = computed(() => {
  if (!gitStatus.value?.is_git_repo) return 'Set up Git for this folder first';
  if (!commitMsg.value.trim()) return 'Describe what you changed first';
  return 'Save the staged changes as a commit';
});

async function commitStaged() {
  if (!props.workspaceRoot || !commitMsg.value.trim()) return;
  if (gitStatus.value && !gitStatus.value.files.some((f) => f.staged)) {
    emit('toast', 'Nothing is staged yet. Press Stage All, or the plus next to a file.');
    return;
  }
  committing.value = true;
  try {
    await backend.gitCommit(props.workspaceRoot, commitMsg.value.trim());
    commitMsg.value = '';
    draftNote.value = null;
    await loadGit();
    emit('toast', remoteDone.value ? 'Committed. Push to send it to GitHub.' : 'Committed.');
  } catch (err) {
    emit('toast', `Could not commit. ${friendlyError(err)}`);
  } finally {
    committing.value = false;
  }
}

async function draftAiCommitMessage() {
  if (!props.workspaceRoot || draftingMsg.value) return;
  draftNote.value = null;
  if (!gitStatus.value?.files.length) {
    draftNote.value = 'There are no changes to describe yet.';
    return;
  }
  draftingMsg.value = true;
  try {
    // Nothing else may have asked yet whether the built-in model is installed.
    if (agentConfig.mode === 'slm' && slmStatus.value === null) {
      await refreshAgentHealth().catch(() => {});
    }
    if (!activeModelConfigured.value) {
      draftNote.value = 'Scout needs a model to draft this. Set one up in Settings, then Models.';
      return;
    }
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
    const drafted = res.reply.trim().split('\n')[0].replace(/^[`"'*]+|[`"'*]+$/g, '').trim();
    if (drafted) commitMsg.value = drafted;
    else draftNote.value = 'Scout did not suggest a message this time. Try again, or write your own.';
  } catch (err) {
    // No made-up message: the box stays as the user left it.
    draftNote.value =
      agentConfig.mode === 'slm'
        ? `Scout could not draft a message. Check that the built-in model is started in Settings, then Models. ${friendlyError(err)}`
        : `Scout could not draft a message. ${friendlyError(err)}`;
  } finally {
    draftingMsg.value = false;
  }
}

// ---------- What the status letters mean ----------
const STATUS_WORDS: Record<string, string> = {
  D: 'Deleted',
  R: 'Renamed',
  A: 'Added',
  C: 'Copied',
  M: 'Modified',
  T: 'File type changed',
};

function statusWord(f: GitFileChange): string {
  if (f.untracked) return 'Untracked (a new file)';
  const code = f.code.toUpperCase();
  if (code.includes('U') || code === 'AA' || code === 'DD') return 'Merge conflict';
  for (const letter of ['D', 'R', 'A', 'C', 'M', 'T']) {
    if (code.includes(letter)) return STATUS_WORDS[letter];
  }
  return 'Changed';
}

function statusLabel(f: GitFileChange): string {
  const staging =
    f.staged && f.unstaged
      ? 'Partly staged for the next commit'
      : f.staged
        ? 'Staged for the next commit'
        : 'Not staged yet';
  return `${statusWord(f)}. ${staging}.`;
}

// The backend sends this sentence when there is nothing to compare.
const NO_DIFF_TEXT = 'No diff changes for selection.';
const hasDiff = computed(() => {
  const text = diffText.value.trim();
  return text !== '' && text !== NO_DIFF_TEXT;
});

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
      label: `Whole folder (${baseName(props.workspaceRoot)})`,
      path: props.workspaceRoot,
    });
  }
  for (const r of props.resources) {
    if(!opts.some(o=>o.path===r.path))opts.push({ label: r.name, path: r.path });
  }
  return opts;
});

const normal=(s:string)=>s.toLowerCase().replace(/\\/g,'/').replace(/\/+$/,'')
const affected=(paths:string[]|undefined)=>paths?.some(p=>normal(p)===normal(selectedTargetDir.value)||normal(p).startsWith(normal(selectedTargetDir.value)+'/'))
const unsaved=computed(()=>affected(props.dirtyPaths))
const changed=ref(false)
let runId=0
function expire(disk=false){
  ++runId
  auditReport.value=null
  lastZip.value=null
  auditing.value=false
  changed.value=disk
}
watch(()=>props.preferredTarget,preferred=>{
  const match=preferred && targetOptions.value.find(o=>normal(o.path)===normal(preferred))
  if(match)selectedTargetDir.value=match.path
})
watch(targetOptions,opts=>{
  if(!opts.some(o=>o.path===selectedTargetDir.value)){
    selectedTargetDir.value=opts.find(o=>props.preferredTarget&&normal(o.path)===normal(props.preferredTarget))?.path ??
      opts.find(o=>o.path!==props.workspaceRoot)?.path ?? opts[0]?.path ?? ''
  }
},{immediate:true})
watch(selectedTargetDir,()=>{expire();if(activeSubTab.value==='release')void runAudit()},{flush:'sync'})
watch(()=>props.changedPaths,paths=>{if(affected(paths))expire(true)},{flush:'sync'})
watch(unsaved,()=>expire(true),{flush:'sync'})

async function runAudit() {
  const target = selectedTargetDir.value
  if (!target || unsaved.value) return
  expire()
  const id = runId
  auditing.value = true;
  try {
    const report = await backend.auditRelease(target);
    if(id===runId && selectedTargetDir.value===target && normal(report.target_dir)===normal(target))auditReport.value=report
  } catch (err) {
    if(id===runId)emit('toast', `Could not check ${baseName(target)}. ${friendlyError(err)}`);
  } finally {
    if(id===runId)auditing.value=false
  }
}

async function buildReleaseZip() {
  const target = selectedTargetDir.value
  const digest = auditReport.value?.digest
  if (!target||!digest||unsaved.value||packaging.value) return
  const id=runId
  packaging.value = true;
  try {
    const archive = await backend.packageResourceZip(target,digest);
    if(archive.digest!==digest)throw new Error('Archive does not match the package check.')
    if(id!==runId)return
    // The resource-scoped status banner is cleared on target or content changes.
    lastZip.value=archive
  } catch (err) {
    if(id===runId){expire(true);emit('toast', `Could not create the zip. ${friendlyError(err)}`)}
  } finally {
    packaging.value = false;
  }
}

async function revealZip() {
  if (!lastZip.value) return;
  try {
    await backend.revealInExplorer(lastZip.value.zip_path);
  } catch (err) {
    emit('toast', `Could not show the zip in File Explorer. ${friendlyError(err)}`);
  }
}

function fileCount(n: number): string {
  return `${n} ${n === 1 ? 'file' : 'files'}`;
}

/** A size in the unit that reads best: bytes, KB or MB. */
function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} bytes`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(kb < 10 ? 1 : 0)} KB`;
  return `${(kb / 1024).toFixed(1)} MB`;
}

/** Words for the score ring, so its meaning does not rest on colour. The colour steps are 85 and 60. */
const scoreVerdict = computed(() => {
  const report = auditReport.value;
  if (!report) return { tone: 'bad', label: '' };
  const tone = report.score >= 85 ? 'good' : report.score >= 60 ? 'warn' : 'bad';
  const label =
    report.issues.length === 0
      ? report.digest ? 'Package files checked' : 'Sample score'
      : tone === 'good'
        ? 'Review package notes'
        : tone === 'warn'
          ? 'Needs attention'
          : 'Not ready yet';
  return { tone, label };
});

const auditChecks = computed(() => {
  const r = auditReport.value;
  if (!r) return [];
  return [
    {
      ok: r.has_fxmanifest,
      missTone: 'bad',
      label: 'fxmanifest.lua',
      help: 'Every resource needs an fxmanifest.lua file.',
    },
    {
      ok: r.has_rdr3_warning,
      missTone: 'bad',
      label: 'RedM warning line',
      help: 'RedM will not load a resource without the rdr3_warning line in fxmanifest.lua.',
    },
    {
      ok: r.has_lua54,
      missTone: 'warn',
      label: 'Lua 5.4',
      help: "The line lua54 'yes' in fxmanifest.lua. Cfx escrow needs it.",
    },
    {
      ok: r.has_escrow_ignore,
      missTone: 'warn',
      label: 'escrow_ignore',
      help: 'The escrow_ignore list in fxmanifest.lua names the files buyers can still edit, such as config.lua.',
    },
  ];
});

const SEVERITY_WORDS: Record<string, string> = { error: 'Error', warning: 'Warning', info: 'Tip' };
const CATEGORY_WORDS: Record<string, string> = {
  escrow: 'Escrow',
  secret: 'Secret',
  manifest: 'Manifest',
  hygiene: 'Cleanup',
};

watch(
  () => props.workspaceRoot,
  () => {
    // A different folder has its own name, email and repository: start the forms from its values.
    idName.value = '';
    idEmail.value = '';
    remoteInput.value = '';
    confirmUntrack.value = null;
    scriptList.value = null;
    void loadGit();
  }
);
onMounted(() => {
  loadGit();
  if (activeSubTab.value === 'release' && selectedTargetDir.value) void runAudit();
});
</script>

<template>
  <div class="gr-shell">
    <header class="gr-header">
      <div class="gr-brand">
        <GitBranch :size="15" class="gr-ico" aria-hidden="true" />
        <span class="gr-title">Git &amp; Release</span>
        <span v-if="gitStatus?.is_git_repo" class="gr-branch" title="Current branch">
          <GitBranch :size="11" aria-hidden="true" /> {{ gitStatus.branch }}
        </span>
        <!-- Sync lives next to the branch once a GitHub repository is connected -->
        <template v-if="remoteDone">
          <button
            type="button"
            class="sm-btn"
            :disabled="setupBusy !== null"
            title="Get the latest commits from GitHub"
            @click="pullFromGithub"
          >
            <ArrowDown :size="11" aria-hidden="true" /> {{ setupBusy === 'pull' ? 'Pulling…' : 'Pull' }}
            <span v-if="setup?.behind" class="sync-count" :title="`${setup.behind} to pull`">{{ setup.behind }}</span>
          </button>
          <button
            type="button"
            class="sm-btn"
            :class="{ primary: (setup?.ahead ?? 0) > 0 || (setup?.has_commits && !setup?.has_upstream) }"
            :disabled="setupBusy !== null"
            title="Send your commits to GitHub"
            @click="pushToGithub"
          >
            <ArrowUp :size="11" aria-hidden="true" /> {{ setupBusy === 'push' ? 'Pushing…' : 'Push' }}
            <span v-if="setup?.ahead" class="sync-count" :title="`${setup.ahead} to push`">{{ setup.ahead }}</span>
          </button>
        </template>
      </div>
      <div class="gr-tabs" role="group" aria-label="Git and release pages">
        <button
          type="button"
          :class="{ active: activeSubTab === 'git' }"
          :aria-pressed="activeSubTab === 'git'"
          @click="activeSubTab = 'git'"
        >
          <GitBranch :size="12" aria-hidden="true" /> Changes ({{ gitStatus?.files.length ?? 0 }})
        </button>
        <button
          type="button"
          :class="{ active: activeSubTab === 'release' }"
          :aria-pressed="activeSubTab === 'release'"
          @click="activeSubTab = 'release'; if (!auditReport) runAudit()"
        >
          <Package :size="12" aria-hidden="true" /> Package a Release
        </button>
        <button
          type="button"
          :class="{ active: activeSubTab === 'setup' || activeSubTab === 'scripts' }"
          :aria-pressed="activeSubTab === 'setup' || activeSubTab === 'scripts'"
          :title="setupComplete ? `Connected to ${repoShortName}` : 'Set up Git and connect this folder to GitHub'"
          @click="activeSubTab = 'setup'"
        >
          <Github :size="12" aria-hidden="true" />
          <span class="tab-name">{{ setupComplete ? repoShortName : 'Connect GitHub' }}</span>
          <span class="setup-dot" :class="{ ok: setupComplete }" aria-hidden="true"></span>
          <span class="sr-only">{{ setupComplete ? 'Connected' : 'Not connected yet' }}</span>
        </button>
      </div>
    </header>

    <!-- Someone else's repository: say so plainly and offer the two ways out -->
    <div v-if="foreignActive && activeSubTab !== 'release'" class="gr-foreign" role="status">
      <GitFork :size="15" class="gf-ico" aria-hidden="true" />
      <p :title="foreignSentence">{{ foreignSentence }}</p>
      <div class="gr-foreign-actions">
        <template v-if="insideOtherRepo">
          <button
            type="button"
            class="sm-btn primary"
            :disabled="setupBusy !== null"
            @click="activeSubTab = 'setup'; confirmUntrack = workspaceRoot"
          >
            Give It Its Own History
          </button>
        </template>
        <template v-else>
          <button type="button" class="sm-btn primary" :disabled="setupBusy !== null" @click="makeItYourOwn">
            {{ setupBusy === 'makeown' ? 'Working…' : 'Make It Your Own' }}
          </button>
          <button type="button" class="sm-btn" @click="showScripts">One Repository per Script</button>
        </template>
        <button
          type="button"
          class="link-btn"
          title="Hide this warning: the repository really is yours"
          @click="markItsMine"
        >
          It's Actually Mine
        </button>
      </div>
    </div>

    <!-- SUB-TAB 1: VISUAL GIT -->
    <div v-if="activeSubTab === 'git'" class="gr-git">
      <aside class="git-left">
        <div class="git-bar">
          <strong>Changes</strong>
          <div class="git-bar-actions">
            <button type="button" class="sm-btn" title="Include every change in the next commit" @click="stageAll">
              <Plus :size="11" aria-hidden="true" /> Stage All
            </button>
            <button
              type="button"
              class="sm-btn"
              title="Refresh the list of changes"
              aria-label="Refresh the list of changes"
              :aria-busy="gitLoading"
              @click="loadGit"
            >
              <RefreshCw :size="11" :class="{ spin: gitLoading }" aria-hidden="true" />
            </button>
          </div>
        </div>

        <div class="git-commit-box">
          <textarea
            v-model="commitMsg"
            rows="2"
            aria-label="Commit message"
            placeholder="Describe what you changed"
          ></textarea>
          <div class="git-commit-actions">
            <button
              type="button"
              class="sm-btn"
              :disabled="draftingMsg || !gitStatus?.is_git_repo"
              :aria-busy="draftingMsg"
              title="Scout reads your changes and writes a commit message for you to check"
              @click="draftAiCommitMessage"
            >
              <Sparkles :size="11" aria-hidden="true" /> {{ draftingMsg ? 'Drafting…' : 'Draft with Scout' }}
            </button>
            <button
              type="button"
              class="sm-btn primary"
              :disabled="committing || !commitMsg.trim() || !gitStatus?.is_git_repo"
              :title="commitHint"
              @click="commitStaged"
            >
              <Check :size="11" aria-hidden="true" /> {{ committing ? 'Committing…' : 'Commit' }}
            </button>
          </div>
          <p v-if="draftNote" class="draft-note" role="status">{{ draftNote }}</p>
        </div>

        <div v-if="!workspaceRoot" class="git-empty">Open a folder to see what you've changed.</div>
        <div v-else-if="gitStatus && !gitStatus.is_git_repo" class="git-empty">
          <p>Git isn't tracking this folder yet, so there's no history to show.</p>
          <button type="button" class="sm-btn primary" @click="activeSubTab = 'setup'">
            <Github :size="11" aria-hidden="true" /> Set Up Git &amp; GitHub
          </button>
        </div>
        <div v-else class="git-files">
          <button v-if="setup && !remoteDone && !foreignActive" type="button" class="git-hint" @click="activeSubTab = 'setup'">
            <Github :size="12" aria-hidden="true" />
            <span>Not on GitHub yet. Your commits only live on this PC.</span>
            <strong>Connect</strong>
          </button>
          <div v-if="gitStatus?.files.length === 0" class="git-empty">Nothing to commit. Everything is saved in Git.</div>
          <div
            v-for="f in gitStatus?.files ?? []"
            :key="f.path"
            class="git-file"
            :class="{ active: selectedFile === f.path }"
          >
            <button
              type="button"
              class="gf-main"
              :aria-current="selectedFile === f.path ? 'true' : undefined"
              @click="selectDiffFile(f.path)"
            >
              <span
                class="gf-code"
                :class="{ staged: f.staged, untracked: f.untracked }"
                :title="statusLabel(f)"
                aria-hidden="true"
              >
                {{ f.code || '?' }}
              </span>
              <span class="sr-only">{{ statusLabel(f) }}</span>
              <span class="gf-path" :title="f.path">{{ f.path }}</span>
              <Check v-if="f.staged" :size="11" class="gf-staged" aria-hidden="true" />
            </button>
            <button
              v-if="f.staged"
              type="button"
              class="gf-act"
              title="Unstage: leave this file out of the next commit"
              :aria-label="`Unstage ${f.path}`"
              @click="toggleStage(f.path, true)"
            >
              <Minus :size="11" aria-hidden="true" />
            </button>
            <button
              v-else
              type="button"
              class="gf-act"
              title="Stage: include this file in the next commit"
              :aria-label="`Stage ${f.path}`"
              @click="toggleStage(f.path, false)"
            >
              <Plus :size="11" aria-hidden="true" />
            </button>
          </div>
        </div>

        <div v-if="gitStatus?.commits.length" class="git-history">
          <div class="gh-head"><History :size="11" aria-hidden="true" /> Recent commits</div>
          <div v-for="c in gitStatus.commits" :key="c.hash" class="gh-row">
            <span class="gh-hash">{{ c.hash }}</span>
            <span class="gh-sub" :title="c.subject">{{ c.subject }}</span>
            <span class="gh-date">{{ c.relative_date }}</span>
          </div>
        </div>
      </aside>

      <section class="git-diff-pane" aria-label="Changes in the selected file">
        <div class="gd-head">
          <span :title="selectedFile || undefined">{{ selectedFile || 'Pick a changed file to see what changed' }}</span>
        </div>
        <div v-if="diffError" class="gd-empty" role="alert">{{ diffError }}</div>
        <div v-else-if="selectedFile && !hasDiff" class="gd-empty">
          There are no line-by-line changes to show for this file.
        </div>
        <div v-else class="gd-lines">
          <div v-for="(ln, idx) in diffLines" :key="idx" class="gd-line" :class="ln.kind">
            {{ ln.text }}
          </div>
        </div>
      </section>
    </div>

    <!-- SUB-TAB 3: GIT & GITHUB SETUP — a checklist that always shows what is done and the one next thing to do -->
    <div v-else-if="activeSubTab === 'setup'" class="gr-setup">
      <div class="su-col">
        <header class="su-head">
          <h2>Connect this folder to GitHub</h2>
          <p>
            Back up your work and share it with your team. Scout uses the Git that's already on your PC.
            It never sees or stores your GitHub password or token.
          </p>
        </header>

        <div v-if="!desktop" class="su-note">Git runs inside the Scout IDE desktop app. Open this page there to finish setup.</div>
        <div v-else-if="!workspaceRoot" class="su-note">Open a folder first. Git works on the folder you have open.</div>

        <ol class="su-steps" :class="{ locked: !setup }">
          <li class="su-step" :class="{ done: setup?.git_installed }">
            <span class="su-mark">
              <Check v-if="setup?.git_installed" :size="12" aria-label="Done" /><template v-else>1</template>
            </span>
            <div class="su-body">
              <strong>Git on this PC</strong>
              <span v-if="setup?.git_installed">Found Git {{ setup.git_version }}.</span>
              <span v-else>Scout needs Git installed. Install it, then come back and press Check Again.</span>
            </div>
            <div v-if="setup && !setup.git_installed" class="su-actions">
              <button type="button" class="sm-btn" @click="backend.openExternal('https://git-scm.com/downloads')">
                <ExternalLink :size="11" aria-hidden="true" /> Get Git
              </button>
              <button type="button" class="sm-btn" @click="loadGit">
                <RefreshCw :size="11" aria-hidden="true" /> Check Again
              </button>
            </div>
          </li>

          <li
            class="su-step"
            :class="{ done: setup?.is_git_repo && !insideOtherRepo, stacked: insideOtherRepo || enclosingTracks }"
          >
            <span class="su-mark">
              <Check v-if="setup?.is_git_repo && !insideOtherRepo" :size="12" aria-label="Done" /><template v-else>2</template>
            </span>
            <div class="su-body">
              <strong>Track changes in this folder</strong>
              <template v-if="insideOtherRepo">
                <span>
                  Git tracks this folder as part of the repository in
                  <code :title="setup?.enclosing_repo">{{ baseName(setup?.enclosing_repo || '') }}</code>. To publish it on
                  its own, give it its own history.
                </span>
                <div v-if="confirmUntrack !== workspaceRoot" class="su-inline-actions">
                  <button
                    type="button"
                    class="sm-btn primary"
                    :disabled="setupBusy !== null"
                    @click="confirmUntrack = workspaceRoot"
                  >
                    Give It Its Own History
                  </button>
                </div>
              </template>
              <template v-else-if="setup?.is_git_repo">
                <span>Git is tracking this folder on branch <code>{{ setup.branch || 'main' }}</code>.</span>
                <template v-if="enclosingTracks">
                  <span>
                    The repository in <code :title="setup?.enclosing_repo">{{ baseName(setup?.enclosing_repo || '') }}</code>
                    still tracks this script too.
                  </span>
                  <div v-if="confirmUntrack !== workspaceRoot" class="su-inline-actions">
                    <button
                      type="button"
                      class="sm-btn"
                      :disabled="setupBusy !== null"
                      @click="confirmUntrack = workspaceRoot"
                    >
                      Stop Tracking in Server
                    </button>
                  </div>
                </template>
              </template>
              <span v-else>Lets you save snapshots of your work, called commits, and undo mistakes.</span>
              <div
                v-if="confirmUntrack && confirmUntrack === workspaceRoot && (insideOtherRepo || enclosingTracks)"
                v-focus-first
                class="su-confirm"
                role="group"
                aria-label="Confirm"
              >
                <p>{{ untrackSentence(folderName) }}</p>
                <div class="su-inline-actions">
                  <button
                    type="button"
                    class="sm-btn primary"
                    :disabled="setupBusy !== null"
                    @click="insideOtherRepo ? startOwnHistory() : untrackThisFolder()"
                  >
                    {{ setupBusy === 'init' || setupBusy === 'untrack' ? 'Working…' : 'Continue' }}
                  </button>
                  <button type="button" class="sm-btn" @click="confirmUntrack = null">Cancel</button>
                </div>
              </div>
            </div>
            <div v-if="!setup?.is_git_repo" class="su-actions">
              <button
                type="button"
                class="sm-btn primary"
                :disabled="!setup?.git_installed || setupBusy !== null"
                @click="startTracking"
              >
                {{ setupBusy === 'init' ? 'Starting…' : 'Start Tracking' }}
              </button>
            </div>
          </li>

          <li class="su-step stacked" :class="{ done: identityDone }">
            <span class="su-mark">
              <Check v-if="identityDone" :size="12" aria-label="Done" /><template v-else>3</template>
            </span>
            <div class="su-body">
              <strong>Your name on commits</strong>
              <span>Shown next to every change you save. Use the email on your GitHub account so commits link to you.</span>
              <div class="su-form">
                <input
                  v-model="idName"
                  type="text"
                  aria-label="Your name"
                  placeholder="Your name"
                  :disabled="!setup?.is_git_repo"
                  autocomplete="off"
                />
                <input
                  v-model="idEmail"
                  type="email"
                  aria-label="Your email"
                  placeholder="you@example.com"
                  :disabled="!setup?.is_git_repo"
                  autocomplete="off"
                />
                <button
                  type="button"
                  class="sm-btn"
                  :class="{ primary: !identityDone }"
                  :disabled="!setup?.is_git_repo || !identityChanged || !idName.trim() || !idEmail.trim() || setupBusy !== null"
                  @click="saveIdentity"
                >
                  {{ setupBusy === 'identity' ? 'Saving…' : 'Save' }}
                </button>
              </div>
            </div>
          </li>

          <li class="su-step stacked" :class="{ done: remoteDone }">
            <span class="su-mark">
              <Check v-if="remoteDone" :size="12" aria-label="Done" /><template v-else>4</template>
            </span>
            <div class="su-body">
              <strong>Your own repository</strong>
              <template v-if="foreignActive">
                <span>
                  This folder is connected to <code class="ellip" :title="remoteState.foreignName">{{ remoteState.foreignName }}</code>,
                  which isn't yours. Make it your own first. Their history stays, so you can still get their updates.
                </span>
                <div v-if="!insideOtherRepo" class="su-inline-actions">
                  <button type="button" class="sm-btn primary" :disabled="setupBusy !== null" @click="makeItYourOwn">
                    {{ setupBusy === 'makeown' ? 'Working…' : 'Make It Your Own' }}
                  </button>
                </div>
              </template>
              <template v-else>
                <span v-if="remoteDone">Connected to <code class="ellip" :title="repoShortName">{{ repoShortName }}</code>.</span>
                <span v-else-if="remoteState.unusable">
                  The saved address, <code class="ellip" :title="setup?.remote_url">{{ setup?.remote_url }}</code>, isn't a
                  full repository address. Enter your own repository.
                </span>
                <span v-else>Paste your repository's address, or just type <code>you/your-repo</code>.</span>
                <span v-if="!remoteDone && setup?.kept_upstream">
                  The project you copied, <code class="ellip" :title="setup.kept_upstream">{{ setup.kept_upstream }}</code>,
                  stays saved here so you can still get its updates.
                </span>
                <div class="su-form">
                  <input
                    ref="remoteInputEl"
                    v-model="remoteInput"
                    type="text"
                    class="wide"
                    aria-label="Your repository's address"
                    placeholder="you/your-repo  or  https://github.com/you/your-repo.git"
                    :disabled="!setup?.is_git_repo"
                    autocomplete="off"
                    spellcheck="false"
                    @keydown.enter="connectRemote"
                  />
                  <button
                    type="button"
                    class="sm-btn"
                    :class="{ primary: !remoteDone }"
                    :disabled="!setup?.is_git_repo || !remoteChanged || !remoteInput.trim() || setupBusy !== null"
                    @click="connectRemote"
                  >
                    {{ setupBusy === 'remote' ? 'Connecting…' : remoteDone ? 'Change' : 'Connect' }}
                  </button>
                </div>
                <div v-if="!remoteDone" class="su-create">
                  <button type="button" class="sm-btn" :disabled="!setup?.is_git_repo" @click="createOnGithub">
                    <ExternalLink :size="11" aria-hidden="true" /> Create on GitHub
                  </button>
                  <span>Create it there with no README, then paste its address here.</span>
                </div>
                <div v-else-if="repoWebUrl" class="su-links">
                  <button type="button" @click="backend.openExternal(repoWebUrl)">
                    <ExternalLink :size="11" aria-hidden="true" /> Open <span class="ellip">{{ repoShortName }}</span>
                  </button>
                </div>
              </template>
            </div>
          </li>

          <li class="su-step" :class="{ done: remoteDone && setup?.has_upstream }">
            <span class="su-mark">
              <Check v-if="remoteDone && setup?.has_upstream" :size="12" aria-label="Done" /><template v-else>5</template>
            </span>
            <div class="su-body">
              <strong>Send your work to GitHub</strong>
              <span v-if="remoteDone && setup?.has_upstream">
                In sync with GitHub{{ setup.ahead ? ` · ${setup.ahead} to push` : '' }}{{ setup.behind ? ` · ${setup.behind} to pull` : '' }}.
              </span>
              <span v-else-if="foreignActive">Push and Pull stay off until this folder is connected to your own repository.</span>
              <span v-else-if="remoteDone && !setup?.has_commits">Make your first commit on the Changes tab, then push it here.</span>
              <span v-else>The first push opens a GitHub sign-in window from Git itself. After that it's one click.</span>
            </div>
            <div class="su-actions">
              <button type="button" class="sm-btn" :disabled="!remoteDone || setupBusy !== null" @click="pullFromGithub">
                <ArrowDown :size="11" aria-hidden="true" /> {{ setupBusy === 'pull' ? 'Pulling…' : 'Pull' }}
              </button>
              <button
                type="button"
                class="sm-btn primary"
                :disabled="!remoteDone || !setup?.has_commits || setupBusy !== null"
                @click="pushToGithub"
              >
                <ArrowUp :size="11" aria-hidden="true" /> {{ setupBusy === 'push' ? 'Pushing…' : 'Push' }}
              </button>
            </div>
          </li>
        </ol>

        <section v-if="desktop && workspaceRoot && (resources.length > 1 || foreignActive)" class="su-more">
          <FolderGit2 :size="16" class="su-more-ico" aria-hidden="true" />
          <div class="su-body">
            <strong>One repository per script</strong>
            <span>Publish each script on its own, with its own history and its own page on GitHub.</span>
          </div>
          <button type="button" class="sm-btn" @click="showScripts">One Repository per Script</button>
        </section>
      </div>
    </div>

    <!-- SUB-PAGE OF SETUP: ONE REPOSITORY PER SCRIPT -->
    <div v-else-if="activeSubTab === 'scripts'" class="gr-setup">
      <div class="su-col">
        <header class="su-head">
          <button type="button" class="link-btn back" @click="activeSubTab = 'setup'">Back to GitHub Setup</button>
          <h2 ref="scriptsHeading" tabindex="-1">One repository per script</h2>
          <p>
            Each script below can have its own repository. Pick one to open it on its own, then connect it to GitHub
            the same way as a folder.
          </p>
        </header>

        <div v-if="!desktop" class="su-note">Git runs inside the Scout IDE desktop app. Open this page there.</div>
        <div v-else-if="!workspaceRoot" class="su-note">Open your server folder first.</div>
        <div v-else-if="scriptsError" class="su-note" role="alert">{{ scriptsError }}</div>
        <div v-else-if="scriptsLoading && !scriptList" class="su-note" role="status">Looking for scripts…</div>
        <div v-else-if="scriptList && scriptList.scripts.length === 0" class="su-note">
          There are no scripts in this folder. A script is a folder with an fxmanifest.lua file.
        </div>

        <ul v-if="scriptList?.scripts.length" class="sr-list" :aria-busy="scriptsLoading">
          <li v-for="s in scriptList.scripts" :key="s.path" class="sr-row">
            <div class="sr-main">
              <div class="sr-name" :title="s.rel_path || s.path">{{ s.name }}</div>
              <div class="sr-sub">
                <template v-if="s.is_workspace_root">This is the folder you have open.</template>
                <template v-else-if="s.has_own_repo && s.remote_owner">
                  Has its own repository:
                  <span class="ellip" :title="`${s.remote_owner}/${s.remote_repo}`">{{ s.remote_owner }}/{{ s.remote_repo }}</span>
                </template>
                <template v-else-if="s.has_own_repo">Has its own history, not on GitHub yet.</template>
                <template v-else-if="scriptList.workspace_is_repo">Part of your server's repository.</template>
                <template v-else>No history yet.</template>
                <span v-if="s.parent_tracks" class="sr-warn"> Your server's repository still tracks it too.</span>
              </div>
              <div v-if="confirmUntrack === s.path" v-focus-first class="su-confirm" role="group" aria-label="Confirm">
                <p>{{ untrackSentence(s.name) }}</p>
                <div class="su-inline-actions">
                  <button
                    type="button"
                    class="sm-btn primary"
                    :disabled="setupBusy !== null"
                    @click="untrackScript(s.path, s.name)"
                  >
                    {{ setupBusy === 'untrack' ? 'Working…' : 'Continue' }}
                  </button>
                  <button type="button" class="sm-btn" @click="confirmUntrack = null">Cancel</button>
                </div>
              </div>
            </div>
            <div v-if="!s.is_workspace_root" class="sr-actions">
              <button
                v-if="s.parent_tracks && confirmUntrack !== s.path"
                type="button"
                class="sm-btn"
                :disabled="setupBusy !== null"
                :aria-label="`Stop tracking ${s.name} in your server's repository`"
                @click="confirmUntrack = s.path"
              >
                Stop Tracking in Server
              </button>
              <button
                type="button"
                class="sm-btn"
                :class="{ primary: !s.has_own_repo }"
                :aria-label="`${s.has_own_repo ? 'Open the repository of' : 'Set up its own repository for'} ${s.name}`"
                @click="openScriptRepo(s.path)"
              >
                {{ s.has_own_repo ? 'Open Its Repository' : 'Set Up Its Own Repository' }}
              </button>
            </div>
          </li>
        </ul>
      </div>
    </div>

    <!-- SUB-TAB 2: ESCROW VALIDATOR & RELEASE PACKAGER -->
    <div v-else class="gr-release">
      <div class="rel-top">
        <label class="rel-pick">
          <span>What to package</span>
          <select v-model="selectedTargetDir">
            <option v-for="opt in targetOptions" :key="opt.path" :value="opt.path">{{ opt.label }}</option>
          </select>
        </label>
        <button
          type="button"
          class="rel-btn"
          :disabled="auditing || unsaved || packaging || !selectedTargetDir"
          :aria-busy="auditing"
          title="Look for missing required manifest lines, escrow settings and leaked passwords or keys"
          @click="runAudit"
        >
          <ShieldCheck :size="13" aria-hidden="true" /> {{ auditing ? 'Checking…' : 'Check for Problems' }}
        </button>
        <button
          type="button"
          class="rel-btn primary"
          :disabled="packaging || !auditReport?.digest || unsaved || auditing"
          :aria-busy="packaging"
          title="Pack this into a zip file you can upload or share"
          @click="buildReleaseZip"
        >
          <Package :size="13" aria-hidden="true" /> {{ packaging ? 'Creating…' : 'Create Zip' }}
        </button>
      </div>

      <p v-if="auditing" class="release-notice" role="status">Checking files in {{ selectedTargetDir }}…</p>
      <p v-if="unsaved" class="release-notice" role="status">Save your changes in this resource before checking the package.</p>
      <p v-else-if="changed" class="release-notice" role="status">Files changed. Check this version before building a ZIP.</p>
      <div v-if="lastZip" class="zip-banner" role="status">
        <CheckCircle2 :size="15" class="ok" aria-hidden="true" />
        <div>
          <strong>Zip created</strong>
          <span>{{ lastZip.zip_path }} · {{ fileCount(lastZip.files_included) }} · {{ formatSize(lastZip.size_bytes) }} · SHA-256 {{ lastZip.archive_sha256 }}</span>
        </div>
        <button type="button" class="sm-btn" @click="revealZip">
          <FolderOpen :size="12" aria-hidden="true" /> Reveal in File Explorer
        </button>
      </div>

      <div v-if="auditReport" class="rel-grid">
        <span class="sr-only" role="status">{{ auditReport.resource_name }} · {{ scoreVerdict.label }} · {{ auditReport.score }} out of 100.</span>
        <div class="score-card">
          <div class="score-box">
            <div
              class="score-ring"
              :class="scoreVerdict.tone"
              role="img"
              :aria-label="`Score ${auditReport.score} out of 100. ${scoreVerdict.label}.`"
            >
              {{ auditReport.score }}
            </div>
            <span class="score-verdict" :class="scoreVerdict.tone" aria-hidden="true">{{ scoreVerdict.label }}</span>
          </div>
          <div class="score-meta">
            <h3>{{ auditReport.resource_name }}</h3>
            <p>
              {{ auditReport.digest?fileCount(auditReport.file_count)+' checked on disk':'Browser sample only' }}. In-game behavior, database installation and framework versions remain untested.
            </p>
            <details v-if="auditReport.digest" class="install-steps">
              <summary>Install order and package version</summary>
              <ol>
                <li>Extract {{ auditReport.resource_name }} into the server’s resources folder.</li>
                <li v-if="auditReport.dependencies.length">Start dependencies first · {{ auditReport.dependencies.join(', ') }}</li>
                <li v-else>No literal dependencies detected. Check dynamic imports.</li>
                <li v-if="auditReport.migrations.length">Review SQL files on a database copy. Apply the required migrations in order, skipping rollback scripts. {{ auditReport.migrations.join(', ') }}</li>
                <li>Add <code>ensure {{ auditReport.resource_name }}</code> to the test server configuration. To disable it, remove the line and stop the resource. Database changes need their own rollback.</li>
              </ol>
              <code>{{ auditReport.target_dir }} · SHA-256 {{ auditReport.digest }}</code>
            </details>
            <div class="score-pills">
              <span
                v-for="c in auditChecks"
                :key="c.label"
                class="sp"
                :class="c.ok ? 'ok' : c.missTone"
                :title="c.help"
              >
                <Check v-if="c.ok" :size="11" aria-hidden="true" />
                <X v-else :size="11" aria-hidden="true" />
                {{ c.ok ? c.label : `Missing: ${c.label}` }}
              </span>
            </div>
          </div>
        </div>

        <details v-if="auditReport.digest" class="issues-card contents">
          <summary>Package contents · {{ auditReport.included.length }} files · {{ auditReport.excluded.length }} exclusions</summary>
          <p>Scout {{ auditReport.version }} · Includes files as saved on disk. Review sensitive data and untested dependencies before sharing.</p>
          <code v-for="path in auditReport.included" :key="path">+ {{ path }}</code>
          <code v-for="path in auditReport.excluded" :key="path">Excluded · {{ path }}</code>
        </details>
        <StartupReview v-if="auditReport.digest" :key="auditReport.digest" :report="auditReport" :dirty="dirtyPaths" :changes="changedPaths" />
        <div class="issues-card">
          <h4>Problems found ({{ auditReport.issues.length }})</h4>
          <div v-if="auditReport.issues.length === 0" class="ok-banner">
            <CheckCircle2 :size="15" aria-hidden="true" /> No issues detected in the package checks.
          </div>
          <button
            v-for="(iss, idx) in auditReport.issues"
            :key="idx"
            type="button"
            class="iss-row"
            :class="`sev-${iss.severity}`"
            title="Open this file at the problem"
            @click="emit('open-file', iss.file_path, iss.line)"
          >
            <AlertCircle v-if="iss.severity === 'error'" :size="13" aria-hidden="true" />
            <AlertTriangle v-else-if="iss.severity === 'warning'" :size="13" aria-hidden="true" />
            <Info v-else :size="13" aria-hidden="true" />
            <span class="sr-only">{{ SEVERITY_WORDS[iss.severity] ?? iss.severity }}:</span>
            <span class="iss-cat">{{ CATEGORY_WORDS[iss.category] ?? iss.category }}</span>
            <span class="iss-msg">{{ iss.message }}</span>
            <span class="iss-loc">{{ baseName(iss.file_path) }}:{{ iss.line }}</span>
          </button>
        </div>
      </div>
      <p v-else-if="!auditing && !changed && !unsaved" class="rel-empty">
        {{
          workspaceRoot
            ? 'Choose Check for Problems to review the files in this package.'
            : 'Open your server folder first. Then you can check a resource and pack it into a zip.'
        }}
      </p>
    </div>
  </div>
</template>

<style scoped>
.release-notice,.install-steps{font-size:13px;line-height:1.55;overflow-wrap:anywhere;padding:6px 10px;color:var(--text-1)}
.install-steps summary{cursor:pointer;color:var(--accent)}
.contents code{display:block;overflow-wrap:anywhere;line-height:1.6}
.contents summary{cursor:pointer;font-size:13px}
.score-meta{min-width:0;overflow-wrap:anywhere}
.zip-banner span{overflow-wrap:anywhere}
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
.sync-count {
  font-family: var(--font-mono);
  font-size: 10px;
  padding: 0 5px;
  border-radius: 999px;
  background: rgba(0, 0, 0, 0.22);
}
.setup-dot { width: 6px; height: 6px; border-radius: 50%; background: var(--warn); }
.setup-dot.ok { background: var(--ok); }
.git-empty p { margin: 0 0 10px; line-height: 1.5; }
.git-hint {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 6px;
  padding: 8px 9px;
  border-radius: 7px;
  border: 1px dashed var(--border);
  background: transparent;
  color: var(--text-2);
  font-size: 11px;
  text-align: left;
  cursor: pointer;
}
.git-hint span { flex: 1; line-height: 1.35; }
.git-hint strong { color: var(--accent); font-size: 11px; }
.git-hint:hover { border-color: var(--accent); }

/* ---------- Git & GitHub setup checklist ---------- */
.gr-setup { flex: 1; min-height: 0; overflow-y: auto; padding: 28px 20px 40px; }
.su-col { max-width: 640px; margin: 0 auto; display: flex; flex-direction: column; gap: 16px; }
.su-head h2 { margin: 0 0 6px; font-size: 18px; font-weight: 700; }
.su-head p { margin: 0; font-size: 12.5px; line-height: 1.55; color: var(--text-2); }
.su-note {
  padding: 10px 12px;
  border-radius: 8px;
  border: 1px solid rgba(224, 164, 74, 0.4);
  background: rgba(224, 164, 74, 0.1);
  font-size: 12px;
  color: var(--text-1);
}
.su-steps { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
.su-steps.locked { opacity: 0.55; pointer-events: none; }
.su-step {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px 14px;
  border-radius: 10px;
  border: 1px solid var(--border);
  background: var(--bg-1);
}
.su-step.stacked { align-items: flex-start; }
.su-mark {
  flex-shrink: 0;
  width: 22px;
  height: 22px;
  border-radius: 50%;
  border: 1.5px solid var(--text-3);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-size: 11px;
  font-weight: 700;
  color: var(--text-2);
}
.su-step.done .su-mark { background: #34d399; border-color: #34d399; color: #0d1f17; }
.su-body { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
.su-body strong { font-size: 13px; }
.su-body > span { font-size: 12px; line-height: 1.5; color: var(--text-2); }
.su-body code { font-family: var(--font-mono); font-size: 11.5px; color: var(--text-1); }
.su-actions { display: flex; gap: 6px; flex-shrink: 0; }
.su-form { display: flex; gap: 6px; margin-top: 7px; }
.su-form input {
  flex: 1;
  min-width: 0;
  height: 28px;
  padding: 0 9px;
  border-radius: 6px;
  border: 1px solid var(--border);
  background: var(--bg-0);
  color: var(--text-1);
  font-size: 12px;
}
.su-form input.wide { font-family: var(--font-mono); font-size: 11.5px; }
.su-form input:focus { border-color: var(--accent); }
.su-form input:disabled { opacity: 0.5; }
.su-links { display: flex; flex-wrap: wrap; gap: 4px 14px; margin-top: 7px; }
.su-links button {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 0;
  border: none;
  background: transparent;
  color: var(--accent);
  font-size: 11.5px;
  cursor: pointer;
}
.su-links button:hover { text-decoration: underline; }

/* ---------- Someone else's repository / one repository per script ---------- */
.gr-header { flex-wrap: wrap; gap: 6px 12px; }
.tab-name { max-width: 200px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.ellip {
  display: inline-block;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  vertical-align: bottom;
}
.su-body code.ellip { max-width: min(100%, 320px); }
.gr-foreign {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 12px;
  padding: 9px 14px;
  border-bottom: 1px solid rgba(224, 164, 74, 0.4);
  background: rgba(224, 164, 74, 0.1);
}
.gr-foreign .gf-ico { color: var(--warn); flex-shrink: 0; }
.gr-foreign p {
  flex: 1 1 280px;
  min-width: 0;
  margin: 0;
  font-size: 12.5px;
  line-height: 1.45;
  overflow-wrap: anywhere;
}
.gr-foreign-actions { display: flex; align-items: center; flex-wrap: wrap; gap: 6px 8px; }
.link-btn {
  padding: 2px 4px;
  border: none;
  border-radius: 4px;
  background: transparent;
  color: var(--text-2);
  font-size: 11.5px;
  text-decoration: underline;
  cursor: pointer;
}
.link-btn:hover { color: var(--text-1); }
.link-btn.back { margin: 0 0 8px -4px; color: var(--accent); text-decoration: none; }
.link-btn.back:hover { text-decoration: underline; }
.su-head h2:focus { outline: none; }
.su-head h2:focus-visible { outline: 2px solid var(--acc); outline-offset: 2px; border-radius: 4px; }
.su-inline-actions { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 7px; }
.su-confirm {
  margin-top: 8px;
  padding: 9px 11px;
  border-radius: 8px;
  border: 1px solid rgba(224, 164, 74, 0.4);
  background: rgba(224, 164, 74, 0.08);
}
.su-confirm p { margin: 0; font-size: 12px; line-height: 1.5; color: var(--text-1); }
.su-create { display: flex; align-items: center; flex-wrap: wrap; gap: 6px 10px; margin-top: 8px; }
.su-create span { font-size: 11.5px; color: var(--text-2); line-height: 1.45; }
.su-more {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 10px 12px;
  padding: 12px 14px;
  border-radius: 10px;
  border: 1px dashed var(--border);
}
.su-more .su-body { flex: 1 1 240px; }
.su-more-ico { color: var(--accent); flex-shrink: 0; }
.sr-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
.sr-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 12px;
  padding: 10px 12px;
  border-radius: 9px;
  border: 1px solid var(--border);
  background: var(--bg-1);
}
.sr-main { flex: 1 1 260px; min-width: 0; }
.sr-name {
  font-size: 13px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.sr-sub { margin-top: 2px; font-size: 11.5px; line-height: 1.45; color: var(--text-2); min-width: 0; }
.sr-sub .ellip { max-width: min(100%, 300px); font-family: var(--font-mono); }
.sr-warn { color: var(--warn); }
.sr-actions { display: flex; flex-wrap: wrap; gap: 6px; flex-shrink: 0; }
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
  background: var(--acc-soft);
  border-color: var(--acc-border);
  color: var(--accent);
  box-shadow: inset 0 -2px 0 var(--acc);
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
}
.git-commit-box textarea:focus { border-color: var(--accent); }
.draft-note {
  margin: 0;
  font-size: 11px;
  line-height: 1.45;
  color: var(--text-2);
  overflow-wrap: anywhere;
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
  padding: 0 7px 0 0;
  border-radius: 6px;
  font-size: 11.5px;
}
.git-file:hover { background: var(--bg-2); }
.git-file.active { background: var(--acc-soft); box-shadow: inset 2px 0 0 var(--acc); }
.gf-main {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 5px 0 5px 7px;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.gf-staged { flex-shrink: 0; color: var(--ok); }
.gf-code {
  width: 22px;
  text-align: center;
  font-family: var(--font-mono);
  font-size: 10px;
  font-weight: 700;
  color: var(--gold);
  flex-shrink: 0;
}
.gf-code.staged { color: var(--ok); }
.gf-code.untracked { color: var(--info); }
.gf-path { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-family: var(--font-mono); font-size: 11px; }
.gf-act {
  background: var(--bg-2);
  border: 1px solid var(--border);
  border-radius: 4px;
  color: var(--text-2);
  padding: 2px 4px;
  cursor: pointer;
  flex-shrink: 0;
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
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  direction: rtl;
  text-align: left;
}
/* Long paths keep their file name visible: the start of the path is cut instead of the end. */
.gd-head > span { unicode-bidi: plaintext; }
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
.gd-empty {
  padding: 28px 20px;
  font-size: 12px;
  line-height: 1.5;
  color: var(--text-3);
  overflow-wrap: anywhere;
}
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
.rel-btn:disabled {
  border-color: var(--line2);
  color: var(--muted);
  background: transparent;
  cursor: not-allowed;
}
@media (forced-colors: active) {
  .rel-btn:disabled { color: GrayText; border-color: GrayText; }
}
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
  border: 4px solid var(--ok);
  color: var(--ok);
  flex-shrink: 0;
}
.score-ring.warn { border-color: var(--warn); color: var(--warn); }
.score-ring.bad { border-color: var(--err); color: var(--err); }
.score-meta h3 { margin: 0; font-size: 16px; font-family: var(--font-mono); }
.score-meta p { margin: 3px 0 0; font-size: 11.5px; line-height: 1.45; color: var(--text-3); }
.score-meta .score-help { margin-bottom: 8px; }
.score-box { display: flex; flex-direction: column; align-items: center; gap: 6px; flex-shrink: 0; }
.score-verdict { font-size: 11px; font-weight: 700; color: var(--ok); white-space: nowrap; }
.score-verdict.warn { color: var(--warn); }
.score-verdict.bad { color: var(--err); }
.score-pills { display: flex; gap: 6px; flex-wrap: wrap; }
.sp {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 10.5px;
  padding: 2px 8px;
  border-radius: 5px;
  border: 1px solid transparent;
}
.sp.ok { background: var(--ok-bg); border-color: var(--ok-line); color: var(--ok); }
.sp.warn { background: var(--warn-bg); border-color: var(--warn-line); color: var(--warn); }
.sp.bad { background: var(--err-bg); border-color: var(--err-line); color: var(--err); }
.rel-empty { margin: 0; padding: 18px 4px; font-size: 12px; color: var(--text-3); }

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
.iss-row.sev-error { border-left: 3px solid var(--err); }
.iss-row.sev-warning { border-left: 3px solid var(--warn); }
.iss-row.sev-info { border-left: 3px solid var(--info); }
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
.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  margin: -1px;
  padding: 0;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}
.sm-btn:focus-visible,
.rel-btn:focus-visible,
.gr-tabs button:focus-visible,
.git-hint:focus-visible,
.gf-act:focus-visible,
.iss-row:focus-visible,
.su-links button:focus-visible,
.link-btn:focus-visible,
.su-form input:focus-visible,
.git-commit-box textarea:focus-visible,
.rel-pick select:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 1px;
}
.gf-main:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: -2px;
}
@keyframes spin { to { transform: rotate(360deg); } }
</style>
