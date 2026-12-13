<script setup lang="ts">
import {studioActions} from '@/core/studio/extensions'
import LogicList from './LogicList.vue'
import {allowConnection} from './branchTest'
import {mapFeatures} from '@/components/map/mapStudioModel'
import DatabasePlan from './DatabasePlan.vue'
import {shopRequested,localPromptEvents} from '@/composables/useResourceProject'
import { canEditStep, type SourcedFlowNode } from './luaFlowImport';
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue';
import {
  Workflow,
  Database,
  Plus,
  Trash2,
  Zap,
  Layers,
  Send,
  FileCode2,
  Sparkles,
  Table2,
  KeyRound,
  Search,
  ZoomIn,
  ZoomOut,
  Maximize,
  LayoutGrid,
  Code2,
  X,
  Copy,
  Check,
  Undo2,
  Redo2,
  ChevronRight,
} from 'lucide-vue-next';
import { parseTemplate, exportTemplate } from './packs';
import { askUser } from '@/composables/useConfirm';
import {
  compileFlowGraph,
  compileServerDbLua,
  compileSqlSchema,
  createFlowNode,
  FLOW_NODE_CATALOG,
  FLOW_TEMPLATES,
  missingTemplateTables,
  type SqlTableDef,
  flowEdges,
  flowNodes,
  flowStudioState,
  type FlowEdge,
  type FlowNode,
  type FlowNodeCategory,
  type FlowNodeKind,
  sqlTables,
} from './flowModel';

const props = defineProps<{
  resourceName: string;
  /** Inside Resource Studio, whose header already has the view switch, framework, code view and save. */
  embedded?: boolean;
}>();

const emit = defineEmits<{
  (e: 'open-generated-file', payload: { path: string; name: string; content: string; context: string }): void;
  (e: 'wire-manifest', payload: { dbDriver: import('@/core/studio/drivers').DbDriver; includeNui?: boolean }): void;
  (e: 'toast', msg: string): void;
  (e:'debug-step',payload:{filePath?:string;line?:number;id:string;side:'server'|'client';stop:boolean}):void
  (e: 'open-source', payload: { filePath: string; line: number }): void;
}>();

const NODE_W = 224;
const NODE_H = 88;

// Viewport Pan & Zoom (Middle-Click Drag / Right-Click Drag / Space+Drag / Scroll Wheel!)
const canvasEl = ref<HTMLElement | null>(null);
const panX = ref(48);
const panY = ref(68);
const zoom = ref(1);
const isPanning = ref(false);
const spaceHeld = ref(false);

// Selection & Rubberband Drag-to-Select Marquee
const selectedNodeIds = ref<string[]>([]);
const activeNodeId = ref<string | null>(null);
const marquee = ref<{ x: number; y: number; w: number; h: number } | null>(null);

// Live Drag-to-Wire Connection Preview
const draftWire = ref<{ fromId: string; x1: number; y1: number; x2: number; y2: number } | null>(null);

// A connection is selected with a click, then removed with Delete or its remove button.
// One click on its own never deletes anything.
const selectedEdgeId = ref<string | null>(null);

// Floating Drawers (so canvas stays 100% full-bleed until you need a drawer!)
const nodeBrowserOpen = ref(false);
const browserTab = ref<'nodes' | 'templates'>('nodes');
const browserCategory = ref<'all' | FlowNodeCategory>('all');
const browserSearch = ref('');
const browserInputRef = ref<HTMLInputElement | null>(null);
const browserEl = ref<HTMLElement | null>(null);
const chainFromNodeId = ref<string | null>(null);
/** What had focus when the step picker opened, so closing it can hand focus back. */
let browserOpener: HTMLElement | null = null;

// Full-Width Slide-Up Code Drawer (no more cramped 250px squished code column!)
const codeDrawerOpen = ref(false);
const codeDrawerTab = ref<'server' | 'client' | 'schema' | 'db'>('server');
const copiedCode = ref(false);

// Flow Undo / Redo History
type HistoryEntry = {
  nodes: FlowNode[];
  edges: FlowEdge[];
  settings: typeof flowStudioState;
  addedTables?: SqlTableDef[];
};
const undoStack = ref<HistoryEntry[]>([]);
const redoStack = ref<HistoryEntry[]>([]);

function addTemplateTables(nodes: FlowNode[]) {
  const added = missingTemplateTables(nodes, sqlTables.value);
  if (!added.length) return;
  undoStack.value[undoStack.value.length - 1].addedTables = JSON.parse(JSON.stringify(added));
  sqlTables.value.push(...added);
  selectedTableId.value ??= added[0].id;
}

function pushHistory() {
  undoStack.value.push({
    settings: {...flowStudioState},
    nodes: JSON.parse(JSON.stringify(flowNodes.value)),
    edges: JSON.parse(JSON.stringify(flowEdges.value)),
  });
  if (undoStack.value.length > 40) undoStack.value.shift();
  redoStack.value = [];
}

function undoFlow() {
  const prev = undoStack.value.pop();
  if (!prev) return;
  // Keep any subsequent manual schema edits, even if their template is undone.
  const removed = prev.addedTables?.filter(t => sqlTables.value.some(s => JSON.stringify(s) === JSON.stringify(t)));
  if (removed?.length) {
    sqlTables.value = sqlTables.value.filter(s => !removed.some(t => t.id === s.id));
    if (removed.some(t => t.id === selectedTableId.value)) selectedTableId.value = sqlTables.value[0]?.id ?? null;
  }
  redoStack.value.push({
    addedTables: removed,
    settings: {...flowStudioState},
    nodes: JSON.parse(JSON.stringify(flowNodes.value)),
    edges: JSON.parse(JSON.stringify(flowEdges.value)),
  });
  Object.assign(flowStudioState,prev.settings);
  flowNodes.value = prev.nodes;
  flowEdges.value = prev.edges;
  selectedEdgeId.value = null;
}

function redoFlow() {
  const next = redoStack.value.pop();
  if (!next) return;
  const added = next.addedTables?.filter(t => !sqlTables.value.some(s => s.id === t.id || s.name === t.name));
  if (added?.length) {
    sqlTables.value.push(...added);
    selectedTableId.value ??= added[0].id;
  }
  undoStack.value.push({
    addedTables: JSON.parse(JSON.stringify(added ?? [])),
    settings: {...flowStudioState},
    nodes: JSON.parse(JSON.stringify(flowNodes.value)),
    edges: JSON.parse(JSON.stringify(flowEdges.value)),
  });
  Object.assign(flowStudioState,next.settings);
  flowNodes.value = next.nodes;
  flowEdges.value = next.edges;
  selectedEdgeId.value = null;
}

// SQL Table Designer State
const selectedTableId = ref<string | null>(sqlTables.value[0]?.id ?? null);
const newTableName = ref('');

const selectedNode = computed(
  () => flowNodes.value.find((n) => n.id === activeNodeId.value) ?? null
);
const selectedTable = computed(
  () => sqlTables.value.find((t) => t.id === selectedTableId.value) ?? null
);

const filteredCatalog = computed(() => {
  const q = browserSearch.value.trim().toLowerCase();
  return FLOW_NODE_CATALOG.filter((item) => {
    // A "Starts when…" step begins a chain, so it can never come after another step.
    if (chainFromNodeId.value && item.category === 'trigger') return false;
    if (browserCategory.value !== 'all' && item.category !== browserCategory.value) return false;
    if (!q) return true;
    return (
      item.title.toLowerCase().includes(q) ||
      item.subtitle.toLowerCase().includes(q) ||
      item.category.toLowerCase().includes(q) ||
      (item.keywords ?? '').toLowerCase().includes(q)
    );
  });
});

// ---------- Words for people who have never programmed ----------
/** What usually comes next after each kind of step, best first. */
const listView=ref(false)
const mapEvents=computed(()=>[...new Set([...localPromptEvents.value,...mapFeatures.value.flatMap(p=>Object.values(p.events||{})).filter(Boolean)])])
function findStep(n:SourcedFlowNode,stop:boolean){
  emit('debug-step',{filePath:n.source?.filePath,line:n.source?.line,id:n.id,side:n.category==='action'?'client':'server',stop})
}
function editStep(n:FlowNode){
  listView.value=false
  selectNodeFromKeyboard(n)
  nextTick(fitView)
}
const NEXT_SUGGESTIONS: Record<FlowNodeKind, FlowNodeKind[]> = {
  trigger_local: ['act_notify','act_nui','db_select'],
  trigger_command: ['act_notify', 'act_nui', 'fw_session', 'act_blip'],
  trigger_prompt: ['act_nui', 'act_notify', 'fw_session', 'fw_money'],
  trigger_nui: ['fw_session', 'fw_money', 'fw_item', 'act_notify'],
  trigger_netevent: ['fw_session', 'fw_money', 'fw_item', 'db_select', 'db_insert'],
  fw_session: ['fw_money', 'fw_item', 'db_select', 'db_insert'],
  fw_money: ['fw_item', 'db_insert', 'act_notify'],
  fw_item: ['act_notify', 'db_insert', 'fw_money'],
  db_select: ['act_nui', 'act_notify', 'db_update'],
  db_insert: ['act_notify', 'act_nui'],
  db_update: ['act_notify', 'act_nui'],
  act_nui: ['act_notify'],
  act_event:['act_notify','act_nui'],
  act_notify: ['act_nui', 'act_blip'],
  act_blip: ['act_notify'],
  repeat_action: ['act_notify','act_blip','act_nui'],
  if_rows: ['act_notify','act_nui'],
};

/** One plain sentence saying what a step does with its current settings. */
function describeNode(n: FlowNode): string {
  const c = n.config;
  switch (n.kind) {
    case 'trigger_local': return 'When the location sends '+(c.localEvent||'an event')
    case 'trigger_command':
      return c.command ? `When a player types /${c.command}` : 'When a player types a command';
    case 'trigger_prompt':
      return `When a player holds the key for "${c.label || 'Interact'}"`;
    case 'trigger_nui':
      return `When the "${c.callbackName || '?'}" button is clicked`;
    case 'trigger_netevent':
      return `When the server hears "${c.eventName || '?'}"`;
    case 'fw_session':
      return c.requireJob ? `Check the player is a ${c.requireJob}` : 'Find the player’s character';
    case 'fw_money':
      return `${c.mode === 'add' ? 'Give' : 'Take'} ${c.currency === 'gold' ? '' : '$'}${c.amount || '?'}${c.currency === 'gold' ? ' gold' : ''}`;
    case 'fw_item':
      return `${c.mode === 'remove' ? 'Take' : 'Give'} ${c.count || 1} × ${c.item || '?'}`;
    case 'db_select':
      return `Look up saved rows in ${c.table || '?'}`;
    case 'db_insert':
      return `Save a new row in ${c.table || '?'}`;
    case 'db_update':
      return `Change ${c.setCol || 'a value'} in ${c.table || '?'}`;
    case 'act_nui':
      return c.action ? `Tell the interface to "${c.action}"` : 'Open or update the interface';
    case 'act_event': return 'Send the response to '+c.event
    case 'act_notify':
      if (c.sendEvent) return `Send "${c.sendEvent}" to the server`;
      if (c.message) return `Show: "${c.message.slice(0, 48)}"`;
      return /chat/i.test(c.title ?? '') ? 'Show a chat message' : 'Show a message';
    case 'act_blip':
      return `Put "${c.label || 'a marker'}" on the map`;
    default:
      return n.subtitle;
  }
}

/** Longer help shown at the top of a step's settings. */
const STEP_HELP: Partial<Record<FlowNodeKind, string>> = {
  trigger_command: 'Starts this chain when a player types the command in chat. Everything connected after it runs in order.',
  trigger_prompt: 'Shows a “hold key” prompt when the player stands near a spot. Holding the key starts this chain.',
  trigger_nui: 'Starts when a button in your interface is clicked. The button’s action name must match the one here.',
  trigger_local:'Listens for a local location or prompt event and forwards the location ID to a server handler.',
  trigger_netevent: 'Starts on the server when a player’s game sends this message. Use it for anything that must be trusted, like money or items.',
  fw_session: 'Makes sure the player is logged in with a character before anything else happens.',
  fw_money: 'Takes money from the player (for a purchase) or gives it (for a reward). Validate the purchase on the server before granting items.',
  fw_item: 'Puts an item in the player’s satchel or takes one out.',
  db_select: 'Reads information you saved earlier, such as a player’s orders.',
  db_insert: 'Saves new information so it is still there after a restart.',
  db_update: 'Changes information you already saved.',
  act_nui: 'Opens, closes or updates your on-screen interface.',
  act_notify: 'Shows the player a short message.',
  act_blip: 'Adds a marker to the player’s map.',
};

function hasIncoming(id: string) {
  return flowEdges.value.some((e) => e.to === id);
}
function hasOutgoing(id: string) {
  return flowEdges.value.some((e) => e.from === id);
}

function isFromCode(n: FlowNode): boolean {
  return Boolean((n as FlowNode & { source?: unknown }).source);
}

/** A friendly warning when a step will not do what a beginner expects, or null when it is fine. */
function nodeIssue(n: FlowNode): string | null {
  const error = compiledFlow.value.issues.find(i => i.id === n.id);
  if (error) return error.message;
  const c = n.config;
  if (n.kind === 'trigger_command' && !c.command) return 'Type the command name in its settings.';
  if (n.kind === 'trigger_nui' && !c.callbackName) return 'Type the button’s action name in its settings.';
  if (n.kind === 'trigger_netevent' && !c.eventName) return 'Give this message a name in its settings.';
  if (n.kind === 'fw_item' && !c.item) return 'Pick which item in its settings.';
  if (n.kind.startsWith('db_') && !c.table) return 'Pick a table in its settings.';
  // Steps read from your script already do something there, even when Scout can't draw it as steps.
  if (isFromCode(n)) return null;
  if (n.category === 'trigger' && !hasOutgoing(n.id)) return 'Nothing happens yet. Drag from + to add what happens next.';
  if (n.category !== 'trigger' && !hasIncoming(n.id)) return 'This never runs. Connect a “Starts when…” step to it.';
  return null;
}

const issueCount = computed(() => flowNodes.value.filter((n) => nodeIssue(n)).length);

// ---------- Drop a wire on empty space to pick the next step there ----------
const dropMenu = ref<{ left: number; top: number; worldX: number; worldY: number; fromId: string } | null>(null);
const dropSearch = ref('');
const dropInputRef = ref<HTMLInputElement | null>(null);

const dropOptions = computed(() => {
  const menu = dropMenu.value;
  if (!menu) return { suggested: [], others: [] };
  const from = flowNodes.value.find((n) => n.id === menu.fromId);
  const q = dropSearch.value.trim().toLowerCase();
  const matches = (item: (typeof FLOW_NODE_CATALOG)[number]) =>
    !q ||
    item.title.toLowerCase().includes(q) ||
    item.subtitle.toLowerCase().includes(q) ||
    (item.keywords ?? '').toLowerCase().includes(q);
  const usable = FLOW_NODE_CATALOG.filter((i) => i.category !== 'trigger' && matches(i));
  const order = from ? NEXT_SUGGESTIONS[from.kind] ?? [] : [];
  const suggested = order
    .map((k) => usable.find((i) => i.kind === k))
    .filter((i): i is (typeof FLOW_NODE_CATALOG)[number] => Boolean(i));
  const others = usable.filter((i) => !order.includes(i.kind));
  return { suggested, others };
});

function openDropMenu(clientX: number, clientY: number, fromId: string) {
  const rect = canvasEl.value?.getBoundingClientRect();
  if (!rect) return;
  const world = screenToWorld(clientX, clientY);
  const menuW = 300;
  const menuH = 380;
  dropSearch.value = '';
  dropMenu.value = {
    left: Math.min(Math.max(8, clientX - rect.left + 10), rect.width - menuW - 8),
    top: Math.min(Math.max(8, clientY - rect.top - 20), rect.height - menuH - 8),
    worldX: world.x,
    worldY: world.y,
    fromId,
  };
  nextTick(() => dropInputRef.value?.focus());
}

function pickDropOption(kind: FlowNodeKind) {
  const menu = dropMenu.value;
  if (!menu) return;
  pushHistory();
  const node = createFlowNode(
    kind,
    Math.round(menu.worldX / 16) * 16,
    Math.round((menu.worldY - NODE_H / 2) / 16) * 16
  );
  const from = flowNodes.value.find((n) => n.id === menu.fromId);
  if (from) node.side = node.side ?? from.side;
  flowNodes.value = [...flowNodes.value, node];
  flowEdges.value = [...flowEdges.value, { id: `e_${Date.now()}`, from: menu.fromId, to: node.id }];
  activeNodeId.value = node.id;
  selectedNodeIds.value = [node.id];
  dropMenu.value = null;
}

function onDropMenuEnter() {
  const first = dropOptions.value.suggested[0] ?? dropOptions.value.others[0];
  if (first) pickDropOption(first.kind);
}

// ---------- Plain words for what the inspector shows ----------
const CATEGORY_LABELS: Record<FlowNodeCategory, string> = {
  trigger: 'Starts when…',
  framework: 'Player',
  database: 'Saved data',
  action: 'Show the player',
};
const SIDE_LABELS: Record<FlowNode['side'], string> = {
  client: "Runs in the player's game",
  server: 'Runs on the server (safe from cheaters)',
};
const SIDE_SHORT: Record<FlowNode['side'], string> = { client: 'Game', server: 'Server' };
/** Labels for the settings that have no hand-built control. The key itself is what the generator reads. */
const CONFIG_LABELS: Record<string, string> = {
  command: 'Command (without the /)',
  serverEvent: 'Event sent to the server',
  eventName: 'Event name',
  requireJob: 'Required job',
  action: 'Action sent to the interface',
  message: 'Message',
  title: 'Title',
  label: 'Name',
  sprite: 'Map icon',
  coords: 'Where (x, y, z)',
};
function configLabel(key: string): string {
  return CONFIG_LABELS[key] ?? key;
}

const SQL_TYPE_LABELS: Array<{ value: string; label: string }> = [
  { value: 'INT', label: 'Whole number (INT)' },
  { value: 'VARCHAR(64)', label: 'Short text (VARCHAR 64)' },
  { value: 'VARCHAR(128)', label: 'Text (VARCHAR 128)' },
  { value: 'DECIMAL(10,2)', label: 'Money or decimal (DECIMAL)' },
  { value: 'BOOLEAN', label: 'Yes or no (BOOLEAN)' },
  { value: 'TEXT', label: 'Long text (TEXT)' },
  { value: 'JSON', label: 'List or object (JSON)' },
  { value: 'TIMESTAMP', label: 'Date and time (TIMESTAMP)' },
];

function nodeTitle(id: string): string {
  return flowNodes.value.find((n) => n.id === id)?.title ?? 'a step';
}
function edgeLabel(edge: FlowEdge): string {
  const base = `Connection from ${nodeTitle(edge.from)} to ${nodeTitle(edge.to)}.`;
  return selectedEdgeId.value === edge.id
    ? `${base} Selected. Press Delete to remove it.`
    : `${base} Press Enter to select it.`;
}

const compiledFlow = computed(() =>
  compileFlowGraph(
    flowNodes.value, flowEdges.value,
    flowStudioState.framework,
    flowStudioState.dbDriver,
    props.resourceName
  )
);
const compiledSql = computed(() => compileSqlSchema(sqlTables.value));
const compiledDbLua = computed(() => compileServerDbLua(sqlTables.value.filter(t=>!t.fromSource), flowStudioState.dbDriver));

const activeDrawerCode = computed(() => {
  if (codeDrawerTab.value === 'server') return compiledFlow.value.serverLua;
  if (codeDrawerTab.value === 'client') return compiledFlow.value.clientLua;
  if (codeDrawerTab.value === 'schema') return compiledSql.value;
  return compiledDbLua.value;
});

function screenToWorld(clientX: number, clientY: number) {
  const rect = canvasEl.value?.getBoundingClientRect();
  if (!rect) return { x: 0, y: 0 };
  return {
    x: (clientX - rect.left - panX.value) / zoom.value,
    y: (clientY - rect.top - panY.value) / zoom.value,
  };
}

function fitView() {
  if (!canvasEl.value || flowNodes.value.length === 0) {
    panX.value = 48;
    panY.value = 68;
    zoom.value = 1;
    return;
  }
  const rect = canvasEl.value.getBoundingClientRect();
  const minX = Math.min(...flowNodes.value.map((n) => n.x));
  const minY = Math.min(...flowNodes.value.map((n) => n.y));
  const maxX = Math.max(...flowNodes.value.map((n) => n.x + NODE_W));
  const maxY = Math.max(...flowNodes.value.map((n) => n.y + NODE_H));
  const contentW = Math.max(200, maxX - minX);
  const contentH = Math.max(120, maxY - minY);
  const pad = 72;
  const nextZoom = Math.min(
    1.15,
    Math.max(0.45, Math.min((rect.width - pad * 2) / contentW, (rect.height - pad * 2) / contentH))
  );
  zoom.value = Math.round(nextZoom * 100) / 100;
  panX.value = Math.round((rect.width - contentW * zoom.value) / 2 - minX * zoom.value);
  panY.value = Math.round((rect.height - contentH * zoom.value) / 2 - minY * zoom.value);
}

function autoArrangeNodes() {
  if (flowNodes.value.length === 0) return;
  pushHistory();
  // Topological column layout (Triggers -> Framework -> Database -> Actions)
  const colOrder: Record<FlowNodeCategory, number> = {
    trigger: 0,
    framework: 1,
    database: 2,
    action: 3,
  };
  const cols: FlowNode[][] = [[], [], [], []];
  for (const n of flowNodes.value) {
    cols[colOrder[n.category]].push(n);
  }
  cols.forEach((group, cIdx) => {
    group.forEach((n, rIdx) => {
      n.x = 48 + cIdx * 280;
      n.y = 70 + rIdx * 136;
    });
  });
  nextTick(fitView);
}

function openNodeBrowser(fromNodeId: string | null = null, tab: 'nodes' | 'templates' = 'nodes') {
  if (!nodeBrowserOpen.value) browserOpener = document.activeElement as HTMLElement | null;
  chainFromNodeId.value = fromNodeId;
  browserTab.value = tab;
  browserSearch.value = '';
  nodeBrowserOpen.value = true;
  // Move focus into the picker: the search box on the Steps tab, otherwise the first control.
  nextTick(() => {
    if (browserInputRef.value) browserInputRef.value.focus();
    else browserEl.value?.querySelector<HTMLElement>('button')?.focus();
  });
}

/** Close the step picker and give focus back to whatever opened it. */
function closeNodeBrowser() {
  nodeBrowserOpen.value = false;
  chainFromNodeId.value = null;
  const opener = browserOpener;
  browserOpener = null;
  if (opener && document.contains(opener)) nextTick(() => opener.focus());
}

async function loadSharedTemplate(event:Event) {
  const input=event.target as HTMLInputElement;
  const file=input.files?.[0];
  input.value='';
  if(!file) return;
  try {
    if(file.size>512*1024) throw Error('Template exceeds 512 KiB.');
    const tpl=parseTemplate(await file.text());
    const answer=await askUser({title:`Load ${tpl.label}?`,
      message:`Replace the canvas with ${tpl.nodes.length} steps and use ${tpl.framework} with ${tpl.driver}? Check the generated Lua before saving.`,
      buttons:[{id:'cancel',label:'Cancel'},{id:'apply',label:'Load template',kind:'primary'}]});
    if(answer!=='apply') return;
    pushHistory();
    addTemplateTables(tpl.nodes);
    flowNodes.value=tpl.nodes;
    flowEdges.value=tpl.edges;
    flowStudioState.framework=tpl.framework;
    flowStudioState.dbDriver=tpl.driver;
    activeNodeId.value=null;
    selectedNodeIds.value=[];
    selectedEdgeId.value=null;
    closeNodeBrowser();
    nextTick(fitView);
  } catch(e){emit('toast',String(e));}
}
async function copyTemplate() {
  try {
    const text=exportTemplate(props.resourceName || 'Flow',flowNodes.value,flowEdges.value,flowStudioState.framework,flowStudioState.dbDriver);
    await navigator.clipboard.writeText(text);
    emit('toast','Flow copied. Save as a .json file to share.');
  } catch(e){emit('toast',String(e));}
}

function loadTemplate(tplId: string) {
  if(tplId==='shop-purchase'){shopRequested.value++;return}
  const tpl = FLOW_TEMPLATES.find((t) => t.id === tplId);
  if (!tpl) return;
  pushHistory();
  const built = tpl.build();
  addTemplateTables(built.nodes);
  // Space nodes cleanly for generous readability
  built.nodes.forEach((n) => {
    n.x = Math.round(n.x * 1.15);
  });
  flowNodes.value = built.nodes;
  flowEdges.value = built.edges;
  activeNodeId.value = null;
  selectedNodeIds.value = [];
  selectedEdgeId.value = null;
  nodeBrowserOpen.value = false;
  nextTick(fitView);
}

function addStudioAction(e:Event){
  const el=e.target as HTMLSelectElement
  const action=studioActions.value.find(a=>a.ref===el.value)
  el.value=''
  if(!action)return
  addNodeFromBrowser('act_event')
  const node=selectedNode.value
  if(node?.kind==='act_event'){node.title=action.label;node.config.event=action.event}
}
function addNodeFromBrowser(kind: FlowNodeKind) {
  pushHistory();
  const anchor = chainFromNodeId.value
    ? flowNodes.value.find((n) => n.id === chainFromNodeId.value)
    : selectedNode.value;
  let x = 140;
  let y = 140;
  if (anchor) {
    x = anchor.x + 280;
    y = anchor.y;
  } else if (canvasEl.value) {
    const rect = canvasEl.value.getBoundingClientRect();
    const center = screenToWorld(rect.left + rect.width / 2, rect.top + rect.height / 2);
    x = Math.round((center.x - NODE_W / 2) / 16) * 16;
    y = Math.round((center.y - NODE_H / 2) / 16) * 16;
  }

  const node = createFlowNode(kind, x, y);
  flowNodes.value = [...flowNodes.value, node];
  if (anchor&&allowConnection(anchor,node)) {
    flowEdges.value = [
      ...flowEdges.value,
      { id: `e_${Date.now()}`, from: anchor.id, to: node.id },
    ];
  }
  activeNodeId.value = node.id;
  selectedNodeIds.value = [node.id];
  selectedEdgeId.value = null;
  nodeBrowserOpen.value = false;
  chainFromNodeId.value = null;
}

function deleteSelectedNodes(specificId?: string) {
  const ids = new Set(specificId ? [specificId] : selectedNodeIds.value.length ? selectedNodeIds.value : activeNodeId.value ? [activeNodeId.value] : []);
  if (ids.size === 0) return;
  pushHistory();
  flowNodes.value = flowNodes.value.filter((n) => !ids.has(n.id));
  flowEdges.value = flowEdges.value.filter((e) => !ids.has(e.from) && !ids.has(e.to));
  selectedNodeIds.value = selectedNodeIds.value.filter((id) => !ids.has(id));
  if (activeNodeId.value && ids.has(activeNodeId.value)) activeNodeId.value = null;
  selectedEdgeId.value = null;
}

// ---------- Canvas Pan (Middle/Right/Space Drag) & Marquee (Left Drag) ----------
function onCanvasPointerDown(ev: PointerEvent) {
  // Middle mouse (1), Right mouse (2), or Space + Left mouse => Smooth Pan!
  if (ev.button === 1 || ev.button === 2 || (ev.button === 0 && spaceHeld.value)) {
    ev.preventDefault();
    isPanning.value = true;
    const startX = ev.clientX;
    const startY = ev.clientY;
    const origPanX = panX.value;
    const origPanY = panY.value;

    function onMove(e: PointerEvent) {
      panX.value = origPanX + (e.clientX - startX);
      panY.value = origPanY + (e.clientY - startY);
    }
    function onUp() {
      isPanning.value = false;
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    }
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    return;
  }

  // Left click on empty canvas => Rubberband Drag-to-Select Marquee!
  if (ev.button === 0) {
    const startW = screenToWorld(ev.clientX, ev.clientY);
    let dragged = false;

    function onMove(e: PointerEvent) {
      const curW = screenToWorld(e.clientX, e.clientY);
      const x = Math.min(startW.x, curW.x);
      const y = Math.min(startW.y, curW.y);
      const w = Math.abs(curW.x - startW.x);
      const h = Math.abs(curW.y - startW.y);
      if (!dragged && (w > 5 || h > 5)) dragged = true;
      if (!dragged) return;
      marquee.value = { x, y, w, h };

      const hits: string[] = [];
      for (const n of flowNodes.value) {
        if (n.x < x + w && n.x + NODE_W > x && n.y < y + h && n.y + NODE_H > y) {
          hits.push(n.id);
        }
      }
      selectedNodeIds.value = hits;
      activeNodeId.value = hits.length === 1 ? hits[0] : null;
      selectedEdgeId.value = null;
    }

    function onUp() {
      if (!dragged) {
        selectedNodeIds.value = [];
        activeNodeId.value = null;
        selectedEdgeId.value = null;
        nodeBrowserOpen.value = false;
        dropMenu.value = null;
      }
      marquee.value = null;
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    }
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  }
}

function onCanvasWheel(ev: WheelEvent) {
  ev.preventDefault();
  if (!canvasEl.value) return;
  const rect = canvasEl.value.getBoundingClientRect();
  const mouseX = ev.clientX - rect.left;
  const mouseY = ev.clientY - rect.top;
  const worldBeforeX = (mouseX - panX.value) / zoom.value;
  const worldBeforeY = (mouseY - panY.value) / zoom.value;

  const factor = ev.deltaY < 0 ? 1.1 : 0.91;
  const nextZ = Math.min(1.8, Math.max(0.4, Math.round(zoom.value * factor * 100) / 100));
  zoom.value = nextZ;
  panX.value = Math.round(mouseX - worldBeforeX * nextZ);
  panY.value = Math.round(mouseY - worldBeforeY * nextZ);
}

// ---------- Drag Node(s) ----------
function startDragNode(ev: PointerEvent, node: FlowNode) {
  if (ev.button === 1 || ev.button === 2 || spaceHeld.value) {
    onCanvasPointerDown(ev);
    return;
  }
  ev.stopPropagation();
  selectedEdgeId.value = null;

  if (ev.shiftKey) {
    if (selectedNodeIds.value.includes(node.id)) {
      selectedNodeIds.value = selectedNodeIds.value.filter((id) => id !== node.id);
    } else {
      selectedNodeIds.value = [...selectedNodeIds.value, node.id];
    }
    activeNodeId.value = node.id;
    return;
  }

  if (!selectedNodeIds.value.includes(node.id)) {
    selectedNodeIds.value = [node.id];
  }
  activeNodeId.value = node.id;

  const moving = flowNodes.value.filter((n) => selectedNodeIds.value.includes(n.id));
  const origins = new Map(moving.map((n) => [n.id, { x: n.x, y: n.y }]));
  const startX = ev.clientX;
  const startY = ev.clientY;
  let moved = false;

  function onMove(e: PointerEvent) {
    const dx = (e.clientX - startX) / zoom.value;
    const dy = (e.clientY - startY) / zoom.value;
    if (!moved && (Math.abs(dx) > 3 || Math.abs(dy) > 3)) {
      moved = true;
      pushHistory();
    }
    if (!moved) return;
    for (const n of moving) {
      const o = origins.get(n.id)!;
      n.x = Math.round((o.x + dx) / 16) * 16;
      n.y = Math.round((o.y + dy) / 16) * 16;
    }
  }
  function onUp() {
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
  }
  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
}

// ---------- Drag Live Bezier Wire from Output Port to Input Port ----------
function startDragWire(ev: PointerEvent, fromNode: FlowNode) {
  ev.stopPropagation();
  ev.preventDefault();
  const x1 = fromNode.x + NODE_W;
  const y1 = fromNode.y + NODE_H / 2;
  let moved = false;
  const startScreenX = ev.clientX;
  const startScreenY = ev.clientY;

  draftWire.value = { fromId: fromNode.id, x1, y1, x2: x1 + 24, y2: y1 };

  function onMove(e: PointerEvent) {
    if (Math.hypot(e.clientX - startScreenX, e.clientY - startScreenY) > 6) moved = true;
    const pt = screenToWorld(e.clientX, e.clientY);
    if (draftWire.value) {
      draftWire.value.x2 = pt.x;
      draftWire.value.y2 = pt.y;
    }
  }

  function onUp(e: PointerEvent) {
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);

    if (!moved) {
      // Quick click on '+' output handle opens the searchable Node Browser chained from this node!
      draftWire.value = null;
      openNodeBrowser(fromNode.id, 'nodes');
      return;
    }

    const pt = screenToWorld(e.clientX, e.clientY);
    const target = flowNodes.value.find(
      (n) =>
        n.id !== fromNode.id &&
        pt.x >= n.x - 24 &&
        pt.x <= n.x + NODE_W + 12 &&
        pt.y >= n.y - 16 &&
        pt.y <= n.y + NODE_H + 16
    );
    if (!target) {
      // Dropped on empty space: offer the steps that could go right there.
      draftWire.value = null;
      openDropMenu(e.clientX, e.clientY, fromNode.id);
      return;
    }
    if(!allowConnection(fromNode,target)&&target.category!=='trigger'){
      emit('toast','These steps use incompatible sides or data. Check the Steps list for valid connections.')
      draftWire.value=null
      return
    }
    if (target.category === 'trigger') {
      emit('toast', 'A “Starts when…” step begins its own chain, so nothing can lead into it.');
      draftWire.value = null;
      return;
    }
    if (target) {
      const exists = flowEdges.value.some((ed) => ed.from === fromNode.id && ed.to === target.id);
      if (!exists) {
        pushHistory();
        flowEdges.value = [
          ...flowEdges.value,
          { id: `e_${Date.now()}`, from: fromNode.id, to: target.id },
        ];
      }
    }
    draftWire.value = null;
  }

  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
}

function bezierPath(x1: number, y1: number, x2: number, y2: number): string {
  const dx = Math.max(54, Math.abs(x2 - x1) * 0.48);
  return `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`;
}

function edgePath(fromId: string, toId: string): string {
  const a = flowNodes.value.find((n) => n.id === fromId);
  const b = flowNodes.value.find((n) => n.id === toId);
  if (!a || !b) return '';
  return bezierPath(a.x + NODE_W, a.y + NODE_H / 2, b.x, b.y + NODE_H / 2);
}

function edgeMidpoint(fromId: string, toId: string) {
  const a = flowNodes.value.find((n) => n.id === fromId);
  const b = flowNodes.value.find((n) => n.id === toId);
  if (!a || !b) return { x: 0, y: 0 };
  return {
    x: (a.x + NODE_W + b.x) / 2,
    y: (a.y + b.y + NODE_H) / 2,
  };
}

function removeEdge(edgeId: string) {
  pushHistory();
  flowEdges.value = flowEdges.value.filter((e) => e.id !== edgeId);
  if (selectedEdgeId.value === edgeId) selectedEdgeId.value = null;
}

/** Click (or Enter / Space) on a connection selects it. Clicking it again lets go of it. */
function selectEdge(edgeId: string) {
  if (selectedEdgeId.value === edgeId) {
    selectedEdgeId.value = null;
    return;
  }
  selectedEdgeId.value = edgeId;
  selectedNodeIds.value = [];
  activeNodeId.value = null;
  nodeBrowserOpen.value = false;
}

function onEdgePointerDown(ev: PointerEvent) {
  // A plain left press belongs to the connection. Middle, right and Space-drag still pan the canvas.
  if (ev.button === 0 && !spaceHeld.value) ev.stopPropagation();
}

/** The two strokes of the small remove mark, drawn at the middle of a connection. */
function edgeCrossPath(fromId: string, toId: string): string {
  const { x, y } = edgeMidpoint(fromId, toId);
  return `M ${x - 3.5} ${y - 3.5} l 7 7 M ${x + 3.5} ${y - 3.5} l -7 7`;
}

/** Keyboard on a focused step: Enter or Space opens its settings. */
function selectNodeFromKeyboard(node: FlowNode) {
  selectedNodeIds.value = [node.id];
  activeNodeId.value = node.id;
  selectedEdgeId.value = null;
}

// ---------- SQL Schema Helpers ----------
function createTable() {
  const clean = newTableName.value.trim().toLowerCase().replace(/[^a-z0-9_]/g, '_');
  if (!clean) return;
  const id = `tbl_${Date.now()}`;
  sqlTables.value.push({
    id,
    name: clean,
    description: '',
    columns: [
      { id: `c_${Date.now()}_1`, name: 'id', type: 'INT', primary: true, autoInc: true, notNull: true },
      { id: `c_${Date.now()}_2`, name: 'char_id', type: 'VARCHAR(64)', notNull: true },
    ],
  });
  selectedTableId.value = id;
  newTableName.value = '';
}

async function deleteTable(id: string) {
  const table = sqlTables.value.find((t) => t.id === id);
  if (!table||table.fromSource) return;
  // A table with columns is real work, and there is no undo here.
  if (table.columns.length > 0) {
    const answer = await askUser({
      title: `Delete the table ${table.name}?`,
      message: `Its ${table.columns.length} ${table.columns.length === 1 ? 'column goes' : 'columns go'} with it. This cannot be undone.`,
      buttons: [
        { id: 'cancel', label: 'Cancel', kind: 'primary' },
        { id: 'delete', label: 'Delete Table', kind: 'danger' },
      ],
    });
    if (answer !== 'delete') return;
  }
  sqlTables.value = sqlTables.value.filter((t) => t.id !== id);
  if (selectedTableId.value === id) selectedTableId.value = sqlTables.value[0]?.id ?? null;
}

function addColumn(preset?: { name: string; type: 'INT' | 'VARCHAR(64)' | 'VARCHAR(128)' | 'DECIMAL(10,2)' | 'BOOLEAN' | 'TEXT' | 'JSON' | 'TIMESTAMP'; defaultVal?: string }) {
  if (!selectedTable.value) return;
  selectedTable.value.columns.push({
    id: `col_${Date.now()}_${Math.random().toString(36).slice(2, 4)}`,
    name: preset?.name ?? `field_${selectedTable.value.columns.length + 1}`,
    type: preset?.type ?? 'VARCHAR(64)',
    notNull: true,
    defaultVal: preset?.defaultVal,
  });
}

function removeColumn(colId: string) {
  if (!selectedTable.value) return;
  selectedTable.value.columns = selectedTable.value.columns.filter((c) => c.id !== colId);
}

// ---------- Export & Copy ----------
async function copyDrawerCode() {
  try {
    await navigator.clipboard.writeText(activeDrawerCode.value);
  } catch {
    emit('toast', 'Could not copy to the clipboard.');
    return;
  }
  copiedCode.value = true;
  emit('toast', 'Copied the code.');
  window.setTimeout(() => (copiedCode.value = false), 1400);
}

function openActiveDrawerFile() {
  if (['client','server'].includes(codeDrawerTab.value) && compiledFlow.value.issues.length) return emit('toast', compiledFlow.value.issues[0].message);
  if (codeDrawerTab.value === 'server') {
    emit('open-generated-file', { path: 'playground/server/flow.lua', name: 'flow.lua (server)', content: compiledFlow.value.serverLua, context: 'server' });
  } else if (codeDrawerTab.value === 'client') {
    emit('open-generated-file', { path: 'playground/client/flow.lua', name: 'flow.lua (client)', content: compiledFlow.value.clientLua, context: 'client' });
  } else if (codeDrawerTab.value === 'schema') {
    emit('open-generated-file', { path: 'playground/sql/schema.sql', name: 'schema.sql', content: compiledSql.value, context: 'sql' });
  } else {
    emit('open-generated-file', { path: 'playground/server/db.lua', name: 'db.lua', content: compiledDbLua.value, context: 'server' });
  }
}

function exportClientServerFlow() {
  if (compiledFlow.value.issues.length) return emit('toast', compiledFlow.value.issues[0].message);
  emit('open-generated-file', { path: 'playground/client/flow.lua', name: 'flow.lua (client)', content: compiledFlow.value.clientLua, context: 'client' });
  emit('open-generated-file', { path: 'playground/server/flow.lua', name: 'flow.lua (server)', content: compiledFlow.value.serverLua, context: 'server' });
  emit('toast', 'Opened client/flow.lua and server/flow.lua in the editor.');
}

function exportServerDb() {
  emit('open-generated-file', { path: 'playground/sql/schema.sql', name: 'schema.sql', content: compiledSql.value, context: 'sql' });
  emit('open-generated-file', { path: 'playground/server/db.lua', name: 'db.lua', content: compiledDbLua.value, context: 'server' });
  emit('toast', 'Opened sql/schema.sql and server/db.lua in the editor.');
}

// Keyboard shortcuts (Space to pan, Ctrl+Z/Y undo/redo, Delete removes the selected steps or connection)
function onKeyDown(ev: KeyboardEvent) {
  const tag = (ev.target as HTMLElement | null)?.tagName;
  if (tag && ['INPUT', 'TEXTAREA', 'SELECT'].includes(tag)) return;
  // These shortcuts belong to the Logic canvas. In the Database view they would change steps the user cannot see.
  if (flowStudioState.activeView !== 'flow') return;
  if (ev.code === 'Space') {
    spaceHeld.value = true;
  } else if ((ev.ctrlKey || ev.metaKey) && !ev.shiftKey && ev.key.toLowerCase() === 'z') {
    ev.preventDefault();
    undoFlow();
  } else if ((ev.ctrlKey || ev.metaKey) && (ev.key.toLowerCase() === 'y' || (ev.shiftKey && ev.key.toLowerCase() === 'z'))) {
    ev.preventDefault();
    redoFlow();
  } else if (ev.key === 'Delete' || ev.key === 'Backspace') {
    if (selectedEdgeId.value) {
      ev.preventDefault();
      removeEdge(selectedEdgeId.value);
    } else if (selectedNodeIds.value.length || activeNodeId.value) {
      ev.preventDefault();
      deleteSelectedNodes();
    }
  } else if (ev.key === 'Escape') {
    if (nodeBrowserOpen.value) closeNodeBrowser();
    activeNodeId.value = null;
    selectedEdgeId.value = null;
  }
}

function onKeyUp(ev: KeyboardEvent) {
  if (ev.code === 'Space') spaceHeld.value = false;
}

onMounted(() => {
  window.addEventListener('keydown', onKeyDown);
  window.addEventListener('keyup', onKeyUp);
  // Auto-tidy overlapping default layouts so every port is reachable on first open
  const overlaps = flowNodes.value.some((a, i) =>
    flowNodes.value.some((b, j) => j > i && Math.abs(a.x - b.x) < NODE_W + 24 && Math.abs(a.y - b.y) < NODE_H + 16)
  );
  if (overlaps) {
    autoArrangeNodes();
    undoStack.value = [];
  }
  nextTick(fitView);
});
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeyDown);
  window.removeEventListener('keyup', onKeyUp);
});
</script>

<template>
  <div class="flow-studio">
    <!-- Clean Single-Row Studio Top Bar -->
    <header v-if="!embedded || flowStudioState.activeView === 'flow'" class="flow-bar">
      <div v-if="!embedded" class="seg">
        <button
          type="button"
          :class="{ active: flowStudioState.activeView === 'flow' }"
          :aria-pressed="flowStudioState.activeView === 'flow'"
          @click="flowStudioState.activeView = 'flow'"
        >
          <Workflow :size="14" aria-hidden="true" /> Logic
        </button>
        <button
          type="button"
          :class="{ active: flowStudioState.activeView === 'sql' }"
          :aria-pressed="flowStudioState.activeView === 'sql'"
          @click="flowStudioState.activeView = 'sql'"
        >
          <Database :size="14" aria-hidden="true" /> Database ({{ sqlTables.length }})
        </button>
      </div>

      <button
        v-if="flowStudioState.activeView === 'flow'"
        type="button"
        class="add-node-cta"
        title="Add a step. If a step is selected, the new one is connected after it."
        @click="openNodeBrowser(activeNodeId, 'nodes')"
      >
        <Plus :size="14" aria-hidden="true" /> Add Step
      </button>
      <button
        v-if="flowStudioState.activeView === 'flow'"
        type="button"
        class="tool-btn"
        title="Start from a ready-made example. This replaces the steps on the canvas."
        @click="openNodeBrowser(null, 'templates')"
      >
        <Sparkles :size="13" aria-hidden="true" /> Templates
      </button>

      <select v-if="flowStudioState.activeView==='flow'&&studioActions.length" aria-label="Plugin actions" class="tool-btn" @change="addStudioAction">
        <option value="">Plugin actions</option><option v-for="a in studioActions" :key="a.ref" :value="a.ref">{{ a.label }} · {{ a.owner }}</option>
      </select>
      <button v-if="flowStudioState.activeView==='flow'" type="button" class="tool-btn" :aria-pressed="listView" @click="listView=!listView;nextTick(fitView)">{{ listView?'Canvas':'Steps & tests' }}</button>
      <template v-if="!embedded">
      <div class="bar-div"></div>

      <div class="driver-pickers">
        <label class="inline-pick">
          <span>Framework</span>
          <select v-model="flowStudioState.framework">
            <option value="feather">Feather</option>
            <option value="vorp">VORP</option>
            <option value="bcc">BCC</option>
            <option value="rsg">RSG</option>
            <option value="standalone">Standalone</option>
          </select>
        </label>
        <label class="inline-pick">
          <span>Database library</span>
          <select v-model="flowStudioState.dbDriver">
            <option value="oxmysql">oxmysql</option>
            <option value="feather-mysql">Feather MySQL</option>
            <option value="feathersql">FeatherSQL (legacy, unverified)</option>
          </select>
        </label>
      </div>

      <div class="spacer"></div>

      <button
        type="button"
        class="tool-btn"
        :class="{ active: codeDrawerOpen }"
        :aria-pressed="codeDrawerOpen"
        title="Show or hide the code these steps and tables produce"
        @click="codeDrawerOpen = !codeDrawerOpen"
      >
        <Code2 :size="14" aria-hidden="true" /> Code
      </button>
      <button
        type="button"
        class="tool-btn"
        title="Adds these scripts and the database library to fxmanifest.lua"
        @click="emit('wire-manifest', { dbDriver: flowStudioState.dbDriver, includeNui: true })"
      >
        <Sparkles :size="13" aria-hidden="true" /> Add to fxmanifest
      </button>
      <button
        v-if="flowStudioState.activeView === 'flow'"
        type="button"
        class="btn-primary"
        title="Opens client/flow.lua and server/flow.lua in the editor"
        @click="exportClientServerFlow"
      >
        <Code2 :size="14" aria-hidden="true" /> Open Lua Files
      </button>
      <button
        v-else
        type="button"
        class="btn-primary"
        title="Opens sql/schema.sql and server/db.lua in the editor"
        @click="exportServerDb"
      >
        <FileCode2 :size="14" aria-hidden="true" /> Open SQL Files
      </button>
      </template>
    </header>

    <div v-if="compiledFlow.issues.length" class="fn-issue" role="status">{{ compiledFlow.issues.length }} logic issues · {{ compiledFlow.issues[0].message }}</div>
    <div v-else-if="compiledFlow.warnings.length&&flowStudioState.activeView==='flow'" class="fn-issue" role="status">{{ compiledFlow.warnings.map(w=>w.message).join(' ') }}</div>
    <details v-if="compiledFlow.policies.length && flowStudioState.activeView==='flow'" class="fn-issue fn-policy">
      <summary>Custom account changes need a server check</summary>
      <p>For a purchase, choose Shop Purchase to get receipts and recovery. For custom actions, earlier steps can still take effect if a later step fails.</p>
      <p>Handle each event on the server with <code>AddEventHandler</code>. Check the player and consume one entitlement before calling <code>decide(true)</code>. Never register these as network events.</p>
      <code v-for="policy of compiledFlow.policies" :key="policy">{{ policy }} (player, characterId, decide)</code>
    </details>
    <!-- Main Studio Stage + Optional Full-Width Bottom Code Drawer -->
    <div class="studio-body">
      <!-- VIEW 1: Logic canvas (pan and zoom) -->
      <LogicList v-if="flowStudioState.activeView==='flow'&&listView" :resource="resourceName" :describe="describeNode" @history="pushHistory" @edit="editStep" @source="findStep" @remove="removeEdge" />
      <div
        v-else-if="flowStudioState.activeView === 'flow'"
        ref="canvasEl"
        class="flow-canvas"
        :class="{ panning: isPanning || spaceHeld }"
        @pointerdown="onCanvasPointerDown"
        @wheel="onCanvasWheel"
        @contextmenu.prevent
      >
        <!-- Infinite Transformed World Plane -->
        <div
          class="world-plane"
          :style="{ transform: `translate(${panX}px, ${panY}px) scale(${zoom})` }"
        >
          <!-- Rubberband Drag-to-Select Marquee -->
          <div
            v-if="marquee"
            class="marquee-box"
            :style="{
              left: `${marquee.x}px`,
              top: `${marquee.y}px`,
              width: `${marquee.w}px`,
              height: `${marquee.h}px`,
            }"
          ></div>

          <!-- Connections. A click selects one; Delete or its remove button takes it away. -->
          <svg class="edges-svg" role="group" aria-label="Connections between steps">
            <template v-for="edge in flowEdges" :key="edge.id">
              <g
                class="edge-group"
                :class="{ selected: selectedEdgeId === edge.id }"
                role="button"
                tabindex="0"
                :aria-pressed="selectedEdgeId === edge.id"
                :aria-label="edgeLabel(edge)"
                @pointerdown="onEdgePointerDown"
                @click.stop="selectEdge(edge.id)"
                @keydown.enter.prevent.stop="selectEdge(edge.id)"
                @keydown.space.prevent.stop="selectEdge(edge.id)"
              >
                <title>Click to select this connection, then press Delete to remove it</title>
                <path :d="edgePath(edge.from, edge.to)" class="edge-hit" />
                <path :d="edgePath(edge.from, edge.to)" class="edge-line" />
              </g>
              <g
                v-if="selectedEdgeId === edge.id"
                class="edge-del"
                role="button"
                tabindex="0"
                aria-label="Remove this connection"
                @pointerdown.stop
                @click.stop="removeEdge(edge.id)"
                @keydown.enter.prevent.stop="removeEdge(edge.id)"
                @keydown.space.prevent.stop="removeEdge(edge.id)"
              >
                <title>Remove this connection</title>
                <circle
                  :cx="edgeMidpoint(edge.from, edge.to).x"
                  :cy="edgeMidpoint(edge.from, edge.to).y"
                  r="10"
                  class="edge-del-bg"
                />
                <path :d="edgeCrossPath(edge.from, edge.to)" class="edge-del-x" />
              </g>
            </template>

            <!-- Live Animated Wire Being Dragged -->
            <path
              v-if="draftWire"
              :d="bezierPath(draftWire.x1, draftWire.y1, draftWire.x2, draftWire.y2)"
              class="edge-draft"
            />
          </svg>

          <!-- Steps -->
          <div
            v-for="node in flowNodes"
            :key="node.id"
            class="flow-node"
            :class="[
              `cat-border-${node.category}`,
              {
                selected: selectedNodeIds.includes(node.id) || activeNodeId === node.id,
                'drop-ready': Boolean(draftWire && draftWire.fromId !== node.id && node.category !== 'trigger'),
                'has-issue': Boolean(nodeIssue(node)),
              },
            ]"
            :style="{ left: `${node.x}px`, top: `${node.y}px`, width: `${NODE_W}px`, minHeight: `${NODE_H}px` }"
            role="button"
            tabindex="0"
            :aria-pressed="selectedNodeIds.includes(node.id) || activeNodeId === node.id"
            :aria-label="`${describeNode(node)}. ${CATEGORY_LABELS[node.category]} step. Press Enter to change its settings.`"
            @pointerdown="startDragNode($event, node)"
            @keydown.enter.self.prevent="selectNodeFromKeyboard(node)"
            @keydown.space.self.prevent="selectNodeFromKeyboard(node)"
          >
            <!-- Left handle: where the previous step connects in. A “Starts when…” step has none. -->
            <span
              v-if="node.category !== 'trigger'"
              class="port-in"
              title="The step before connects here"
              aria-hidden="true"
            ></span>

            <div class="fn-head">
              <span class="fn-ico-box" :class="`bg-${node.category}`" aria-hidden="true">
                <Zap v-if="node.category === 'trigger'" :size="14" />
                <Layers v-else-if="node.category === 'framework'" :size="14" />
                <Database v-else-if="node.category === 'database'" :size="14" />
                <Send v-else :size="14" />
              </span>
              <span class="fn-kicker" :class="node.category === 'trigger' ? 'k-when' : 'k-then'">
                {{ node.category === 'trigger' ? 'When' : 'Then' }}
              </span>
              <span class="fn-title">{{ node.title }}</span>
              <span class="side-chip" :class="`side-${node.side}`" :title="SIDE_LABELS[node.side]">{{ SIDE_SHORT[node.side] }}</span>
            </div>

            <div class="fn-say">{{ describeNode(node) }}</div>

            <div v-if="nodeIssue(node)" class="fn-issue" role="note">{{ nodeIssue(node) }}</div>
            <div v-else-if="isFromCode(node) && node.category === 'trigger' && !hasOutgoing(node.id)" class="fn-sub">
              {{ node.subtitle }} · runs your own code
            </div>
            <div v-else class="fn-sub">{{ node.subtitle }}</div>

            <!-- Right handle: drag to connect to another step, or click / press Enter to add the next step -->
            <button
              type="button"
              class="port-out"
              title="Then…  Drag to an empty spot to choose what happens next, drag onto a step to connect it, or click"
              :aria-label="`Add the next step after ${node.title}`"
              @pointerdown="startDragWire($event, node)"
              @keydown.enter.prevent.stop="openNodeBrowser(node.id, 'nodes')"
              @keydown.space.prevent.stop="openNodeBrowser(node.id, 'nodes')"
            >
              <Plus :size="13" aria-hidden="true" />
            </button>
          </div>
        </div>

        <!-- Nothing on the canvas yet -->
        <div v-if="flowNodes.length === 0" class="canvas-empty" @pointerdown.stop>
          <Workflow :size="22" aria-hidden="true" />
          <strong>No steps yet</strong>
          <span>Add a step to say when something happens and what to do next, or start from a template.</span>
          <div class="canvas-empty-btns">
            <button type="button" class="add-node-cta" @click="openNodeBrowser(null, 'nodes')">
              <Plus :size="14" aria-hidden="true" /> Add Step
            </button>
            <button type="button" class="tool-btn" @click="openNodeBrowser(null, 'templates')">
              <Sparkles :size="13" aria-hidden="true" /> Templates
            </button>
          </div>
        </div>

        <!-- Canvas controls, bottom left -->
        <div class="canvas-hud" role="toolbar" aria-label="Canvas controls" @pointerdown.stop>
          <button type="button" :disabled="undoStack.length === 0" title="Undo (Ctrl+Z)" aria-label="Undo" @click="undoFlow"><Undo2 :size="15" aria-hidden="true" /></button>
          <button type="button" :disabled="redoStack.length === 0" title="Redo (Ctrl+Y)" aria-label="Redo" @click="redoFlow"><Redo2 :size="15" aria-hidden="true" /></button>
          <div class="hud-div"></div>
          <button type="button" title="Zoom out" aria-label="Zoom out" @click="zoom = Math.max(0.4, +(zoom - 0.15).toFixed(2))"><ZoomOut :size="15" aria-hidden="true" /></button>
          <span class="mono hud-pct" :aria-label="`Zoom ${Math.round(zoom * 100)} percent`">{{ Math.round(zoom * 100) }}%</span>
          <button type="button" title="Zoom in" aria-label="Zoom in" @click="zoom = Math.min(1.8, +(zoom + 0.15).toFixed(2))"><ZoomIn :size="15" aria-hidden="true" /></button>
          <div class="hud-div"></div>
          <button type="button" title="Show every step in view" @click="fitView"><Maximize :size="14" aria-hidden="true" /> Fit</button>
          <button type="button" title="Line the steps up in tidy columns" @click="autoArrangeNodes"><LayoutGrid :size="14" aria-hidden="true" /> Arrange</button>
        </div>

        <div class="canvas-help" role="status">
          <template v-if="selectedEdgeId">
            Connection selected. Press <span class="kbd">Delete</span> to remove it, or <span class="kbd">Esc</span> to keep it.
          </template>
          <template v-else-if="issueCount">
            {{ issueCount }} {{ issueCount === 1 ? 'step needs' : 'steps need' }} attention. Look for the yellow notes on the steps.
          </template>
          <template v-else>
            Every chain starts with a <strong>When</strong> step. Drag its <strong>+</strong> to an empty spot to choose what happens next.
            Scroll to zoom, hold <span class="kbd">Space</span> and drag to move.
          </template>
        </div>

        <!-- Pick the next step where a connection was dropped -->
        <div
          v-if="dropMenu"
          class="drop-menu"
          role="dialog"
          aria-label="What should happen next?"
          :style="{ left: `${dropMenu.left}px`, top: `${dropMenu.top}px` }"
          @pointerdown.stop
          @keydown.esc.stop.prevent="dropMenu = null"
        >
          <div class="dm-head">
            <strong>What should happen next?</strong>
            <button type="button" class="icon-x" title="Cancel (Esc)" aria-label="Cancel" @click="dropMenu = null"><X :size="14" aria-hidden="true" /></button>
          </div>
          <div class="fb-search-wrap">
            <Search :size="13" class="muted" aria-hidden="true" />
            <input
              ref="dropInputRef"
              v-model="dropSearch"
              type="text"
              aria-label="Search steps"
              placeholder="Type: money, item, message, save…"
              @keydown.enter.prevent="onDropMenuEnter"
            />
          </div>
          <div class="dm-list">
            <template v-if="dropOptions.suggested.length">
              <div class="dm-sec">Usually next</div>
              <button
                v-for="item in dropOptions.suggested"
                :key="item.kind"
                type="button"
                class="fb-item"
                @click="pickDropOption(item.kind)"
              >
                <span class="fn-ico-box" :class="`bg-${item.category}`" aria-hidden="true">
                  <Layers v-if="item.category === 'framework'" :size="13" />
                  <Database v-else-if="item.category === 'database'" :size="13" />
                  <Send v-else :size="13" />
                </span>
                <div class="fb-item-txt">
                  <strong>{{ item.title }}</strong>
                  <span>{{ item.subtitle }}</span>
                </div>
              </button>
            </template>
            <template v-if="dropOptions.others.length">
              <div class="dm-sec">{{ dropOptions.suggested.length ? 'Everything else' : 'Steps' }}</div>
              <button
                v-for="item in dropOptions.others"
                :key="item.kind"
                type="button"
                class="fb-item"
                @click="pickDropOption(item.kind)"
              >
                <span class="fn-ico-box" :class="`bg-${item.category}`" aria-hidden="true">
                  <Layers v-if="item.category === 'framework'" :size="13" />
                  <Database v-else-if="item.category === 'database'" :size="13" />
                  <Send v-else :size="13" />
                </span>
                <div class="fb-item-txt">
                  <strong>{{ item.title }}</strong>
                  <span>{{ item.subtitle }}</span>
                </div>
              </button>
            </template>
            <p v-if="!dropOptions.suggested.length && !dropOptions.others.length" class="fb-empty">No steps match. Try another word.</p>
          </div>
        </div>

        <!-- Step picker (left overlay, only while open) -->
        <aside
          v-if="nodeBrowserOpen"
          ref="browserEl"
          class="floating-browser"
          role="dialog"
          :aria-label="browserTab === 'nodes' ? 'Add a step' : 'Start from a template'"
          @pointerdown.stop
          @keydown.esc.stop.prevent="closeNodeBrowser"
        >
          <div class="fb-head">
            <div class="fb-tabs">
              <button type="button" :class="{ active: browserTab === 'nodes' }" :aria-pressed="browserTab === 'nodes'" @click="browserTab = 'nodes'">Steps</button>
              <button type="button" :class="{ active: browserTab === 'templates' }" :aria-pressed="browserTab === 'templates'" @click="browserTab = 'templates'">Templates</button>
            </div>
            <button type="button" class="icon-x" title="Close (Esc)" aria-label="Close" @click="closeNodeBrowser"><X :size="15" aria-hidden="true" /></button>
          </div>

          <template v-if="browserTab === 'nodes'">
            <div class="fb-search-wrap">
              <Search :size="14" class="muted" aria-hidden="true" />
              <input
                ref="browserInputRef"
                v-model="browserSearch"
                type="text"
                aria-label="Search steps"
                placeholder="Search steps, for example: money, item, database"
              />
            </div>

            <div class="fb-cats" role="group" aria-label="Kind of step">
              <button type="button" :class="{ active: browserCategory === 'all' }" :aria-pressed="browserCategory === 'all'" @click="browserCategory = 'all'">All</button>
              <button v-if="!chainFromNodeId" type="button" :class="{ active: browserCategory === 'trigger' }" :aria-pressed="browserCategory === 'trigger'" @click="browserCategory = 'trigger'">Starts when…</button>
              <button type="button" :class="{ active: browserCategory === 'framework' }" :aria-pressed="browserCategory === 'framework'" @click="browserCategory = 'framework'">Player</button>
              <button type="button" :class="{ active: browserCategory === 'database' }" :aria-pressed="browserCategory === 'database'" @click="browserCategory = 'database'">Saved data</button>
              <button type="button" :class="{ active: browserCategory === 'action' }" :aria-pressed="browserCategory === 'action'" @click="browserCategory = 'action'">Show</button>
            </div>

            <div class="fb-list">
              <p v-if="filteredCatalog.length === 0" class="fb-empty" role="status">
                No steps match. Try another word, or choose All.
              </p>
              <button
                v-for="item in filteredCatalog"
                :key="item.kind"
                type="button"
                class="fb-item"
                @click="addNodeFromBrowser(item.kind)"
              >
                <span class="fn-ico-box" :class="`bg-${item.category}`" aria-hidden="true">
                  <Zap v-if="item.category === 'trigger'" :size="14" />
                  <Layers v-else-if="item.category === 'framework'" :size="14" />
                  <Database v-else-if="item.category === 'database'" :size="14" />
                  <Send v-else :size="14" />
                </span>
                <div class="fb-item-txt">
                  <strong>{{ item.title }}</strong>
                  <span>{{ item.subtitle }}</span>
                </div>
                <ChevronRight :size="14" class="muted" aria-hidden="true" />
              </button>
            </div>
          </template>

          <div v-else class="fb-list">
            <label class="fb-tpl-card">Import shared template <input type="file" accept=".json" @change="loadSharedTemplate"></label>
            <button class="fb-tpl-card" type="button" @click="copyTemplate">Copy this flow as JSON</button>
            <p class="fb-empty">Picking a template replaces the steps on the canvas. Ctrl+Z brings them back.</p>
            <button
              v-for="tpl in FLOW_TEMPLATES"
              :key="tpl.id"
              type="button"
              class="fb-tpl-card"
              @click="loadTemplate(tpl.id)"
            >
              <strong>{{ tpl.label }}</strong>
              <span>{{ tpl.desc }}</span>
            </button>
          </div>
        </aside>

        <!-- Step settings (right overlay, only while a step is selected) -->
        <aside
          v-if="selectedNode"
          class="floating-inspector"
          role="region"
          :aria-label="`Settings for ${selectedNode.title}`"
          @pointerdown.stop
        >
          <div class="fi-head">
            <span class="fn-ico-box" :class="`bg-${selectedNode.category}`" aria-hidden="true">
              <Zap v-if="selectedNode.category === 'trigger'" :size="14" />
              <Layers v-else-if="selectedNode.category === 'framework'" :size="14" />
              <Database v-else-if="selectedNode.category === 'database'" :size="14" />
              <Send v-else :size="14" />
            </span>
            <div class="fi-title-wrap">
              <strong>{{ selectedNode.title }}</strong>
              <span class="muted">{{ CATEGORY_LABELS[selectedNode.category] }} · {{ SIDE_LABELS[selectedNode.side] }}</span>
            </div>
            <button type="button" class="icon-x danger" title="Remove step (Delete)" aria-label="Remove this step" @click="deleteSelectedNodes(selectedNode.id)">
              <Trash2 :size="15" aria-hidden="true" />
            </button>
            <button type="button" class="icon-x" title="Close (Esc)" aria-label="Close step settings" @click="activeNodeId = null">
              <X :size="15" aria-hidden="true" />
            </button>
          </div>

          <div class="fi-body">
            <div class="fi-explain">
              <strong>{{ describeNode(selectedNode) }}</strong>
              <span v-if="STEP_HELP[selectedNode.kind]">{{ STEP_HELP[selectedNode.kind] }}</span>
            </div>
            <div v-if="nodeIssue(selectedNode)" class="fn-issue big" role="note">{{ nodeIssue(selectedNode) }}</div>
            <div
              v-if="(selectedNode as any).source"
              class="fi-source"
            >
              <span class="mono">{{ (selectedNode as any).source.fileName }}:{{ (selectedNode as any).source.line }}</span>
              <button
                type="button"
                class="fi-src-btn"
                title="Open this line next to the visual view"
                @click="emit('open-source', { filePath: (selectedNode as any).source.filePath, line: (selectedNode as any).source.line })"
              >
                Open in code
              </button>
            </div>
            <label class="fld">
              <span>Name shown on the step</span>
              <input v-model="selectedNode.title" :disabled="isFromCode(selectedNode)" />
            </label>

            <!-- Hand-built controls for each kind of step -->
            <template v-if="selectedNode.kind==='trigger_local'">
              <label class="fld"><span>Local event from map or prompt</span>
                <input v-model="selectedNode.config.localEvent" :disabled="!canEditStep(selectedNode,'localEvent')" list="location-events" />
                <datalist id="location-events"><option v-for="name in mapEvents" :key="name" :value="name" /></datalist>
              </label>
              <label class="fld"><span>Event sent to the server</span><input v-model="selectedNode.config.serverEvent" :disabled="!canEditStep(selectedNode,'serverEvent')" /></label>
            </template>
            <template v-else-if="selectedNode.kind === 'trigger_nui'">
              <label class="fld">
                <span>Button's action name</span>
                <input v-model="selectedNode.config.callbackName" :disabled="!canEditStep(selectedNode,'callbackName')" class="mono" placeholder="selectItem" />
                <small class="fld-hint">Use the same name you gave the button in the Interface part, under "When clicked, tell Lua".</small>
              </label>
              <label class="fld">
                <span>Event sent to the server</span>
                <input v-model="selectedNode.config.serverEvent" :disabled="!canEditStep(selectedNode,'serverEvent')" class="mono" placeholder="scout:flow:selectItem" />
              </label>
            </template>

            <template v-else-if="selectedNode.kind === 'trigger_prompt'">
              <label class="fld">
                <span>Prompt text</span>
                <input v-model="selectedNode.config.label" :disabled="!canEditStep(selectedNode,'label')" />
              </label>
              <label class="fld">
                <span>Key</span>
                <select v-model="selectedNode.config.controlHash" :disabled="!canEditStep(selectedNode,'controlHash')">
                  <option value="0x760A9C6F" title="INPUT_INTERACT_OPTION1 (0x760A9C6F)">G: Interact</option>
                  <option value="0xCEFD9220" title="INPUT_ENTER (0xCEFD9220)">E: Enter</option>
                  <option value="0xE30CD707" title="INPUT_RELOAD (0xE30CD707)">R: Reload</option>
                  <option value="0xD9D0E1C0" title="INPUT_JUMP (0xD9D0E1C0)">Space: Jump</option>
                  <option value="0x4CC0E2FE" title="INPUT_OPEN_SATCHEL_MENU (0x4CC0E2FE)">B: Open satchel</option>
                </select>
              </label>
              <label v-if="!isFromCode(selectedNode)" class="fld">
                <span>Hold time (ms)</span>
                <input v-model="selectedNode.config.holdMs" type="number" min="100" max="30000" placeholder="1000" />
              </label>
              <label class="fld">
                <span>Where (x, y, z)</span>
                <input v-model="selectedNode.config.coords" :disabled="!canEditStep(selectedNode,'coords')" class="mono" />
              </label>
              <label class="fld">
                <span>How close the player must be (meters)</span>
                <input v-model="selectedNode.config.distance" :disabled="!canEditStep(selectedNode,'distance')" type="number" step="0.5" class="mono" />
              </label>
            </template>

            <template v-else-if="selectedNode.kind === 'fw_money'">
              <div class="fld-row">
                <label class="fld">
                  <span>What to do</span>
                  <select v-model="selectedNode.config.mode" :disabled="!canEditStep(selectedNode,'mode')">
                    <option value="remove">Take from the player</option>
                    <option value="add">Give to the player</option>
                  </select>
                </label>
                <label class="fld">
                  <span>Currency</span>
                  <select v-model="selectedNode.config.currency" :disabled="!canEditStep(selectedNode,'currency')">
                    <option value="cash">Cash</option>
                    <option value="gold">Gold</option>
                  </select>
                </label>
              </div>
              <label class="fld">
                <span>Amount</span>
                <small v-if="isFromCode(selectedNode)" class="fld-hint">{{ !canEditStep(selectedNode,'amount') ? 'View only. This value is calculated in your code.' : (selectedNode as SourcedFlowNode).source?.amountReference ? 'Linked to ' + (selectedNode as SourcedFlowNode).source?.amountReference + '. Changing it updates all uses.' : 'Editable in source' }}</small>
                <input v-model="selectedNode.config.amount" :disabled="!canEditStep(selectedNode,'amount')" type="number" step="1" class="mono" />
              </label>
              <p v-if="flowStudioState.framework === 'feather'" class="fld-hint" role="note">
                Feather handles money in feather-economy. The code Scout writes lists the lines to add to your server's Feather settings so this resource is allowed to change money.
              </p>
              <p v-else-if="!['vorp','rsg','feather'].includes(flowStudioState.framework)" class="fld-hint" role="note">
                Choose VORP, RSG or Feather to generate this step.
              </p>
            </template>

            <template v-else-if="selectedNode.kind === 'fw_item'">
              <div class="fld-row">
                <label class="fld">
                  <span>What to do</span>
                  <select v-model="selectedNode.config.mode" :disabled="!canEditStep(selectedNode,'mode')">
                    <option value="add">Give the item</option>
                    <option value="remove">Take the item</option>
                  </select>
                </label>
                <label class="fld">
                  <span>How many</span>
                  <input v-model="selectedNode.config.count" :disabled="!canEditStep(selectedNode,'count')" type="number" min="1" class="mono" />
                </label>
              </div>
              <label class="fld">
                <span>Item name, as your inventory knows it</span>
                <input v-model="selectedNode.config.item" :disabled="!canEditStep(selectedNode,'item')" class="mono" />
              </label>
              <p v-if="!['vorp','rsg','feather'].includes(flowStudioState.framework)" class="fld-hint" role="note">
                Choose VORP, RSG or Feather to generate this step.
              </p>
            </template>

            <template v-else-if="selectedNode.kind === 'act_notify' && selectedNode.config.sendEvent !== undefined">
              <label class="fld">
                <span>Message name sent to the server</span>
                <input v-model="selectedNode.config.sendEvent" :disabled="!canEditStep(selectedNode,'sendEvent')" class="mono" />
                <small class="fld-hint">
                  The server step listening for this exact name runs next. Renaming that server step renames this too.
                </small>
              </label>
            </template>

            <template v-else-if="selectedNode.kind === 'act_notify'">
              <label class="fld">
                <span>Message shown to the player</span>
                <input v-model="selectedNode.config.message" :disabled="!canEditStep(selectedNode,'message')" placeholder="Item added to your satchel!" />
                <small v-if="isFromCode(selectedNode) && !selectedNode.config.message" class="fld-hint">
                  This message is built while the game runs, so there is no fixed text to change here.
                </small>
              </label>
              <p class="fld-hint">
                Shown as {{ /chat/i.test(selectedNode.config.title ?? '') ? 'a chat message' : 'an on-screen notification' }}.
              </p>
            </template>

            <template v-else-if="selectedNode.kind==='if_rows'">
              <p class="fld-hint">The first wire runs when rows are found. The second runs when the result is empty.</p>
              <p v-for="(wire,i) in flowEdges.filter(e=>e.from===selectedNode?.id)" :key="wire.id">
                {{ i===0?'Rows found':'Empty' }} → {{ flowNodes.find(n=>n.id===wire.to)?.title }}
              </p>
            </template>
            <template v-else-if="selectedNode.kind==='repeat_action'">
              <label class="fld">Repetitions (1 to 20)<input v-model="selectedNode.config.count" :disabled="!canEditStep(selectedNode,'count')" inputmode="numeric"></label>
            </template>
            <template v-else-if="selectedNode.category === 'database'">
              <label v-if="selectedNode.kind==='db_select'" class="fld">Maximum rows<input v-model="selectedNode.config.limit" :disabled="!canEditStep(selectedNode,'limit')" inputmode="numeric"></label>
              <label class="fld">
                <span>Table</span>
                <select v-model="selectedNode.config.table" :disabled="!canEditStep(selectedNode,'table')" class="mono">
                  <option v-for="t in sqlTables" :key="t.id" :value="t.name">{{ t.name }}</option>
                  <option v-if="!sqlTables.some((t) => t.name === selectedNode!.config.table)" :value="selectedNode.config.table">
                    {{ selectedNode.config.table }}
                  </option>
                </select>
                <small v-if="sqlTables.length === 0" class="fld-hint">No tables yet. Add one in the Database part.</small>
              </label>
              <label v-if="selectedNode.config.columns !== undefined" class="fld">
                <span>Columns to fill, separated by commas</span>
                <input v-model="selectedNode.config.columns" :disabled="!canEditStep(selectedNode,'columns')" class="mono" />
              </label>
              <label v-if="selectedNode.config.whereCol !== undefined" class="fld">
                <span>Column that holds the character ID</span>
                <input v-model="selectedNode.config.whereCol" :disabled="!canEditStep(selectedNode,'whereCol')" class="mono" />
                <small class="fld-hint">Only rows that belong to the player's character are used.</small>
              </label>
              <div v-if="selectedNode.config.setCol !== undefined" class="fld" role="group" aria-label="Change a column to a new value">
                <span>Change this column to this value</span>
                <div class="fld-row">
                  <input v-model="selectedNode.config.setCol" :disabled="!canEditStep(selectedNode,'setCol')" class="mono" placeholder="status" aria-label="Column to change" />
                  <input v-model="selectedNode.config.setVal" :disabled="!canEditStep(selectedNode,'setVal')" class="mono" placeholder="completed" aria-label="New value" />
                </div>
              </div>
            </template>

            <!-- Plain inputs for the kinds of step that have no hand-built controls -->
            <template v-else>
              <label v-for="key in Object.keys(selectedNode.config)" :key="key" class="fld">
                <span>{{ configLabel(key) }}</span>
                <input v-model="selectedNode.config[key]" :disabled="!canEditStep(selectedNode,key)" class="mono" />
              </label>
              <p v-if="Object.keys(selectedNode.config).length === 0" class="fld-hint">This step has no settings.</p>
            </template>

            <button type="button" class="chain-btn" @click="openNodeBrowser(selectedNode.id, 'nodes')">
              <Plus :size="14" aria-hidden="true" /> Add the Next Step
            </button>
          </div>
        </aside>
      </div>

      <!-- VIEW 2: Database tables -->
      <div v-else class="sql-grid">
        <aside class="sql-rail">
          <div class="sec-head"><Table2 :size="13" aria-hidden="true" /> Tables ({{ sqlTables.length }})</div>
          <div class="new-tbl-row">
            <input
              v-model="newTableName"
              type="text"
              aria-label="Name for a new table"
              placeholder="new_table_name"
              @keydown.enter="createTable"
            />
            <button type="button" class="add-btn" title="Create table" aria-label="Create table" @click="createTable"><Plus :size="14" aria-hidden="true" /></button>
          </div>
          <p v-if="sqlTables.length === 0" class="sql-empty" role="status">
            No tables yet. Type a name above and press Enter to create one.
          </p>
          <div v-else class="tbl-list">
            <div
              v-for="tbl in sqlTables"
              :key="tbl.id"
              class="tbl-row"
              :class="{ active: selectedTableId === tbl.id }"
            >
              <button
                type="button"
                class="tbl-pick"
                :aria-pressed="selectedTableId === tbl.id"
                @click="selectedTableId = tbl.id"
              >
                <Table2 :size="14" class="ico-database" aria-hidden="true" />
                <span class="mono">{{ tbl.name }}</span>
                <span class="col-cnt" :title="`${tbl.columns.length} columns`">{{ tbl.columns.length }}</span>
              </button>
              <button
                type="button"
                class="icon-x danger sm"
                v-if="!tbl.fromSource" title="Remove table"
                :aria-label="`Remove the table ${tbl.name}`"
                @click="deleteTable(tbl.id)"
              >
                <Trash2 :size="12" aria-hidden="true" />
              </button>
            </div>
          </div>
        </aside>

        <div class="sql-editor-pane">
          <template v-if="selectedTable">
            <p v-if="selectedTable.fromSource" class="fld-hint">Read from the resource. Edit the original SQL for this table. Imported definitions are excluded from generated SQL.</p>
            <fieldset :disabled="selectedTable.fromSource" class="column-editor">
            <div class="sql-tbl-head">
              <div class="sql-tbl-meta">
                <input v-model="selectedTable.name" class="tbl-title-in mono" aria-label="Table name" />
                <input
                  v-model="selectedTable.description"
                  class="tbl-desc-in"
                  aria-label="What this table stores"
                  placeholder="Describe what this table stores…"
                />
              </div>
              <div class="sql-head-btns">
                <button type="button" class="tool-btn" title="Show the SQL that creates these tables" @click="codeDrawerOpen = true; codeDrawerTab = 'schema'">
                  <Code2 :size="13" aria-hidden="true" /> View SQL
                </button>
                <button type="button" class="btn-primary" @click="addColumn()">
                  <Plus :size="14" aria-hidden="true" /> Add Column
                </button>
              </div>
            </div>

            <!-- Columns most RedM tables need -->
            <div class="preset-col-bar" role="group" aria-label="Add a common column">
              <span class="muted">Add a common column:</span>
              <button type="button" title="The character this row belongs to" @click="addColumn({ name: 'char_id', type: 'VARCHAR(64)' })">char_id</button>
              <button type="button" title="The player's account identifier" @click="addColumn({ name: 'identifier', type: 'VARCHAR(64)' })">identifier</button>
              <button type="button" title="A position in the world" @click="addColumn({ name: 'coords', type: 'JSON' })">coords</button>
              <button type="button" title="Any extra details" @click="addColumn({ name: 'metadata', type: 'JSON' })">metadata</button>
              <button type="button" title="When the row was created, filled in for you" @click="addColumn({ name: 'created_at', type: 'TIMESTAMP', defaultVal: 'CURRENT_TIMESTAMP' })">created_at</button>
            </div>

            <p v-if="selectedTable.columns.length === 0" class="sql-empty" role="status">
              This table has no columns. Add one with Add Column.
            </p>
            <div v-else class="col-table">
              <div class="col-head-row" aria-hidden="true">
                <span>Column name</span>
                <span>Type</span>
                <span>Default</span>
                <span>Options</span>
                <span></span>
              </div>
              <div v-for="col in selectedTable.columns" :key="col.id" class="col-row" role="group" :aria-label="`Column ${col.name}`">
                <input v-model="col.name" class="mono" aria-label="Column name" />
                <select v-model="col.type" aria-label="Type">
                  <option v-for="t in SQL_TYPE_LABELS" :key="t.value" :value="t.value">{{ t.label }}</option>
                </select>
                <input v-model="col.defaultVal" class="mono" aria-label="Default value" placeholder="No default" />
                <div class="flag-pills">
                  <button
                    type="button"
                    :class="{ on: col.primary }"
                    :aria-pressed="Boolean(col.primary)"
                    title="Key: the column that tells rows apart (PRIMARY KEY)"
                    @click="col.primary = !col.primary"
                  >
                    <KeyRound :size="12" aria-hidden="true" /> Key
                  </button>
                  <button
                    type="button"
                    :class="{ on: col.notNull }"
                    :aria-pressed="Boolean(col.notNull)"
                    title="Required: every row must have a value here (NOT NULL)"
                    @click="col.notNull = !col.notNull"
                  >
                    Required
                  </button>
                  <button
                    type="button"
                    :class="{ on: col.autoInc }"
                    :aria-pressed="Boolean(col.autoInc)"
                    title="Auto number: the database fills in 1, 2, 3 and so on (AUTO_INCREMENT)"
                    @click="col.autoInc = !col.autoInc"
                  >
                    Auto Number
                  </button>
                </div>
                <button type="button" class="icon-x danger sm" title="Remove column" :aria-label="`Remove the column ${col.name}`" @click="removeColumn(col.id)">
                  <Trash2 :size="13" aria-hidden="true" />
                </button>
              </div>
            </div>
            </fieldset>
            <DatabasePlan :id="selectedTable.id" />
          </template>
          <p v-else class="sql-empty" role="status">
            {{ sqlTables.length === 0 ? 'Create a table on the left to start adding columns.' : 'Pick a table on the left to change its columns.' }}
          </p>
        </div>
      </div>

      <!-- Code these steps and tables produce -->
      <section v-if="codeDrawerOpen" class="code-drawer" aria-label="Code">
        <div class="cd-head">
          <div class="cd-tabs">
            <button type="button" :class="{ active: codeDrawerTab === 'server' }" :aria-pressed="codeDrawerTab === 'server'" @click="codeDrawerTab = 'server'">
              server/flow.lua
            </button>
            <button type="button" :class="{ active: codeDrawerTab === 'client' }" :aria-pressed="codeDrawerTab === 'client'" @click="codeDrawerTab = 'client'">
              client/flow.lua
            </button>
            <button type="button" :class="{ active: codeDrawerTab === 'schema' }" :aria-pressed="codeDrawerTab === 'schema'" @click="codeDrawerTab = 'schema'">
              sql/schema.sql
            </button>
            <button type="button" :class="{ active: codeDrawerTab === 'db' }" :aria-pressed="codeDrawerTab === 'db'" @click="codeDrawerTab = 'db'">
              server/db.lua ({{ flowStudioState.dbDriver }})
            </button>
          </div>
          <div class="cd-actions">
            <button type="button" class="tool-btn" @click="copyDrawerCode">
              <Check v-if="copiedCode" :size="13" class="ok" aria-hidden="true" />
              <Copy v-else :size="13" aria-hidden="true" />
              {{ copiedCode ? 'Copied' : 'Copy' }}
            </button>
            <button type="button" class="btn-primary" title="Opens this file in the editor so you can change it by hand" @click="openActiveDrawerFile">
              <FileCode2 :size="13" aria-hidden="true" /> Open in Editor
            </button>
            <button type="button" class="icon-x" title="Close" aria-label="Close the code" @click="codeDrawerOpen = false">
              <X :size="15" aria-hidden="true" />
            </button>
          </div>
        </div>
        <pre class="cd-pre mono" tabindex="0" aria-label="Code">{{ activeDrawerCode }}</pre>
      </section>
    </div>
  </div>
</template>

<style scoped>
.fn-policy { overflow-wrap:anywhere; max-height:32%;overflow:auto;display:block }
.fn-policy summary { cursor:pointer; font-weight:600 }
.fn-policy > code {display:block;user-select:text;margin-top:5px}
.flow-node .fn-title {
  white-space: normal;
  overflow: hidden;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  line-height: 1.2;
}
.fn-kicker {
  font-size: 9px;
  font-weight: 800;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  padding: 1px 5px;
  border-radius: 4px;
  flex-shrink: 0;
}
.k-when { background: var(--acc-soft); color: var(--acc); }
.k-then { background: var(--chip); color: var(--muted); }
.side-chip {
  margin-left: auto;
  font-size: 9.5px;
  font-weight: 700;
  padding: 1px 6px;
  border-radius: 999px;
  flex-shrink: 0;
  border: 1px solid var(--line2);
}
.side-client { color: var(--info); border-color: var(--info-line); background: var(--info-bg); }
.side-server { color: var(--ok); border-color: var(--ok-line); background: var(--ok-bg); }
.fn-say {
  padding: 6px 10px 2px;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text);
  line-height: 1.35;
}
.fn-issue {
  margin: 6px 8px 8px;
  padding: 5px 7px;
  border-radius: 6px;
  background: var(--warn-bg);
  border: 1px solid var(--warn-line);
  color: var(--warn);
  font-size: 10.5px;
  line-height: 1.35;
}
.fn-issue.big { margin: 0 0 10px; font-size: 11.5px; }
.flow-node.has-issue { box-shadow: 0 0 0 1px var(--warn-line); }
.fi-explain {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 9px 10px;
  margin-bottom: 10px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line2);
  font-size: 11.5px;
  color: var(--text2);
  line-height: 1.45;
}
.fi-explain strong { color: var(--text); font-size: 12.5px; }
.drop-menu {
  position: absolute;
  z-index: 40;
  width: 300px;
  max-height: 380px;
  display: flex;
  flex-direction: column;
  border-radius: 12px;
  background: var(--surface);
  border: 1px solid var(--line2);
  box-shadow: var(--shadow);
  overflow: hidden;
}
.dm-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 9px 10px 4px;
  font-size: 12.5px;
}
.dm-list { flex: 1; overflow-y: auto; padding: 4px 6px 8px; display: flex; flex-direction: column; gap: 2px; }
.dm-sec {
  padding: 8px 6px 3px;
  font-size: 9.5px;
  font-weight: 700;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--muted);
}
.fi-source {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 6px 8px;
  margin-bottom: 8px;
  border-radius: 7px;
  background: var(--ok-bg);
  border: 1px solid var(--ok-line);
  color: var(--ok);
  font-size: 11px;
}
.fi-src-btn {
  border: 1px solid var(--ok-line);
  background: var(--surface);
  color: var(--text);
  border-radius: 5px;
  padding: 2px 8px;
  font-size: 11px;
  font-weight: 600;
  cursor: pointer;
}
.fi-src-btn:hover { border-color: var(--acc-border); }
.flow-studio {
  display: flex;
  flex-direction: column;
  height: 100%;
  background: var(--code);
}
.mono { font-family: var(--mono); }
.muted { color: var(--muted); }
.ok { color: var(--ok); }
.spacer { flex: 1; }

/* One visible focus ring for every control here. Several rules below remove the browser outline. */
.flow-studio button:focus-visible,
.flow-studio input:focus-visible,
.flow-studio select:focus-visible,
.flow-studio pre:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 1px;
}
.flow-studio pre:focus-visible { outline-offset: -2px; }

.flow-bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  padding: 6px 12px;
  background: var(--bar);
  border-bottom: 1px solid var(--line);
  flex-shrink: 0;
}
.bar-div { width: 1px; height: 20px; background: var(--line2); }
.seg {
  display: flex;
  gap: 2px;
  padding: 2px;
  border-radius: 7px;
  background: var(--subtle);
  border: 1px solid var(--line);
}
.seg button {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 10px;
  border: none;
  border-radius: 5px;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
}
.seg button.active { background: var(--acc-soft); color: var(--acc); font-weight: 600; }

.add-node-cta {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 11px;
  border-radius: 7px;
  border: 1px solid var(--acc-border);
  background: var(--acc-soft);
  color: var(--acc);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}
.add-node-cta:hover { background: var(--acc); color: var(--on-acc); }

.driver-pickers { display: flex; align-items: center; gap: 8px; }
.inline-pick { display: inline-flex; align-items: center; gap: 6px; font-size: 11.5px; color: var(--muted); }
.inline-pick select {
  padding: 4px 8px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--text);
  font-size: 11.5px;
  outline: none;
}

.tool-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 10px;
  border-radius: 7px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--text);
  font-size: 12px;
  cursor: pointer;
}
.tool-btn:hover { border-color: var(--acc-border); }
.tool-btn.active { background: var(--acc-soft); border-color: var(--acc-border); color: var(--acc); }
.btn-primary {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 12px;
  border-radius: 7px;
  border: none;
  background: var(--acc);
  color: var(--on-acc);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}

.studio-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  position: relative;
}

/* Full-Bleed Infinite Pan & Zoom Canvas */
.flow-canvas {
  flex: 1;
  min-height: 0;
  position: relative;
  overflow: hidden;
  background-color: #100f0e;
  background-image: radial-gradient(rgba(255, 255, 255, 0.11) 1px, transparent 1px);
  background-size: 22px 22px;
  cursor: default;
}
.flow-canvas.panning { cursor: grabbing !important; }

.world-plane {
  position: absolute;
  top: 0;
  left: 0;
  transform-origin: 0 0;
  width: 1px;
  height: 1px;
}

.marquee-box {
  position: absolute;
  border: 1.5px dashed var(--acc);
  background: rgba(231, 107, 107, 0.16);
  border-radius: 6px;
  z-index: 900;
  pointer-events: none;
}

.edges-svg {
  position: absolute;
  top: -2000px;
  left: -2000px;
  width: 6000px;
  height: 6000px;
  overflow: visible;
  pointer-events: none;
  transform: translate(2000px, 2000px);
}
.edge-group { pointer-events: stroke; cursor: pointer; outline: none; }
.edge-hit { fill: none; stroke: transparent; stroke-width: 16; }
.edge-line { fill: none; stroke: rgba(231, 107, 107, 0.78); stroke-width: 2.4; transition: stroke 120ms; }
.edge-group:hover .edge-line { stroke: #ffffff; stroke-width: 3; }
/* Keyboard focus and selection are drawn on the line itself: an outline on an SVG group is a loose box. */
.edge-group:focus-visible .edge-line { stroke: #ffffff; stroke-width: 4; }
.edge-group.selected .edge-line { stroke: #ffffff; stroke-width: 3.4; stroke-dasharray: 9 5; }
/* The remove button only exists while a connection is selected. */
.edge-del { pointer-events: all; cursor: pointer; outline: none; }
.edge-del-bg { fill: #1b1a18; stroke: var(--acc); stroke-width: 1.6; }
.edge-del-x { fill: none; stroke: #ffffff; stroke-width: 1.8; stroke-linecap: round; pointer-events: none; }
.edge-del:hover .edge-del-bg { fill: var(--acc); }
.edge-del:focus-visible .edge-del-bg { stroke: #ffffff; stroke-width: 2.6; }
.edge-draft { fill: none; stroke: var(--ok); stroke-width: 2.4; stroke-dasharray: 6 4; }

.flow-node {
  position: absolute;
  padding: 11px 13px;
  border-radius: 11px;
  background: var(--surface);
  border: 1px solid var(--line2);
  box-shadow: 0 10px 28px rgba(0, 0, 0, 0.45), var(--hairline);
  cursor: grab;
  display: flex;
  flex-direction: column;
  gap: 5px;
  user-select: none;
}
.flow-node:active { cursor: grabbing; }
.flow-node.selected { outline: 2px solid var(--acc); outline-offset: 2px; }
/* Focus adds a soft halo so it can be told apart from "selected", which uses the same ring. */
.flow-node:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 2px;
  box-shadow: 0 0 0 6px var(--acc-soft), 0 10px 28px rgba(0, 0, 0, 0.45);
}
.flow-node.drop-ready:hover { outline: 2px solid var(--ok); outline-offset: 2px; }
.cat-border-trigger { border-top: 3px solid #e76b6b; }
.cat-border-framework { border-top: 3px solid #e0a44a; }
.cat-border-database { border-top: 3px solid #b48ce8; }
.cat-border-action { border-top: 3px solid #6fb98a; }

.fn-head { display: flex; align-items: center; gap: 7px; }
.fn-ico-box {
  width: 24px;
  height: 24px;
  border-radius: 6px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}
.bg-trigger { background: rgba(231, 107, 107, 0.16); color: #f08a8a; }
.bg-framework { background: rgba(224, 164, 74, 0.16); color: #f0bc68; }
.bg-database { background: rgba(180, 140, 232, 0.16); color: #caa8f5; }
.bg-action { background: rgba(111, 185, 138, 0.16); color: #9fd8ae; }
.ico-database { color: #caa8f5; flex-shrink: 0; }

.fn-title { flex: 1; font-size: 12.5px; font-weight: 600; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.fn-sub { font-size: 11px; color: var(--muted); line-height: 1.35; }
.fn-footer { display: flex; align-items: center; gap: 6px; }
.fn-chip {
  font-size: 10.5px;
  color: var(--acc);
  background: var(--code);
  border: 1px solid var(--line);
  padding: 2px 7px;
  border-radius: 5px;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.port-in {
  position: absolute;
  left: -7px;
  top: calc(50% - 6px);
  width: 12px;
  height: 12px;
  border-radius: 50%;
  background: var(--bar);
  border: 2px solid var(--line2);
}
.port-out {
  position: absolute;
  right: -13px;
  top: calc(50% - 13px);
  width: 26px;
  height: 26px;
  border-radius: 50%;
  border: 1.5px solid var(--acc-border);
  background: var(--surface);
  color: var(--text);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: crosshair;
  box-shadow: var(--shadow-sm);
}
.port-out:hover { background: var(--acc); color: var(--on-acc); border-color: var(--acc); transform: scale(1.08); }

/* Floating Bottom-Left n8n Canvas Controls HUD */
.canvas-hud {
  position: absolute;
  bottom: 14px;
  left: 14px;
  z-index: 400;
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 4px 6px;
  border-radius: 10px;
  background: rgba(24, 22, 20, 0.94);
  border: 1px solid var(--line2);
  box-shadow: var(--shadow);
}
.canvas-hud button {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 5px 8px;
  border-radius: 6px;
  border: none;
  background: transparent;
  color: var(--text);
  font-size: 11.5px;
  cursor: pointer;
}
.canvas-hud button:hover:not(:disabled) { background: var(--chip); }
.canvas-hud button:disabled { opacity: 0.35; cursor: not-allowed; }
.hud-div { width: 1px; height: 18px; background: var(--line2); margin: 0 2px; }
.hud-pct { font-size: 11px; color: var(--muted); min-width: 38px; text-align: center; }

.canvas-help {
  position: absolute;
  bottom: 16px;
  right: 16px;
  z-index: 350;
  max-width: min(470px, calc(100% - 330px));
  padding: 6px 11px;
  border-radius: 8px;
  background: rgba(18, 17, 16, 0.86);
  border: 1px solid var(--line);
  color: var(--muted);
  font-size: 11px;
  line-height: 1.7;
  pointer-events: none;
}
.canvas-help .kbd { font-size: 10px; padding: 1px 5px; }

/* Shown in the middle of the canvas while it has no steps */
.canvas-empty {
  position: absolute;
  top: 50%;
  left: 50%;
  transform: translate(-50%, -50%);
  z-index: 300;
  width: min(360px, calc(100% - 48px));
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 22px 20px;
  border-radius: 12px;
  background: rgba(24, 22, 20, 0.94);
  border: 1px solid var(--line2);
  color: var(--muted);
  font-size: 12px;
  line-height: 1.5;
  text-align: center;
}
.canvas-empty strong { color: var(--text); font-size: 14px; }
.canvas-empty-btns { display: flex; gap: 8px; margin-top: 6px; }

/* Floating Searchable Node Browser (Left Overlay) */
.floating-browser {
  position: absolute;
  top: 12px;
  left: 12px;
  bottom: 64px;
  width: 310px;
  z-index: 500;
  display: flex;
  flex-direction: column;
  border-radius: 12px;
  background: rgba(24, 22, 20, 0.97);
  border: 1px solid var(--line2);
  box-shadow: var(--shadow);
  overflow: hidden;
}
.fb-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 8px 10px;
  border-bottom: 1px solid var(--line);
}
.fb-tabs { display: flex; gap: 4px; }
.fb-tabs button {
  padding: 4px 10px;
  border-radius: 6px;
  border: none;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}
.fb-tabs button.active { background: var(--acc-soft); color: var(--acc); }
.fb-search-wrap {
  display: flex;
  align-items: center;
  gap: 7px;
  margin: 8px 10px 6px;
  padding: 6px 9px;
  border-radius: 8px;
  background: var(--code);
  border: 1px solid var(--line2);
}
.fb-search-wrap input {
  flex: 1;
  border: none;
  background: transparent;
  color: var(--text);
  font-size: 12px;
}
/* The ring goes on the whole search box, not the bare input inside it. */
.flow-studio .fb-search-wrap input:focus-visible { outline: none; }
.fb-search-wrap:focus-within { outline: 2px solid var(--acc); outline-offset: 1px; }
.fb-empty { margin: 4px 2px; color: var(--muted); font-size: 11.5px; line-height: 1.5; }
.fb-cats {
  display: flex;
  gap: 4px;
  padding: 0 10px 8px;
  flex-wrap: wrap;
}
.fb-cats button {
  padding: 3px 8px;
  border-radius: 999px;
  border: 1px solid var(--line);
  background: var(--subtle);
  color: var(--muted);
  font-size: 10.5px;
  cursor: pointer;
}
.fb-cats button.active { background: var(--acc-soft); border-color: var(--acc-border); color: var(--acc); font-weight: 600; }

.fb-list {
  flex: 1;
  overflow-y: auto;
  padding: 4px 10px 10px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.fb-item {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 8px 9px;
  border-radius: 8px;
  border: 1px solid var(--line);
  background: var(--subtle);
  color: var(--text);
  cursor: pointer;
  text-align: left;
}
.fb-item:hover { border-color: var(--acc-border); background: var(--surface); }
.fb-item-txt { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
.fb-item-txt strong { font-size: 12px; }
.fb-item-txt span { font-size: 10.5px; color: var(--muted); }

.fb-tpl-card {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 10px 11px;
  border-radius: 9px;
  border: 1px solid var(--line);
  background: var(--subtle);
  color: var(--text);
  text-align: left;
  cursor: pointer;
}
.fb-tpl-card:hover { border-color: var(--acc-border); background: var(--surface); }
.fb-tpl-card strong { font-size: 12.5px; color: var(--acc); }
.fb-tpl-card span { font-size: 11px; color: var(--muted); line-height: 1.4; }

/* Floating Slide-Over Node Inspector (Right Overlay — ONLY when selected) */
.floating-inspector {
  position: absolute;
  top: 12px;
  right: 12px;
  max-height: calc(100% - 66px);
  width: 310px;
  z-index: 500;
  display: flex;
  flex-direction: column;
  border-radius: 12px;
  background: rgba(24, 22, 20, 0.97);
  border: 1px solid var(--line2);
  box-shadow: var(--shadow);
  overflow: hidden;
}
.fi-head {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 12px;
  border-bottom: 1px solid var(--line);
}
.fi-title-wrap { flex: 1; min-width: 0; display: flex; flex-direction: column; }
.fi-title-wrap strong { font-size: 13px; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.fi-title-wrap span { font-size: 10px; }
.fi-body {
  padding: 12px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.fld { display: flex; flex-direction: column; gap: 4px; font-size: 11px; color: var(--muted); }
.fld input,
.fld select {
  width: 100%;
  padding: 6px 9px;
  border-radius: 7px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-size: 12px;
  outline: none;
}
.fld input:focus,
.fld select:focus { border-color: var(--acc-border); }
.fld-row { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
.fld-hint { margin: 0; font-size: 10.5px; line-height: 1.45; color: var(--faint); }
.chain-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 8px;
  border-radius: 8px;
  border: 1px dashed var(--acc-border);
  background: var(--acc-soft);
  color: var(--acc);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
  margin-top: 4px;
}

.icon-x {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border-radius: 6px;
  border: none;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.icon-x:hover { background: var(--chip); color: var(--text); }
.icon-x.danger:hover { color: var(--err); }
.icon-x.sm { width: 22px; height: 22px; }

/* Full-Width Spacious SQL Schema Designer */
.sql-grid {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: 230px minmax(0, 1fr);
  overflow: hidden;
}
.sql-rail {
  padding: 12px;
  background: var(--bar);
  border-right: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 9px;
  overflow-y: auto;
}
.sec-head {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 11px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--muted);
}
.new-tbl-row { display: flex; gap: 5px; }
.new-tbl-row input {
  flex: 1;
  min-width: 0;
  padding: 6px 9px;
  border-radius: 7px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-size: 12px;
  outline: none;
}
.add-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 30px;
  border-radius: 7px;
  border: 1px solid var(--acc-border);
  background: var(--acc-soft);
  color: var(--acc);
  cursor: pointer;
}
.tbl-list { display: flex; flex-direction: column; gap: 4px; }
.tbl-row {
  display: flex;
  align-items: center;
  gap: 4px;
  padding-right: 5px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line);
  font-size: 12px;
}
.tbl-row.active { border-color: var(--acc-border); background: var(--surface); }
/* The row's name is a real button, so it can be reached and pressed from the keyboard. */
.tbl-pick {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 7px 4px 7px 9px;
  border: none;
  border-radius: 7px;
  background: transparent;
  color: var(--text);
  font-size: 12px;
  text-align: left;
  cursor: pointer;
}
.tbl-row .mono { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.sql-empty { margin: 0; color: var(--muted); font-size: 12px; line-height: 1.5; }
.col-cnt { font-family: var(--mono); font-size: 10.5px; color: var(--faint); }

.column-editor{display:grid;gap:12px;border:0;margin:0;padding:0;min-width:0}
.sql-editor-pane {
  padding: 18px 22px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.sql-tbl-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; }
.sql-tbl-meta { flex: 1; min-width: 0; }
.sql-head-btns { display: flex; gap: 8px; flex-shrink: 0; }
.tbl-title-in {
  display: block;
  width: 100%;
  background: transparent;
  border: 1px solid transparent;
  border-radius: 6px;
  color: var(--text);
  font-size: 18px;
  font-weight: 700;
  padding: 2px 6px;
  outline: none;
}
.tbl-title-in:focus { border-color: var(--line2); background: var(--surface); }
.tbl-desc-in {
  display: block;
  width: 100%;
  margin-top: 3px;
  background: transparent;
  border: none;
  color: var(--muted);
  font-size: 12.5px;
  padding: 2px 6px;
  outline: none;
}

.preset-col-bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  font-size: 11.5px;
}
.preset-col-bar button {
  padding: 3px 9px;
  border-radius: 999px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--text2);
  font-family: var(--mono);
  font-size: 11px;
  cursor: pointer;
}
.preset-col-bar button:hover { border-color: var(--acc-border); color: var(--acc); }

.col-table { display: flex; flex-direction: column; gap: 6px; }
.col-head-row,
.col-row {
  display: grid;
  grid-template-columns: 1.3fr 1.2fr 1fr 214px 28px;
  align-items: center;
  gap: 8px;
}
.col-head-row {
  font-size: 10.5px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--faint);
  padding: 0 8px;
}
.col-row {
  padding: 7px 8px;
  border-radius: 9px;
  background: var(--surface);
  border: 1px solid var(--line);
}
.col-row input,
.col-row select {
  width: 100%;
  min-width: 0;
  padding: 6px 8px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-size: 12px;
  outline: none;
}
.flag-pills { display: flex; gap: 4px; }
.flag-pills button {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 4px 8px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--muted);
  font-size: 10.5px;
  white-space: nowrap;
  cursor: pointer;
}
.flag-pills button.on { background: var(--acc-soft); border-color: var(--acc-border); color: var(--acc); font-weight: 700; }

/* Full-Width Spacious Slide-Up Code Drawer */
.code-drawer {
  height: 245px;
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  background: var(--bar);
  border-top: 1px solid var(--acc-border);
  z-index: 600;
}
.cd-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 6px 12px;
  border-bottom: 1px solid var(--line);
}
.cd-tabs,
.cd-actions { display: flex; align-items: center; gap: 6px; }
.cd-tabs button {
  padding: 4px 10px;
  border-radius: 6px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  font-family: var(--mono);
  font-size: 11.5px;
  cursor: pointer;
}
.cd-tabs button.active { background: var(--code); border-color: var(--line2); color: var(--text); font-weight: 600; }
.cd-pre {
  flex: 1;
  margin: 0;
  padding: 12px 16px;
  background: var(--code);
  color: var(--text);
  font-size: 12px;
  line-height: 1.55;
  overflow: auto;
  white-space: pre;
}
</style>
