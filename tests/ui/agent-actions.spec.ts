import { test, expect, type Page } from '@playwright/test'
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { execFile, spawnSync } from 'node:child_process'
import { resolve, join } from 'node:path'
import { tmpdir } from 'node:os'
const { models }: typeof import('../../docs/evaluation/training.json') = JSON.parse(
  readFileSync(resolve('docs/evaluation/training.json'), 'utf8')
)

const exe = resolve(
  process.env.CARGO_TARGET_DIR || 'src-tauri/target',
  'debug',
  process.platform === 'win32' ? 'scout-verifier.exe' : 'scout-verifier'
)
const read = (name: string) => JSON.parse(readFileSync(resolve('scripts/fixtures/' + name + '.json'), 'utf8'))
const fixtures: Record<string, Record<string, string>> = {
  bakery: read('quote'),
  sundries: JSON.parse(
    JSON.stringify(read('quote'))
      .replaceAll('bread', 'oats')
      .replaceAll('Bread', 'Oats')
      .replaceAll('Shop', 'Supply')
      .replaceAll('bakery', 'sundries')
  ),
  reward: read('reward'),
  counter: {
    'fxmanifest.lua':
      "fx_version 'cerulean'\ngame 'rdr3'\nclient_script 'button.lua'\nserver_script 'handler.lua'\n",
    'button.lua':
      "RegisterNUICallback('buy', function(data, cb)\n  TriggerServerEvent('counter:byu', data.item)\n  cb({sent=true})\nend)\n",
    'handler.lua':
      "RegisterNetEvent('counter:buy', function(item)\n  TriggerClientEvent('counter:reply',source,item,5)\nend)\n",
  },
  computed: {
    ...read('reward'),
    'config.lua': read('reward')['config.lua'].replace(
      'RewardAmount = 25,',
      'RewardAmount = (10 + 15), -- keep expression'
    ),
  },
}
const panelHarness = process.env.SCOUT_PANEL_HARNESS
const liveModel = !!panelHarness && !!process.env.SCOUT_PANEL_URL
if (liveModel)
  fixtures['tax-office'] = {
    'fxmanifest.lua': "fx_version 'cerulean'\ngame 'rdr3'\nclient_script 'client.lua'\n",
    'client.lua':
      "RegisterCommand('taxrate', function()\n    local tax = 2\n    print('Tax: $' .. tax)\nend, false)\n",
  }
type Disk = {
  files: Record<string, string>
  commits: string[][]
  requests: string[]
  slow?: boolean
  failDigest?: boolean
  startup?: string
  archives?: string[]
}
declare global {
  interface Window {
    finishDelayedCheck?: () => void
    panelTrial?: (request: unknown) => Promise<unknown>
    trialDisk: Disk
    luaTrial: (task: unknown) => Promise<unknown>
  }
}
const baseline = JSON.parse(readFileSync(resolve('docs/evaluation/reference.json'),'utf8')).models.Installed
const liveDigest = process.env.SCOUT_PANEL_DIGEST
const liveBytes = Number(process.env.SCOUT_PANEL_BYTES) || 0
const buildMatch = Object.entries(models).find(
  ([, m]) => m.sha256.gguf === liveDigest && m.bytes === liveBytes
)?.[0]
const root = 'C:/studio-trial'
test.skip(!existsSync(exe), 'Build scout-verifier with npm run test:templates to exercise the real Lua engine.')
// The native verifier reads the same reference for every trial. Build it once
// per worker, outside click timeouts, and keep the mutable panel files per test.
let referenceDir: string
const verifying = new Set<Promise<void>>()
const verifierEnv = () => ({
  ...process.env,
  SCOUT_VERIFIER_DB: join(referenceDir, 'lookup.db'),
  REDLOOKUP_DATA: resolve('.work/reference-v1'),
})
test.beforeAll(() => {
  test.setTimeout(60000)
  referenceDir = mkdtempSync(join(tmpdir(), 'scout-reference-'))
  const seed = spawnSync(exe, [], {
    input: JSON.stringify({ code: 'return 1', file_path: 'client.lua' }),
    env: verifierEnv(), encoding: 'utf8', windowsHide: true, timeout: 45000,
  })
  if (seed.error) throw seed.error
  expect(seed.status, seed.stderr).toBe(0)
})
test.afterAll(async () => {
  await Promise.all(verifying)
  if (referenceDir) rmSync(referenceDir, { recursive: true, force: true, maxRetries: 6 })
})

let tmp: string
test.beforeEach(async ({ page }) => {
  tmp = mkdtempSync(join(tmpdir(), 'scout-browser-'))
  if (panelHarness && liveModel) {
    await page.exposeFunction('panelTrial', (request: unknown) => {
      const input = join(tmp, 'request.json'),
        output = join(tmp, 'answer.json')
      writeFileSync(input, JSON.stringify({ request, files: fixtures['tax-office'] }), { flag: 'wx' })
      const trial = spawnSync(panelHarness, ['local_panel_fixture', '--ignored', '--nocapture'], {
        timeout: 150000,
        encoding: 'utf8',
        windowsHide: true,
        env: { ...process.env, SCOUT_PANEL_INPUT: input, SCOUT_PANEL_OUTPUT: output },
      })
      expect(trial.status, trial.stderr?.slice(-1400)).toBe(0)
      const answer = JSON.parse(readFileSync(output, 'utf8'))
      const evidence = {
        modelSha256: liveDigest,
        modelBytes: liveBytes,
        modelVersion: buildMatch,
        proposed: answer.proposed?.length ?? 0,
        checkpointsBeforeApproval: answer.checkpoints?.length ?? 0,
        tools: answer.traces.map(({ tool, ok }: { tool: string; ok: boolean }) => ({ tool, ok })),
      }
      console.log('Native panel result', JSON.stringify(evidence))
      writeFileSync(test.info().outputPath('proposal-evidence.json'), JSON.stringify(evidence, null, 2) + '\n')
      expect(evidence.checkpointsBeforeApproval).toBe(0)
      expect(answer.reply).toContain('pending review')
      expect(answer.reply).toContain('No files have been saved by this proposal')
      expect(answer.reply).toContain('`tax` from `2` to `3`')
      return answer
    })
  }
  await page.exposeFunction(
    'luaTrial',
    async (task: { side: string; scripts: { code: string; path: string }[]; actions?: unknown[] }) => {
      const scripts = [...task.scripts]
      const file = scripts.pop()!
      // Keep Playwright's event loop free to acknowledge the click while Lua runs.
      const output = await new Promise<string>((done, fail) => {
        const child = execFile(exe, [], {
          timeout: 18000,
          encoding: 'utf8',
          windowsHide: true,
          env: verifierEnv(),
        }, (error, stdout) => error ? fail(error) : done(stdout))
        const closed = new Promise<void>((resolve) => child.once('close', () => resolve()))
        verifying.add(closed)
        void closed.then(() => verifying.delete(closed))
        child.stdin!.on('error', fail)
        child.stdin!.end(JSON.stringify({ code: file.code, file_path: file.path, task: { ...task, scripts } }))
      })
      const r = JSON.parse(output)
      return {
        ok: r.sim_ok,
        error: r.sim_error,
        evidence: r.evidence,
        syntax_ok: r.syntax_ok,
        lint_errors: r.lint_errors,
        duration_ms: 1,
        logs: [],
        events: [],
        natives: [],
        timeline: [],
        sql_queries: [],
        resmon: {
          advice: [],
          estimated_ms: 0,
          thread_count: 0,
          wait_zero_ticks: 0,
          min_wait_ms: 0,
          avg_wait_ms: 0,
          native_calls: 0,
          event_calls: 0,
          sql_calls: 0,
          rating: 'excellent',
        },
      }
    }
  )
  await page.addInitScript(
    ({ root, fixtures, liveDigest, liveBytes }) => {
      const path = (value: string) => value.replace(/\\/g, '/')
      const files: Record<string, string> = {}
      for (const [name, data] of Object.entries(fixtures))
        for (const [key, code] of Object.entries(data)) files[root + '/' + name + '/' + key] = code
      Object.assign(files, JSON.parse(sessionStorage.getItem('savedFiles') ?? '{}'))
      const disk: Disk = (window.trialDisk = { files, commits: [], requests: [] })
      type Batch = {
        id: string
        paths: string[]
        before: Record<string, string | null>
        after: Record<string, string>
      }
      const history: Batch[] = JSON.parse(sessionStorage.getItem('studioHistory') ?? '[]')
      function persist() {
        sessionStorage.setItem('savedFiles', JSON.stringify(files))
        sessionStorage.setItem('studioHistory', JSON.stringify(history))
      }
      const entries = () =>
        Object.keys(files).map((p) => ({
          path: p,
          name: p.endsWith('/client/main.lua') ? 'reward_client.lua' : p.split('/').slice(-2).join(' · '),
          is_dir: false,
          rel_path: p.slice(root.length + 1),
          context: p.includes('/server') ? 'server' : 'client',
        }))
      const historyEnabled = new Map<string, boolean>()
      const checkpoints = new Map<string, { id: string; path: string; expected: string | null; undone: boolean; tool: string; timestamp: string }>()
      const removed = new Set<string>()
      let id = 0
      Object.assign(window, {
        __TAURI_INTERNALS__: {
          metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
          transformCallback: (callback: unknown) => {
            Reflect.set(window, 'trial-callback-' + ++id, callback)
            return id
          },
          unregisterCallback: () => {},
          invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
            switch (cmd) {
              case 'plugin:event|listen':
                if (args.event === 'scout-agent-event')
                  Reflect.set(window, 'trial-scout-event', Reflect.get(window, 'trial-callback-' + args.handler))
                return args.handler
              case 'launch_folder_cmd':
                return root
              case 'scan_workspace':
                return {
                  root_path: root,
                  workspace_kind: 'folder',
                  resources: Object.keys(files)
                    .filter((p) => p.endsWith('/fxmanifest.lua'))
                    .map((p) => p.split('/').at(-2)!)
                    .map((name) => ({
                      name,
                      path: root + '/' + name,
                      dependencies: [],
                      has_rdr3_warning: true,
                      lua54: true,
                      has_stream: false,
                      has_nui: false,
                      file_count: 4,
                    })),
                  events: [],
                  frameworks: [],
                  diagnostics: [],
                  total_files: entries().length,
                }
              case 'list_directory':
                return entries()
              case 'list_workspace_files_cmd':
                return entries()
                  .filter((f) => f.path.startsWith(path(String(args.rootPath)) + '/'))
                  .map((f) => ({ ...f, name: f.path.split('/').pop() }))
              case 'list_checkpoints_cmd':
                return [...checkpoints.values(), ...history.map((h) => ({ id: h.id, path: h.paths[0], tool: 'studio', undone: false }))]
              case 'get_checkpoint_diff_cmd': {
                const cp = checkpoints.get(String(args.checkpointId))!
                return { ...cp, before_content: cp.expected ?? '', after_content: files[cp.path] }
              }
              case 'revert_checkpoint_cmd':
              case 'undo_scout_change_cmd': {
                const cp = checkpoints.get(String(args.checkpointId))!
                if (cp.expected === null) delete files[cp.path]
                else files[cp.path] = cp.expected
                cp.undone = true
                persist()
                return cmd === 'revert_checkpoint_cmd' ? cp.path : { path: cp.path, undone_ids: [cp.id] }
              }
              case 'undo_studio_cmd': {
                const batch = history[0]
                if (
                  !batch ||
                  batch.id !== args.checkpointId ||
                  batch.paths.some((p) => files[p] !== batch.after[p] || !p.startsWith(String(args.root) + '/'))
                )
                  throw Error('stale')
                for (const p of batch.paths) {
                  const previous = batch.before[p]
                  if (previous === null) delete files[p]
                  else files[p] = previous
                }
                history.shift()
                persist()
                return batch.paths
              }
              case 'read_optional_file':
              case 'read_file':
                if (path(String(args.path)).endsWith('/partial/locked.sql')) throw Error('Access denied')
                return files[path(String(args.path))] ?? null
              case 'git_status_cmd':
                return { is_git_repo: false, files: [], branch: '' }
              case 'audit_release_cmd': {
                const target = path(String(args.targetDir))
                const name = target.split('/').pop()
                const included = Object.keys(files)
                  .filter((p) => p.startsWith(target + '/'))
                  .map((p) => p.slice(target.length + 1))
                if (disk.slow && name === 'sundries')
                  await new Promise<void>((resolve) => {
                    window.finishDelayedCheck = resolve
                  })
                return {
                  resource_name: name,
                  target_dir: target,
                  score: name === 'bakery' ? 100 : 92,
                  file_count: included.length,
                  has_fxmanifest: true,
                  has_rdr3_warning: true,
                  has_lua54: true,
                  has_escrow_ignore: true,
                  version: 'test',
                  digest: 'test-' + name,
                  dependencies: ['private_wallet'],
                  migrations: ['install.sql'],
                  issues: [],
                  included,
                  excluded: ['.scout/'],
                }
              }
              case 'package_resource_zip_cmd': {
                const name = path(String(args.targetDir)).split('/').pop()
                if (disk.failDigest || args.expectedDigest !== 'test-' + name) throw Error('target changed')
                disk.archives = [...(disk.archives || []), String(args.expectedDigest)]
                return {
                  digest: args.expectedDigest,
                  archive_sha256: 'verified-by-test',
                  zip_path: root + '/' + name + '.zip',
                  files_included: 4,
                  size_bytes: 245,
                }
              }
              case 'startup_plan_cmd': {
                const name = path(String(args.targetDir)).split('/').pop()
                if (args.expectedDigest !== 'test-' + name) throw Error('check again')
                const before = disk.startup || ''
                const token = 'test:' + name + ':' + before
                if (args.applyToken) {
                  if (args.applyToken !== token) throw Error('startup changed')
                  disk.startup = before ? '' : 'ensure ' + name
                }
                return {
                  config_path: root + '/server.cfg',
                  action: before ? 'remove' : 'add',
                  token,
                  lines: ['ensure ' + name],
                  includes_other_files: true,
                  absent_dependencies: ['private_wallet'],
                }
              }
              case 'get_redlookup_stats':
                return { total: 12, natives: 12 }
              case 'get_hmr_status':
                return { companion_connected: false, fxserver_running: false }
              case 'check_ai_providers_cmd':
                return {}
              case 'inspect_lua_file':
                return { diagnostics: [], symbols: [], context: 'client' }
              case 'simulate_resource_cmd':
                disk.requests.push(String(args.resource))
                return window.luaTrial(args.task)
              case 'verify_proposal': {
                const r = (await window.luaTrial({
                  side: 'client',
                  scripts: [{ path: 'check.lua', code: args.content }],
                })) as { syntax_ok: boolean; lint_errors: number }
                return {
                  passed: r.syntax_ok && r.lint_errors === 0,
                  errors: r.lint_errors,
                  warnings: 0,
                  unverified_hashes: 0,
                  not_natives: 0,
                  diagnostics: [],
                }
              }
              case 'commit_files': {
                const edits = args.edits as { path: string; expected: string | null; content: string }[]
                if (edits.some((e) => (files[path(e.path)] ?? null) !== e.expected)) throw Error('stale file')
                if (args.studio) {
                  const paths = edits.map((e) => path(e.path))
                  history.unshift({
                    id: 'batch-' + history.length,
                    paths,
                    before: Object.fromEntries(paths.map((p) => [p, files[p] ?? null])),
                    after: Object.fromEntries(edits.map((e) => [path(e.path), e.content])),
                  })
                }
                const timestamp = new Date().toISOString()
                if (args.reviewKind === 'scout') edits.forEach((edit, i) => {
                  const id = 'cp-' + i
                  checkpoints.set(id, { id, path: edit.path, expected: edit.expected, undone: false, tool: 'review', timestamp })
                })
                for (const e of edits) files[path(e.path)] = e.content
                disk.commits.push(edits.map((e) => path(e.path)))
                persist()
                return edits.map((e, i) => ({
                  path: e.path,
                  id: 'cp-' + i,
                  existed: e.expected !== null,
                  tool: 'review',
                  timestamp,
                }))
              }
              case 'manage_chat': {
                if (historyEnabled.get(String(args.workspaceRoot)) === false) return null
                const key = 'chats-' + args.scope
                const records = JSON.parse(sessionStorage.getItem(key) || '{}')
                const action = args.action as { action: string; id: string; prompt: string; title: string; search: string }
                const { id } = action
                if (action.action === 'open') return records[id].turns
                if (action.action === 'list') return Object.keys(records).map(id => ({
                  id, preview: records[id].title, turns: records[id].turns.length, updated_at: new Date().toISOString(),
                })).filter(r => r.preview.includes(action.search))
                if (action.action === 'save') {
                  records[id] ??= { title: action.prompt, turns: [] }
                  records[id].turns.push(action)
                }
                if (action.action === 'delete') delete records[id]
                if (action.action === 'rename') records[id].title = action.title
                sessionStorage.setItem(key, JSON.stringify(records))
                return true
              }
              case 'chat_history_preference_cmd': {
                const key = String(args.workspaceRoot)
                if (typeof args.enabled === 'boolean') historyEnabled.set(key, args.enabled)
                return historyEnabled.get(key) ?? true
              }
              case 'clear_local_chat_history_cmd':
                removed.add(String(args.workspaceRoot))
                return 1
              case 'list_episodic_sessions_cmd': {
                const key = String(args.workspaceRoot)
                return historyEnabled.get(key) === false || removed.has(key)
                  ? []
                  : [
                      {
                        id: 'demo',
                        updated_at: '2026-12-12T18:30:12Z',
                        turns: 1,
                        preview: 'Earlier chat in ' + key.split('/').pop(),
                      },
                    ]
              }
              case 'get_slm_status_cmd':
                return window.panelTrial
                  ? {
                      running: true,
                      port: 47322,
                      model_present: true,
                      llama_server_present: true,
                      model_tier: 'Scout 1.0',
                      custom: Boolean(liveDigest),
                      model_alias: 'scout-1',
                      model_sha256: liveDigest,
                      model_bytes: liveBytes,
                      execution_mode: 'ready',
                    }
                  : null
              case 'run_scout_agent_cmd':
                if (window.panelTrial) return window.panelTrial(args.request)
                throw Error('This fixture requires local evidence, not inference')
              default:
                return cmd.startsWith('list_') ||
                  [
                    'get_hmr_logs',
                    'saved_api_keys_cmd',
                    'discover_local_redm_workspaces',
                    'search_redlookup',
                  ].includes(cmd)
                  ? []
                  : null
            }
          },
        },
      })
    },
    { root, fixtures, liveDigest, liveBytes }
  )
  await page.goto('/')
})
test.afterEach(() => {
  if (tmp) rmSync(tmp, { recursive: true, force: true, maxRetries: 6 })
})
const ask = async (page: Page, text: string, mode: 'Build' | 'Plan' | 'Auto') => {
  const box = page.getByLabel('Message to Scout')
  await expect(box).toBeVisible()
  await page.getByRole('group', { name: 'Scout mode' }).getByRole('button', { name: mode, exact: true }).click()
  await box.fill(text)
  await page.getByRole('button', { name: 'Send', exact: true }).click()
}
const disk = (page: Page) => page.evaluate(() => window.trialDisk)
async function captureStep(page: Page, name: string) {
  if (!process.env.SCOUT_SCREENSHOTS) return
  await page.screenshot({
    path: 'output/playwright/creator/' + name + '.png',
    scale: 'css',
    animations: 'disabled',
  })
}
const review = (page: Page) => page.locator('dialog[aria-labelledby=review-title]')
async function open(page: Page, name: string) {
  await page.getByText(name, { exact: true }).first().click({ timeout: 8000 })
  await expect(page.locator('.cm-content').first()).toBeVisible()
}
if (liveModel)
  test('Real model proposes one edit through the panel, native harness and local Lua verifier', async ({
    page,
  }) => {
    test.setTimeout(190000)
    const path = root + '/tax-office/client.lua'
    await open(page, 'tax-office · client.lua')
    const before = (await disk(page)).files
    await expect(page.getByRole('group', { name: 'Scout mode' }).getByRole('button', { name: 'Build' })).toHaveAttribute('aria-pressed', 'true')
    await expect(page.getByLabel('Message to Scout')).toBeVisible()
    const expectedBuild =
      buildMatch === 'v5'
        ? 'Scout 1 Studio v5'
        : buildMatch
          ? `Scout Studio ${buildMatch}`
          : liveDigest?.slice(0, 10) || 'Scout 1'
    await expect(page.locator('.model-label')).toContainText(expectedBuild)
    await expect(page.getByText('Load order · included')).toHaveCount(1)
    await ask(
      page,
      'Edit the open client.lua file in this resource now with edit_file. Replace the one exact line "    local tax = 2" with "    local tax = 3". Keep its indentation. No other changes or game commands. Stop after preparing that edit for review.',
      'Build'
    )
    const dlg = review(page)
    await expect(dlg.or(page.locator('.turn-assistant').last()).first()).toBeVisible({ timeout: 160000 })
    await expect(dlg).toBeVisible({ timeout: 4500 })
    await expect(dlg).toContainText('tax = 3')
    expect((await disk(page)).files).toEqual(before)
    await captureStep(page, 'model-review-' + (buildMatch || 'local'))
    await dlg.getByRole('button', { name: 'Check selected Lua' }).click()
    await dlg.getByRole('button', { name: 'Apply to 1 file' }).click()
    await expect(dlg).toHaveCount(0)
    await page.getByText('Original proposal summary').click()
    const reply = page.locator('.turn-assistant').last()
    await expect(reply.locator('.edit-tag')).toHaveText('Edited')
    await expect(reply).toContainText('Scout proposed changes to one file.')
    await expect(reply).not.toContainText('pending review')
    await expect(reply).toContainText(/tax.*from 2 to 3/)
    const actual = (await disk(page)).files
    expect(actual).toEqual({ ...before, [path]: before[path].replace('local tax = 2', 'local tax = 3') })
    const result = (await page.evaluate(
      async (code) =>
        window.luaTrial({
          side: 'client',
          scripts: [{ path: 'client.lua', code }],
          actions: [
            {
              kind: 'command',
              name: 'taxrate',
              args: [],
              expect: [{ kind: 'print', name: '', args: ['Tax: $3'] }],
            },
          ],
        }),
      actual[path]
    )) as { ok: boolean; evidence: { checks: { passed: boolean }[] } }
    expect(result.ok).toBe(true)
    expect(result.evidence.checks.map((c) => c.passed)).toEqual([true])
    await captureStep(page, 'model-applied-' + (buildMatch || 'local'))
  })

for (const [theme, width] of [['light', 240], ['dark', 380]] as const) {
  test(`Scout composer fits the ${width}px ${theme} dock`, async ({ page }) => {
    await page.addInitScript(({ theme, width }) => {
      localStorage.setItem('scout-ide:prefs:v1', JSON.stringify({ theme }))
      localStorage.setItem('scout_ide_layout_v1', JSON.stringify({ rightDockWidth: width }))
      window.panelTrial = async () => ({ reply: 'Ready', traces: [], checkpoints: [], edited_files: [] })
    }, { theme, width })
    await page.reload()
    await open(page, 'bakery · client.lua')
    const picker = page.getByRole('group', { name: 'Scout mode' })
    await expect(picker.getByText('Build')).toHaveAttribute('aria-pressed', 'true')
    await picker.getByText('Auto').focus()
    await page.keyboard.press('Space')
    await expect(picker.getByText('Auto')).toHaveAttribute('aria-pressed', 'true')
    await expect(page.locator('.model-label')).toContainText('Scout 1')
    const panel = page.locator('.agent-shell')
    expect(Math.abs((await panel.boundingBox())!.width - width)).toBeLessThan(4)
    await expect(panel.getByRole('heading', { name: 'How can I help?' })).toBeInViewport()
    await expect(panel.locator('.thread')).toHaveJSProperty('scrollTop', 0)
    await expect(panel.locator('.empty-links')).toBeInViewport({ ratio: 1 })
    await expect(panel.locator('.agent-target > summary')).toContainText('context')
    for (const part of ['.agent-header', '.mode-picker', '.composer-card', '.composer-bar', '.thread']) {
      expect(await panel.locator(part).evaluate(el => el.scrollWidth - el.clientWidth), part).toBeLessThanOrEqual(1)
    }
    if (process.env.SCOUT_SCREENSHOTS)
      await panel.screenshot({ path: `output/playwright/creator/scout-panel-${theme}.png`, animations: 'disabled' })
  })
}

test('Scout keeps long tool results and permission controls readable in a narrow dock', async ({ page }) => {
  await page.addInitScript(() => {
    localStorage.setItem('scout_ide_layout_v1', JSON.stringify({ rightDockWidth: 240 }))
    localStorage.setItem('scout-ide:prefs:v1', JSON.stringify({ theme: 'light' }))
    window.panelTrial = async () => {
      const send = Reflect.get(window, 'trial-scout-event')
      const trace = { tool: 'read_file', ok: true, summary: 'Read the purchase handler in bakery/server/transactions/checkout.lua' }
      send({ payload: { kind: 'tool_done', ...trace, message: trace.summary } })
      send({ payload: { kind: 'approval', tool: 'reload', message: 'Reload bakery on the test server?' } })
      const allowed = await new Promise(resolve => Reflect.set(window, 'finishPermission', resolve))
      return { reply: allowed ? 'Allowed' : 'Denied', traces: [trace], checkpoints: [], edited_files: [] }
    }
  })
  await page.reload()
  await open(page, 'bakery · client.lua')
  await page.evaluate(() => {
    const api = Reflect.get(window, '__TAURI_INTERNALS__')
    const original = api.invoke
    api.invoke = (cmd: string, args: Record<string, unknown>) => {
      if (cmd !== 'answer_scout_approval_cmd') return original(cmd, args)
      Reflect.get(window, 'finishPermission')(args.allow)
      return true
    }
  })
  await ask(page, 'Check the checkout handler', 'Build')
  const approval = page.getByRole('alertdialog')
  await expect(approval.getByText('Allow', { exact: true })).toBeInViewport({ ratio: 1 })
  await expect(page.locator('.live-stop')).toBeInViewport({ ratio: 1 })
  await captureStep(page, 'scout-permission')
  await approval.getByText('Deny', { exact: true }).click()
  await expect(page.getByText('Denied', { exact: true })).toBeVisible()
  await page.locator('.tool-summary').click()
  const result = page.locator('.tl-msg')
  await expect(result).toContainText('transactions/checkout.lua')
  expect(await result.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1)
  expect(await page.locator('.thread').evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1)
})

test('Workspace restores Auto and Plan across restarts and keeps Auto across scripts', async ({ page }) => {
  await page.addInitScript(() => {
    window.panelTrial = async request => {
      const { execution_mode, history } = request as { execution_mode: string; history: { content: string }[] }
      const path = Object.keys(window.trialDisk.files).find(p => p.endsWith('/counter/button.lua'))!
      return {
        proposed: execution_mode === 'auto' ? [{ path, expected: window.trialDisk.files[path], content: 'if then' }] : [],
        edited_files: [], checkpoints: [], traces: [], provider_used: 'fixture',
        reply: history.length ? 'Resumed ' + history[0].content : 'First answer',
      }
    }
  })
  await page.reload()
  await open(page, 'counter · button.lua')
  await ask(page, 'Prepare an edit to button.lua', 'Auto')
  await expect(page.locator('.turn-assistant').last()).toContainText('Auto stopped before saving')
  expect((await disk(page)).commits).toEqual([])
  await page.reload()
  await open(page, 'counter · button.lua')
  const modes = page.getByRole('group', { name: 'Scout mode' })
  await expect(modes.getByText('Auto')).toHaveAttribute('aria-pressed', 'true')
  await open(page, 'bakery · client.lua')
  await expect(modes.getByText('Auto')).toHaveAttribute('aria-pressed', 'true')
  await captureStep(page, 'scout-auto')
  await open(page, 'counter · button.lua')
  await ask(page, 'Explain this button', 'Plan')
  await expect(page.locator('.turn-assistant').last()).toContainText('First answer')
  await page.reload()
  await open(page, 'counter · button.lua')
  await page.getByLabel('Chat history', { exact: true }).click()
  await page.getByRole('dialog', { name: 'Chat history' }).getByText('Explain this button').click()
  await expect(modes.getByText('Plan')).toHaveAttribute('aria-pressed', 'true')
  await expect(page.locator('.turn-assistant').last()).toContainText('First answer')
  await ask(page, 'Continue', 'Plan')
  await expect(page.locator('.turn-assistant').last()).toContainText('Resumed Explain this button')
})

test('Restoring from a comparison also updates the active Scout turn', async ({ page }) => {
  await open(page, 'bakery · client.lua')
  const before = (await disk(page)).files
  await ask(page, 'Change bread to $3 everywhere. Leave coffee the same.', 'Auto')
  await page.getByText('See Changes', { exact: true }).first().click()
  await captureStep(page, 'scout-compare')
  await page.getByRole('button', { name: 'Revert Changes', exact: true }).click()
  await expect(page.locator('.edit-tag')).toHaveText(['Undone', 'Edited'])
  await expect(page.getByText('See Changes', { exact: true })).toHaveCount(1)
  await page.getByText('Undo this turn').click()
  await expect(page.locator('.edit-tag')).toHaveText(['Undone', 'Undone'])
  expect((await disk(page)).files).toEqual(before)
})

test('Auto saves a checked batch and reopens its undo cards from chat history', async ({ page }) => {
  await open(page, 'bakery · client.lua')
  const before = (await disk(page)).files
  await ask(page, 'Change bread to $3 everywhere. Leave coffee the same.', 'Auto')
  await expect(page.getByText('Undo this turn')).toBeVisible()
  await captureStep(page, 'scout-checkpoints')
  await expect(review(page)).toHaveCount(0)
  expect((await disk(page)).commits[0]).toHaveLength(2)
  await page.getByLabel('New chat', { exact: true }).click()
  await page.getByLabel('Chat history', { exact: true }).click()
  const dialog = page.getByRole('dialog', { name: /^(Chat history|File history|History settings)$/ })
  await captureStep(page, 'chat-history')
  await dialog.getByRole('button', { name: 'File changes' }).click()
  const changes = dialog.getByRole('region', { name: 'File checkpoints' })
  await expect(changes.getByText('config.lua')).toBeVisible()
  await expect(changes.getByText('client.lua')).toBeVisible()
  await captureStep(page, 'scout-file-history')
  await changes.getByLabel('Search file changes').fill('CONFIG')
  await expect(changes.getByText('client.lua')).toHaveCount(0)
  await changes.getByText('config.lua').click()
  await expect(page.getByText('Before this change', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'Back to Editor' }).click()
  await page.getByLabel('Chat history', { exact: true }).click()
  await dialog.getByRole('button', { name: /^Rename Change bread/ }).click()
  await dialog.getByLabel('Chat title').fill('Bread prices')
  await dialog.getByText('Save', { exact: true }).click()
  await dialog.getByLabel('Search chats').fill('Bread')
  await dialog.getByText('Bread prices').click()
  await page.getByText('Undo this turn').click()
  await expect(page.locator('.edit-tag')).toHaveText(['Undone','Undone'])
  expect((await disk(page)).files).toEqual(before)
  await page.getByLabel('Chat history', { exact: true }).click()
  await dialog.getByRole('button', { name: 'File changes' }).click()
  await expect(dialog).toContainText('No restorable saves yet')
  await dialog.getByRole('button', { name: 'Chats', exact: true }).click()
  await dialog.getByRole('button', { name: 'History settings', exact: true }).click()
  await expect(dialog).toContainText(root + '/bakery')
  await captureStep(page, 'scout-history-settings')
  await dialog.getByRole('checkbox').uncheck()
  await dialog.getByText('Back to chats').click()
  await expect(dialog).toContainText('Saving and recall are off')
  await dialog.getByRole('button', { name: 'History settings', exact: true }).click()
  await dialog.getByRole('checkbox').check()
  await dialog.getByText('Back to chats').click()
  await dialog.getByLabel('Delete Bread prices').click()
  await dialog.getByText('Delete chat', { exact: true }).click()
  await expect(dialog).toContainText('No saved chats')
})

for (const [script, item] of [
  ['bakery', 'bread'],
  ['sundries', 'oats'],
]) {
  test(
    script + ' checks both Plan and Build using real simulated callbacks and a disposable file store',
    async ({ page }) => {
      await open(page, script + ' · client.lua')
      const request = 'Change ' + item + ' to $3 everywhere. Leave coffee the same.'
      await ask(page, request, 'Plan')
      await expect(page.locator('.proof')).toContainText('Temporary $4 setting')
      await expect(page.locator('.proof')).toContainText('Display $4 · quoted $4')
      await expect(review(page)).toHaveCount(0)
      expect((await disk(page)).commits).toEqual([])
      await page.getByRole('button', { name: 'Do This Plan' }).click()
      const dialog = review(page)
      await expect(dialog).toContainText('Apply or discard them as a set')
      await expect(dialog.getByRole('checkbox')).toHaveCount(0)
      await dialog.getByRole('button', { name: 'Check selected Lua' }).click()
      await dialog.getByRole('button', { name: 'Apply to 2 files' }).click()
      await expect(dialog).toHaveCount(0)
      const state = await disk(page)
      const path = root + '/' + script + '/'
      expect(state.commits).toEqual([[path + 'config.lua', path + 'client.lua']])
      expect(state.files[path + 'config.lua']).toBe(
        fixtures[script]['config.lua'].replace(item + ' = 5', item + ' = 3')
      )
      expect(state.files[path + 'server.lua']).toBe(fixtures[script]['server.lua'])
      expect(new Set(state.requests)).toEqual(new Set([script]))
      await ask(page, 'Exactly $3 is rejected. Fix the comparison and check $2, $3 and $4.', 'Build')
      await expect(dialog).toContainText('accepted · quoted $3')
      await expect(dialog).toContainText('declined · quoted $3')
      await dialog.getByRole('button', { name: 'Check selected Lua' }).click()
      // The user changes an untouched dependency after the preview.
      await page.evaluate((p) => {
        window.trialDisk.files[p] += '\n-- unrelated manual edit'
      }, path + 'config.lua')
      await dialog.getByRole('button', { name: 'Apply to 1 file' }).click()
      await expect(dialog.getByRole('alert')).toContainText('script changed')
      await dialog.getByRole('button', { name: 'Discard proposal' }).click()
      expect((await disk(page)).commits).toHaveLength(1)
    }
  )
}
test('A saved F5 regression follows an NUI message to a missing server handler and verifies the repaired buffer', async ({
  page,
}) => {
  await open(page, 'counter · button.lua')
  const start = page.getByRole('button', { name: 'Run in Simulator', exact: true }).first()
  const scope = page.getByRole('region', { name: 'What ran' })
  const button = (name: string) => scope.getByRole('button', { name, exact: true })
  await start.click()
  await expect(scope).toContainText('handler.lua')
  await button('Add menu field').click()
  await scope.getByLabel('Send field 1').fill('item')
  await scope.getByLabel('Send value 1', { exact: true }).fill('bread')
  await button('Try action').click()
  await expect(scope.locator('.observations')).toContainText('counter:byu ["bread"]')
  await button('Use as check').first().click()
  await scope.getByLabel('Expected name').fill('counter:buy')
  await scope.getByLabel('Test name').fill('Buy sends one request')
  await button('Save test').click()
  await expect(scope).toContainText('Saved on this device for counter')
  await button('Run check').click()
  await expect(scope).toContainText('Failed · nui buy')
  await button('Follow on server').click()
  await expect(page.locator('.sim-error')).toContainText('counter:byu, found 0')
  await scope.getByText(/Earlier runs/).click()
  await expect(scope).toContainText('Buy sends one request · Check failed')
  await open(page, 'sundries · client.lua')
  await start.click()
  await expect(scope).toContainText('sundries')
  await expect(scope.getByLabel('Saved tests')).toHaveCount(0)
  await page.reload()
  await open(page, 'counter · button.lua')
  const editor = page.locator('.cm-content').first()
  await editor.click()
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.insertText(fixtures.counter['button.lua'].replace('counter:byu', 'counter:buy'))
  await start.click()
  await expect(scope).toContainText('Used unsaved edits in button.lua')
  await scope.getByLabel('Saved tests').selectOption({ label: 'Buy sends one request' })
  await button('Run check').click()
  await expect(scope).toContainText('Passed · nui buy')
  await button('Follow on server').click()
  await expect(scope.locator('.observations')).toContainText('counter:reply [1,"bread",5]')
  await scope.getByLabel('Saved tests').selectOption({ label: 'Buy sends one request' })
  await button('Remove saved test').click()
  await expect(scope.getByLabel('Saved tests')).toHaveCount(0)
  expect((await disk(page)).commits).toEqual([])
})

test('Scout fixes a named event check through a reviewed one-line edit', async ({ page }) => {
  await open(page, 'counter · button.lua')
  const before = (await disk(page)).files
  await page.getByRole('button', { name: 'Run in Simulator', exact: true }).first().click()
  const scope = page.getByRole('region', { name: 'What ran' })
  await scope.getByText('Add menu field').click()
  await scope.getByLabel('Send field 1').fill('item')
  await scope.getByLabel('Send value 1', { exact: true }).fill('bread')
  await scope.getByLabel('Expected result').selectOption('server')
  await scope.getByLabel('Expected name').fill('counter:buy')
  await scope.getByText('Run check').click()
  await expect(scope).toContainText('Failed · nui buy')
  await scope.getByText('Review event fix').click()
  const prompt = page.getByLabel('Message to Scout')
  await expect(prompt).toHaveValue('Fix the failed menu event check.')
  await ask(page, await prompt.inputValue(), 'Plan')
  await expect(page.getByRole('region', { name: 'Recorded simulation results' })).toContainText(
    'counter:reply [1,"bread",5]'
  )
  expect((await disk(page)).files).toEqual(before)
  await ask(page, 'Fix the failed menu event check.', 'Build')
  const dlg = review(page)
  await expect(dlg).toBeVisible()
  await expect(dlg).toContainText('counter:byu')
  await expect(dlg).toContainText('counter:buy')
  await dlg.getByRole('button', { name: 'Check selected Lua' }).click()
  await dlg.getByRole('button', { name: 'Apply to 1 file' }).click()
  await expect(dlg).toHaveCount(0)
  const path = root + '/counter/button.lua'
  expect((await disk(page)).files).toEqual({
    ...before,
    [path]: before[path].replace('counter:byu', 'counter:buy'),
  })
})
test('Review retests selected hunks and rejects a later dependency change', async ({ page }) => {
  await page.addInitScript(() => {
    localStorage.setItem('scout-ide:prefs:v1', JSON.stringify({ theme: 'light' }))
    window.panelTrial = async (request) => {
      const history = (request as { history?: unknown[] }).history
      if (history?.length) {
        sessionStorage.setItem('after-review', JSON.stringify(history))
        return {
          edited_files: [],
          checkpoints: [],
          traces: [],
          reply: 'History recorded',
          provider_used: 'fixture',
        }
      }
      const path = Object.keys(window.trialDisk.files).find((p) => p.endsWith('/counter/button.lua'))!
      const expected = window.trialDisk.files[path]
      return {
        proposed: [
          { path, expected, content: expected.replace('counter:byu', 'counter:buy') + "print('debug')\n" },
        ],
        edited_files: [],
        checkpoints: [],
        traces: [],
        reply: 'One proposed file is pending review. No files have been saved by this proposal.\n\nA proposal for review.',
        model_notes: 'The command opens the inventory. UNSUPPORTED_PHRASE\n\nChanges are pending review. No successful simulation or live result was recorded.',
        provider_used: 'fixture',
      }
    }
  })
  await page.reload()
  await open(page, 'counter · button.lua')
  const before = (await disk(page)).files
  await page.getByRole('button', { name: 'Run in Simulator', exact: true }).first().click()
  const scope = page.getByRole('region', { name: 'What ran' })
  await scope.getByText('Add menu field').click()
  await scope.getByLabel('Send field 1').fill('item')
  await scope.getByLabel('Send value 1', { exact: true }).fill('bread')
  await scope.getByLabel('Expected result').selectOption('server')
  await scope.getByLabel('Expected name').fill('counter:buy')
  await scope.getByText('Run check').click()
  await expect(scope).toContainText('Failed · nui buy')
  await expect(page.getByText('Load order · included')).toHaveCount(1)
  await ask(page, 'Prepare the two requested lines in button.lua for review.', 'Build')
  const dlg = review(page)
  const hunks = dlg.getByRole('checkbox')
  const check = dlg.getByRole('button', { name: 'Check selected Lua' })
  await expect(dlg).toContainText('The last F5 expectation')
  await expect(hunks).toHaveCount(2)
  await expect(dlg).toContainText('2 of 2 changes selected across 1 file')
  await check.click()
  await expect(dlg).toContainText('Matched in simulation')
  await hunks.first().uncheck()
  await expect(dlg).toContainText('1 of 2 changes selected across 1 file')
  await expect(dlg).not.toContainText('Matched in simulation')
  await check.click()
  await expect(dlg).toContainText('Lua file checks passed')
  await expect(dlg).toContainText('Check failed or unavailable')
  await captureStep(page, 'review-checks-light')
  await expect(dlg.getByRole('button', { name: 'Apply despite warnings to 1 file' })).toBeVisible()
  await hunks.first().check()
  await hunks.last().uncheck()
  await check.click()
  await expect(dlg).toContainText('Matched in simulation')
  expect((await disk(page)).files).toEqual(before)
  await page.evaluate((path) => {
    window.trialDisk.files[path] += '-- concurrent edit\n'
  }, root + '/counter/handler.lua')
  await dlg.getByRole('button', { name: 'Apply to 1 file' }).click()
  await expect(dlg.getByRole('alert')).toContainText('The script changed.')
  await dlg.getByRole('button', { name: 'Discard proposal' }).click()
  expect((await disk(page)).commits).toEqual([])
  await page.getByText('Original proposal summary').click()
  await expect(page.getByText('Scout proposed changes to one file.')).toBeVisible()
  await expect(page.locator('.turn-assistant').last()).not.toContainText('pending review')
  const note = page.getByText(/UNSUPPORTED_PHRASE/)
  await expect(note).not.toBeVisible()
  await page.getByText('Model explanation · unverified').click()
  await expect(note).toBeVisible()
  await expect(note).toContainText('No successful simulation or live result was recorded.')
  await expect(note).not.toContainText('pending review')
  await ask(page, 'Explain what the current function does.', 'Plan')
  await expect(page.getByText('History recorded')).toBeVisible()
  const context = await page.evaluate(() => sessionStorage.getItem('after-review'))
  expect(context).toContain('Proposal discarded')
  expect(context).toContain('One proposed file is pending review.')
  expect(context).toContain('A proposal for review.')
  expect(context).not.toContain('UNSUPPORTED_PHRASE')
})

test('Orchard study preserves calculated settings, repairs the menu and follows the real callback back to the client', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 896 })
  await page.route('https://**/*', (route) => route.abort())
  const resource = root + '/orchard'
  const orchard = Object.fromEntries(
    ['config.lua', 'button.lua', 'handler.lua', 'fxmanifest.lua', 'menu.html'].map((name) => [
      resource + '/' + name,
      readFileSync(resolve('scripts/fixtures/orchard/' + name), 'utf8'),
    ])
  )
  await page.evaluate((files) => sessionStorage.setItem('savedFiles', JSON.stringify(files)), orchard)
  await page.reload()
  const before = (await disk(page)).files
  const config = resource + '/config.lua'
  const button = resource + '/button.lua'
  const studio = async () => {
    await page.getByRole('combobox', { name: 'Current script', exact: true }).selectOption(resource)
    await page.getByRole('button', { name: /Change a script/ }).click()
    await expect(page.locator('.res-switch')).toContainText('orchard')
    await page
      .locator('.st-parts')
      .getByRole('button', { name: /^Map & Zones/ })
      .click()
  }
  await studio()
  await page.getByText('Valentine Outpost', { exact: true }).first().click()
  await page.getByRole('textbox', { name: 'Label', exact: true }).fill('Orchard stall')
  await page.locator('.st-actions').getByRole('button', { name: 'Save', exact: true }).click()
  const dlg = review(page)
  await dlg.getByRole('button', { name: 'Save 1 file', exact: true }).click()
  await expect(dlg).toHaveCount(0)
  expect((await disk(page)).files).toEqual({
    ...before,
    [config]: before[config].replace('Valentine Outpost', 'Orchard stall'),
  })
  await page.reload()
  await studio()
  await expect(page.getByText('Orchard stall', { exact: true }).first()).toBeVisible()
  await page.getByRole('button', { name: 'Undo save', exact: true }).click()
  await expect.poll(async () => (await disk(page)).files).toEqual(before)
  await page.reload()
  await open(page, 'orchard · button.lua')
  const start = page.getByRole('button', { name: 'Run in Simulator', exact: true }).first()
  const scope = page.getByRole('region', { name: 'What ran' })
  await start.click()
  await scope.getByLabel('Registered action').selectOption({ label: 'client · nui buy' })
  await scope.getByText('Add menu field').click()
  await scope.getByLabel('Send field 1').fill('item')
  await scope.getByLabel('Send value 1', { exact: true }).fill('bread')
  await scope.getByLabel('Expected result').selectOption('server')
  await scope.getByLabel('Expected name').fill('orchard:buy')
  await scope.getByLabel('Test name').fill('Request the bread price')
  await scope.getByText('Save test', { exact: true }).click()
  await scope.getByText('Run check').click()
  await expect(scope).toContainText('Failed · nui buy')
  await captureStep(page, 'event-failed')
  await scope.getByText('Review event fix').click()
  await ask(page, 'Fix the failed menu event check.', 'Build')
  await expect(dlg).toContainText('orchard:reply [1,"bread",5]')
  await captureStep(page, 'event-review')
  await dlg.getByRole('button', { name: 'Check selected Lua' }).click()
  await dlg.getByRole('button', { name: 'Apply to 1 file' }).click()
  await expect(dlg).toHaveCount(0)
  expect((await disk(page)).files).toEqual({
    ...before,
    [button]: before[button].replace('orchard:byu', 'orchard:buy'),
  })
  await page.reload()
  await open(page, 'orchard · button.lua')
  await start.click()
  await scope.getByLabel('Saved tests').selectOption({ label: 'Request the bread price' })
  await scope.getByText('Run check').click()
  await expect(scope).toContainText('Passed · nui buy')
  await scope.getByText('Follow on server').click()
  await expect(scope.locator('.observations')).toContainText('orchard:reply [1,"bread",5]')
  await scope.getByText('Follow on client').click()
  await expect(scope.locator('.observations')).toContainText('SendNUIMessage')
  await expect(scope.locator('.observations')).toContainText('"price":5')
  await captureStep(page, 'event-reply')
})

test('Local AI shows the Microsoft prerequisite until a fresh check finds it', async ({ page }) => {
  await open(page, 'bakery · client.lua')
  await page.evaluate(() => {
    const api = Reflect.get(window, '__TAURI_INTERNALS__')
    const orig = api.invoke
    api.invoke = async (cmd: string, args: Record<string, unknown> = {}) => {
      if (cmd === 'get_slm_status_cmd') return {
        running: false, model_present: true, llama_server_present: true,
        model_tier: 'Scout 1.0', needs_vc_runtime: !Reflect.get(window, 'vcInstalled'),
      }
      if (cmd === 'plugin:shell|open') {
        Reflect.set(window, 'scoutDownload', args.path)
        return
      }
      return orig(cmd, args)
    }
  })
  await page.getByRole('button', { name: 'Settings', exact: true }).first().click()
  await page.getByRole('navigation', { name: 'Settings pages' }).getByRole('button', { name: 'Models', exact: true }).click()
  const refresh = page.getByRole('button', { name: 'Check Again', exact: true })
  await refresh.click()
  const download = page.getByRole('button', { name: 'Get Visual C++ from Microsoft' })
  await expect(download).toBeVisible()
  expect(await page.evaluate(() => Reflect.get(window, 'scoutDownload'))).toBeUndefined()
  await download.click()
  await expect.poll(() => page.evaluate(() => Reflect.get(window, 'scoutDownload'))).toBe('https://aka.ms/vc14/vc_redist.x64.exe')
  await page.evaluate(() => Reflect.set(window, 'vcInstalled', true))
  await refresh.click()
  await expect(download).toHaveCount(0)
})

test('Session models require an exact build match, report startup and reset without replacing the installation', async ({
  page,
}) => {
  await open(page, 'bakery · client.lua')
  await page.evaluate(
    ({ sha256, bytes, reference }) => {
      const api = Reflect.get(window, '__TAURI_INTERNALS__')
      const orig = api.invoke
      const installed = {
        running: false,
        model_present: true,
        llama_server_present: true,
        model_tier: 'Scout 1.0 Lite',
        model_alias: 'scout-1-lite',
        model_path: 'C:/installed/lite.gguf',
        execution_mode: 'standby',
      }
      let current: Record<string, unknown> = installed
      let choice = 0
      let inspections = 0
      let interrupt: (() => void) | undefined
      api.invoke = async (cmd: string, args: Record<string, unknown> = {}) => {
        if (cmd === 'get_slm_status_cmd') return { ...current }
        if (cmd === 'inspect_installed_model_cmd') {
          if (current.running || current.custom) throw Error('Unexpected inspection')
          return inspections++ === 0
            ? { ...current, model_sha256: reference.sha256.gguf, model_bytes: reference.bytes }
            : { ...current, model_sha256: sha256, model_bytes: bytes }
        }
        if (cmd === 'plugin:dialog|open')
          return [
            'C:/test/truncated.gguf',
            'C:/test/slow.gguf',
            'C:/test/model.gguf',
            null,
            'C:/test/unknown.gguf',
          ][choice++]
        if (cmd === 'local_model_progress_cmd')
          return interrupt ? { generation: 31, done: 512, total: 1024, launching: false } : null
        if (cmd === 'cancel_local_operation_cmd') {
          if (args.generation !== 31 || !interrupt) return false
          interrupt()
          interrupt = undefined
          return true
        }
        if (cmd === 'select_local_model_cmd') {
          if (current.running) throw Error('Stop first.')
          if (args.modelPath === 'C:/test/slow.gguf')
            return new Promise((_, reject) => {
              interrupt = () => reject(new Error('Local model check cancelled.'))
            })
          if (args.modelPath === 'C:/test/truncated.gguf') throw Error('Incomplete GGUF header.')
          current =
            args.modelPath === null
              ? installed
              : {
                  ...installed,
                  custom: true,
                  model_tier: 'Scout Custom',
                  model_path: args.modelPath,
                  model_alias: 'scout-1',
                  model_sha256: args.modelPath === 'C:/test/unknown.gguf' ? 'a'.repeat(64) : sha256,
                  model_bytes: bytes,
                }
          return { ...current }
        }
        if (cmd === 'start_slm_cmd') {
          current = { ...current, running: true, rdr2_running: true, execution_mode: 'gpu' }
          return { ...current }
        }
        if (cmd === 'stop_slm_cmd') {
          current = { ...current, running: false, execution_mode: 'standby' }
          return { ...current }
        }
        return orig(cmd, args)
      }
    },
    { sha256: models.v5.sha256.gguf, bytes: models.v5.bytes, reference: baseline }
  )
  await page.getByRole('button', { name: 'Settings', exact: true }).first().click()
  await page
    .getByRole('navigation', { name: 'Settings pages' })
    .getByRole('button', { name: 'Models', exact: true })
    .click()
  await page.getByRole('button', { name: 'Check Again', exact: true }).click()
  const files = page.getByRole('group', { name: 'Local model file' })
  await expect(files).toContainText('Scout 1.0 Lite')
  await files.getByText('File details').click()
  await expect(files.getByText('Recorded test results')).toHaveCount(0)
  await files.getByRole('button',{ name: 'Check installed file' }).click()
  await expect(files).toContainText('Matches the previous Scout 1 release.')
  await expect(files).toContainText(baseline.sha256.gguf)
  await files.getByText('Recorded test results').click()
  await expect(files.getByRole('row', { name: /Focused tools/ })).toContainText('0/8')
  await files.getByRole('button', { name: 'Recheck installed file' }).click()
  await expect(files).toContainText('Matches Scout 1 Studio v5.')
  await expect(files).not.toContainText(baseline.sha256.gguf)
  await files.getByText('Recorded test results').click()
  await expect(files.getByRole('row', { name: /Focused tools/ })).toContainText('8/8')
  await files.getByText('Recorded test results').click()
  await files.getByText('File details').click()
  await files.getByText('Try another local model').click()
  const pick = files.getByRole('button', { name: 'Choose GGUF' })
  await pick.click()
  await expect(files.getByRole('alert')).toContainText('Incomplete GGUF')
  await expect(files).toContainText('lite.gguf')
  await expect(files).toContainText('Scout 1 Studio v5')
  await pick.click()
  await expect(files.getByRole('progressbar')).toHaveAttribute('value', '512')
  await expect(files).toContainText('50%')
  await files.getByRole('button', { name: 'Cancel file check' }).click()
  await expect(files.getByRole('status')).toContainText('File check cancelled')
  await expect(files).toContainText('lite.gguf')
  await expect(files).toContainText('Scout 1 Studio v5')
  await pick.click()
  await expect(files).toContainText('Scout 1 Studio v5')
  await files.getByText('File details').click()
  await expect(files).toContainText(models.v5.sha256.gguf)
  await expect(files).toContainText('C:/test/model.gguf')
  const card = files.getByText('Recorded test results')
  await card.click()
  await expect(files.getByRole('row', { name: /Focused tools/ })).toContainText('8/8')
  await expect(files.getByRole('row', { name: /All tools/ })).toContainText('4/8')
  await expect(files.getByText(/No live game was involved/)).toBeVisible()
  if (process.env.SCOUT_SCREENSHOTS) {
    await files.getByRole('row', { name: /Focused tools/ }).scrollIntoViewIfNeeded()
    await captureStep(page, 'settings-v5')
  }
  await card.click()
  await pick.click()
  await expect(files).toContainText('Scout 1 Studio v5')
  const reset = files.getByRole('button', { name: 'Use default model' })
  await page.getByRole('button', { name: 'Start', exact: true }).click()
  await expect(reset).toBeDisabled()
  await expect(pick).toBeDisabled()
  await expect(files).toContainText('Restart the model for CPU mode')
  await page.getByRole('button', { name: 'Stop', exact: true }).click()
  await reset.click()
  await expect(files).toContainText('Scout 1.0 Lite')
  await expect(files).not.toContainText('Scout 1 Studio')
  await expect(card).toHaveCount(0)
  await files.getByText('Try another local model').click()
  await pick.click()
  await expect(files).toContainText('Local GGUF · aaaaaaaaaa')
  await expect(card).toHaveCount(0)
  await expect(files).toContainText('Unknown build')
  await reset.click()
  expect((await disk(page)).commits).toEqual([])
})

test('Cloud chat excludes local history and files until shared and keeps project results out after revocation', async ({
  page,
}) => {
  await page.addInitScript(() => {
    localStorage.setItem(
      'scout-ide:agent-cfg:v1',
      JSON.stringify({
        mode: 'slm',
        byokProvider: 'custom',
        customBaseUrl: 'http://127.0.0.1:1/v1',
        byokModel: 'trial-chat',
      })
    )
    window.panelTrial = async (request) => {
      const records = JSON.parse(sessionStorage.getItem('destination-test') || '[]')
      records.push(request)
      sessionStorage.setItem('destination-test', JSON.stringify(records))
      return {
        reply: 'Trial reply ' + records.length,
        provider_used: 'Test adapter',
        traces: [],
        checkpoints: [],
        edited_files: [],
        budget: { estimated_tokens: 12, max_tokens: 4000, usage_pct: 0.3, compacted: false },
      }
    }
  })
  await page.reload()
  await open(page, 'bakery · client.lua')
  const box = page.getByLabel('Message to Scout')
  const send = page.getByRole('button', { name: 'Send', exact: true })
  const records = async () =>
    page.evaluate(() => JSON.parse(sessionStorage.getItem('destination-test') || '[]'))
  await expect(page.locator('.model-label')).toContainText('Scout 1')
  await ask(page, 'Describe the local stock function and LOCAL_ONLY', 'Plan')
  await expect(page.getByText('Trial reply 1', { exact: true })).toBeVisible()
  await box.fill('Unsent LOCAL_DRAFT')
  await page.locator('.model-ctl').click()
  await page.getByRole('button', { name: /trial-chat/ }).click()
  const approve = page.getByRole('checkbox', { name: 'Share project with Custom' })
  await expect(approve).not.toBeChecked()
  await expect(box).toHaveValue('')
  await expect(page.getByText('Trial reply 1', { exact: true })).toHaveCount(0)
  await box.fill('Only this question')
  await send.click()
  await expect(page.getByText('Trial reply 2', { exact: true })).toBeVisible()
  const chat = (await records())[1]
  expect(chat).toMatchObject({
    provider: 'custom',
    execution_mode: 'plan',
    tool_scope: 'chat',
    workspace_root: null,
    server_root: null,
    active_file_path: null,
    active_file_content: null,
    selected_text: null,
    redlookup_mcp_url: null,
    attached_context: null,
    enabled_skills: [],
    history: [],
  })
  expect(JSON.stringify(chat)).not.toMatch(/LOCAL_|studio-trial|bakery/)
  await box.fill('Explain my project and PROJECT_ONLY')
  await approve.check()
  await expect(box).toHaveValue('Explain my project and PROJECT_ONLY')
  await expect(page.getByText('Load order · included')).toHaveCount(1)
  await send.click()
  await expect(page.getByText('Trial reply 3', { exact: true })).toBeVisible()
  const withProject = (await records())[2]
  expect(withProject.workspace_root).toContain('bakery')
  expect(withProject.history).toHaveLength(0)
  expect(withProject.active_file_content).toContain('Register')
  expect(withProject.attached_context.length).toBeGreaterThan(0)
  await approve.uncheck()
  await expect(page.getByText('Trial reply 3', { exact: true })).toHaveCount(0)
  await expect(page.getByText('Trial reply 2', { exact: true })).toBeVisible()
  await box.fill('And again')
  await send.click()
  await expect(page.getByText('Trial reply 4', { exact: true })).toBeVisible()
  const again = (await records())[3]
  expect(again.history.map((m: { content: string }) => m.content)).toEqual([
    'Only this question',
    'Trial reply 2',
  ])
  expect(JSON.stringify(again)).not.toMatch(/PROJECT_ONLY|LOCAL_|studio-trial|bakery/)
  await page.locator('.model-ctl').click()
  await page.getByRole('button', { name: /Scout 1.0 Running on this PC/ }).click()
  await expect(box).toHaveValue('Unsent LOCAL_DRAFT')
  await expect(page.getByText('Trial reply 1', { exact: true })).toBeVisible()
})

test('Chat history controls apply only to the chosen script and require a second click to clear', async ({
  page,
}) => {
  await open(page, 'bakery · client.lua')
  await page.getByRole('button', { name: 'Settings', exact: true }).first().click()
  await page.getByRole('button', { name: /^Notes \d+ saved/ }).click()
  const region = page.getByRole('region', { name: 'Local chat history' })
  const scope = region.getByRole('combobox')
  const check = region.getByRole('checkbox')
  await expect(region).toContainText('Earlier chat in studio-trial')
  await scope.selectOption(root + '/bakery')
  await expect(region).toContainText('Earlier chat in bakery')
  await check.uncheck()
  await expect(region).not.toContainText('Earlier chat in bakery')
  await scope.selectOption(root + '/sundries')
  await expect(check).toBeChecked()
  await expect(region).toContainText('Earlier chat in sundries')
  await region.getByText('Clear local history').click()
  await region.getByText('Keep', { exact: true }).click()
  await expect(region).toContainText('Earlier chat in sundries')
  await region.getByText('Clear local history').click()
  await region.getByText('Remove local turns').click()
  await expect(region).toContainText('Cleared 1 saved')
  await expect(region).not.toContainText('Earlier chat in sundries')
  await scope.selectOption(root + '/bakery')
  await expect(check).not.toBeChecked()
  await check.check()
  await expect(region).toContainText('Earlier chat in bakery')
  expect((await disk(page)).commits).toEqual([])
})

test('Panel choices follow the resource through switches, focus mode and a fresh window', async ({ page }) => {
  const bottom = page.getByRole('button', { name: 'Bottom panel', exact: true })
  const right = page.getByRole('button', { name: 'Scout and RedLookup panel', exact: true })
  await open(page, 'bakery · client.lua')
  const prompt = page.getByLabel('Message to Scout')
  await prompt.fill('Keep this bakery draft')
  await right.click()
  await expect(right).toHaveAttribute('aria-pressed', 'false')
  if ((await bottom.getAttribute('aria-pressed')) === 'true') await bottom.click()
  await open(page, 'sundries · client.lua')
  await expect(right).toHaveAttribute('aria-pressed', 'true')
  if ((await bottom.getAttribute('aria-pressed')) === 'false') await bottom.click()
  await expect(prompt).toHaveValue('')
  await open(page, 'bakery · client.lua')
  await expect(right).toHaveAttribute('aria-pressed', 'false')
  await expect(bottom).toHaveAttribute('aria-pressed', 'false')
  await right.click()
  await expect(prompt).toHaveValue('Keep this bakery draft')
  await right.click()
  await page.getByRole('button', { name: 'Ship', exact: true }).click()
  await expect(page.getByRole('combobox', { name: 'What to package' })).toBeVisible()
  await page.reload()
  await open(page, 'sundries · client.lua')
  await expect(right).toHaveAttribute('aria-pressed', 'true')
  await expect(bottom).toHaveAttribute('aria-pressed', 'true')
  await open(page, 'bakery · client.lua')
  await expect(right).toHaveAttribute('aria-pressed', 'false')
  await expect(bottom).toHaveAttribute('aria-pressed', 'false')
})
test('An unsent draft follows its resource and the reward explanation comes from an observed VORP call', async ({
  page,
}) => {
  await open(page, 'bakery · client.lua')
  await page.getByLabel('Message to Scout').fill('Review my bakery')
  await open(page, 'reward_client.lua')
  await expect(page.getByLabel('Message to Scout')).toHaveValue('')
  await ask(page, 'What does this resource do? Does it sell bread?', 'Plan')
  await expect(page.locator('.turn-assistant').last()).toContainText('pay the player $25')
  await expect(page.locator('.turn-assistant').last()).toContainText('No VORP inventory change was observed')
  await open(page, 'sundries · client.lua')
  await ask(page, 'F5 went red', 'Plan')
  await expect(page.locator('.turn-assistant').last()).toContainText('share the first error')
  await open(page, 'bakery · client.lua')
  await expect(page.getByLabel('Message to Scout')).toHaveValue('Review my bakery')
  expect((await disk(page)).commits).toEqual([])
})

test('Ship binds scores and ZIP files to one resource, rejects late checks and previews both startup changes', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1140, height: 712 })
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const score = page.locator('.score-ring')
  const zip = page.locator('.zip-banner')
  const target = page.getByRole('combobox', { name: 'What to package' })
  await open(page, 'sundries · client.lua')
  await button('Ship').click()
  await expect(target).toHaveValue(root + '/sundries')
  await expect(score).toHaveText('92')
  await target.selectOption(root + '/bakery')
  await expect(score).toHaveText('100')
  await page.getByText('Install order and package version').click()
  await expect(page.locator('.install-steps')).toContainText('private_wallet')
  await expect(page.locator('.install-steps')).toContainText('install.sql')
  await button('Create Zip').click()
  await expect(zip).toContainText('bakery.zip')
  await captureStep(page, 'ship-checked')
  await page.evaluate(() => {
    window.trialDisk.slow = true
  })
  await target.selectOption(root + '/sundries')
  await expect(score).toHaveCount(0)
  await expect(zip).toHaveCount(0)
  await expect(page.getByText(/bakery\.zip/)).toHaveCount(0)
  await expect(button('Create Zip')).toBeDisabled()
  await captureStep(page, 'ship-changed')
  await target.selectOption(root + '/reward')
  await expect(page.locator('.score-meta h3')).toHaveText('reward')
  const startup = page.getByRole('region', { name: 'Test server startup' })
  await button('Preview server.cfg change').click()
  await expect(startup).toContainText('+ ensure reward')
  await expect(button('Enable on next start')).toBeDisabled()
  expect((await disk(page)).startup).toBeUndefined()
  await startup.getByRole('checkbox').check()
  await button('Enable on next start').click()
  await expect(startup).toContainText('Added startup lines')
  expect((await disk(page)).startup).toBe('ensure reward')
  await button('Preview server.cfg change').click()
  await expect(startup).toContainText('− ensure reward')
  await startup.getByRole('checkbox').check()
  await button('Remove startup lines').click()
  await expect(startup).toContainText('Removed Scout')
  expect((await disk(page)).startup).toBe('')
  // Complete the deliberately slow check for the previous script.
  await page.evaluate(async () => {
    if (!window.finishDelayedCheck) throw Error('No pending release audit')
    window.finishDelayedCheck()
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)))
  })
  await expect(page.locator('.score-meta h3')).toHaveText('reward')
  await page.evaluate(() => {
    window.trialDisk.failDigest = true
  })
  await button('Create Zip').click()
  await expect(score).toHaveCount(0)
  await expect(button('Create Zip')).toBeDisabled()
  expect((await disk(page)).archives).toEqual(['test-bakery'])
  await button('Project').click()
  await open(page, 'bakery · client.lua')
  const editor = page.locator('.cm-content').first()
  await editor.click()
  await editor.press('Control+End')
  await page.keyboard.insertText('\n-- new draft')
  await button('Ship').click()
  await expect(target).toHaveValue(root + '/bakery')
  await expect(page.locator('.release-notice')).toContainText('Save your changes')
  await captureStep(page, 'ship-unsaved')
  await expect(button('Create Zip')).toBeDisabled()
  await expect(score).toHaveCount(0)
})

test('A developer can patch source literals, preserve calculated Lua and undo the batch after reopening', async ({
  page,
}) => {
  page.setDefaultTimeout(5500)
  await page.setViewportSize({ width: 1440, height: 896 })
  await page.route('https://**/*', (route) => route.abort())
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const part = (label: RegExp) => page.locator('.st-parts').getByRole('button', { name: label }).click()
  const openStudio = async (key: string) => {
    await page.getByRole('combobox', { name: 'Current script', exact: true }).selectOption(root + '/' + key)
    await page.getByRole('button', { name: /Change a script/ }).click()
    await expect(page.locator('.res-switch')).toContainText(key)
  }
  const price = page.getByRole('spinbutton', { name: /Amount/ })
  async function inspectAmount() {
    await part(/^Logic/)
    await button('Steps & tests').click()
    await page
      .locator('.logic-list article')
      .filter({ hasText: /Give \$/ })
      .getByRole('button', { name: 'Edit', exact: true })
      .click()
  }
  await openStudio('reward')
  const start = await disk(page)
  const config = root + '/reward/config.lua'
  await part(/^Map & Zones/)
  await page.getByText('Valentine Outpost', { exact: true }).first().click()
  await page.getByRole('textbox', { name: 'Label', exact: true }).fill('Town Bakery')
  await inspectAmount()
  await expect(price).toHaveValue('25')
  await price.fill('135')
  await page.locator('.st-actions').getByRole('button', { name: 'Save', exact: true }).click()
  const dlg = review(page)
  await expect(dlg).toContainText('config.lua')
  await dlg.getByRole('button', { name: 'Save 1 file', exact: true }).click()
  await expect(dlg).toHaveCount(0)
  const saved = await disk(page)
  expect(saved.commits).toEqual([[config]])
  expect(saved.files).toEqual({
    ...start.files,
    [config]: start.files[config]
      .replace('Valentine Outpost', 'Town Bakery')
      .replace('RewardAmount = 25,', 'RewardAmount = 135,'),
  })
  await page.reload()
  await openStudio('reward')
  await part(/^Map & Zones/)
  await expect(page.getByText('Town Bakery', { exact: true }).first()).toBeVisible()
  await inspectAmount()
  await expect(price).toHaveValue('135')
  await button('Undo save').click()
  await expect.poll(async () => (await disk(page)).files[config]).toBe(start.files[config])
  await page.reload()
  await openStudio('computed')
  await inspectAmount()
  await expect(price).toBeDisabled()
  await expect(page.getByText('View only. This value is calculated in your code.')).toBeVisible()
  expect((await disk(page)).files).toEqual(start.files)
})

test('A custom account action shows actual transfers, denied requests and partial failure', async ({
  page,
}) => {
  const folder = root + '/bistro'
  const { FLOW_TEMPLATES } = await import('../../src/components/flow/flowModel')
  const logic = FLOW_TEMPLATES.find((t) => t.id === 'shop-purchase')!.build()
  Object.assign(logic.nodes[2].config, { amount: '4.95' })
  Object.assign(logic.nodes[4].config, { item: 'baguette', count: '3' })
  const data = {
    version: 1,
    layout: 'full',
    identity: { framework: 'vorp', dbDriver: 'oxmysql' },
    logic,
    database: { tables: [] },
    interface: { widgets: [] },
    map: { features: [] },
    prompts: { items: [] },
    written: {},
  }
  await page.evaluate((files) => sessionStorage.setItem('savedFiles', JSON.stringify(files)), {
    [folder + '/fxmanifest.lua']: "game 'rdr3'\n",
    [folder + '/.scout/studio.json']: JSON.stringify(data),
  })
  await page.reload()
  page.setDefaultTimeout(6000)
  await page.getByRole('combobox', { name: 'Current script', exact: true }).selectOption(folder)
  await page.getByRole('button', { name: /Change a script/ }).click()
  await page
    .locator('.st-parts')
    .getByRole('button', { name: /^Logic/ })
    .click()
  await page.getByText('Custom account changes need a server check').click()
  await expect(page.locator('.fn-policy')).toContainText('bistro:scout:authorize:f_nui')
  await page.getByRole('button', { name: 'Steps & tests' }).click()
  const list = page.locator('.logic-list')
  const result = list.getByRole('status')
  for (const [name, expected] of [
    ['Test with approval', '-4.95 cash, +3 baguette'],
    ['Test denied', 'server declined the request'],
    ['Test failed transfer', 'simulated account failure'],
    ['Test failed write', '-4.95 cash. Earlier changes still took effect.'],
  ]) {
    await list.getByRole('button', { name }).click()
    await expect(result).toContainText(expected, { timeout: 18000 })
    await expect(result).toContainText('Simulated locally')
    if (name !== 'Test with approval') await expect(result).not.toContainText('+3 baguette')
  }
  expect((await disk(page)).commits).toEqual([])
})

test('Studio shows damaged designs and the exact limits of a partial import', async ({ page }) => {
  page.setDefaultTimeout(6000)
  const folder = root + '/partial'
  const data = {
    version: 1,
    layout: 'full',
    identity: { framework: 'vorp', dbDriver: 'oxmysql' },
    logic: { nodes: [], edges: [] },
    database: { tables: [] },
    interface: { widgets: [] },
    prompts: { items: [] },
    map: {
      features: [
        {
          id: 'counter',
          kind: 'blip',
          label: 'Counter',
          sprite: 'blip',
          color: 'red',
          x: 'unknown',
          y: 2,
          z: 5,
          heading: 0,
        },
      ],
    },
  }
  const files: Record<string, string> = {
    [folder + '/fxmanifest.lua']: "game 'rdr3'\n",
    [folder + '/.scout/studio.json']: JSON.stringify(data),
    [folder + '/locked.sql']: '-- private table',
    [folder + '/index.html']: '<div>Imported menu</div>',
  }
  for (let i = 0; i < 31; i++)
    files[folder + '/' + i + '.lua'] = i === 30 ? 'local prompt = UiPromptRegisterBegin()' : '-- example'
  for (let i = 0; i < 10; i++) files[folder + '/' + i + '.sql'] = '-- table ' + i
  await page.evaluate((files) => sessionStorage.setItem('savedFiles', JSON.stringify(files)), files)
  await page.reload()
  const before = await disk(page)
  await page.getByRole('combobox', { name: 'Current script', exact: true }).selectOption(folder)
  await page.getByRole('button', { name: /Change a script/ }).click()
  await page
    .locator('.st-parts')
    .getByRole('button', { name: /^Overview/ })
    .click()
  const scan = page.locator('section.scan')
  await expect(scan).toContainText('Studio cannot open this version')
  await expect(scan).toContainText('30 of 31 source Lua files')
  await expect(scan).toContainText('9 of 11 source SQL files')
  await expect(scan).toContainText('quick scan skipped 2 files')
  await scan.getByRole('button', { name: 'Scan all indexed files' }).click()
  await expect(scan).toContainText('31 of 31 source Lua files')
  await expect(scan).toContainText('1 prompt registration')
  await expect(scan).toContainText('10 of 11 source SQL files')
  await expect(scan).not.toContainText('quick scan skipped')
  await expect(scan).toContainText('Unreadable · ' + folder + '/locked.sql')
  await expect(scan).toContainText('Menu · ' + folder + '/index.html')
  expect((await disk(page)).files).toEqual(before.files)
})

test('Reconnect a legacy three-button shop without changing the original files', async ({ page }) => {
  page.setDefaultTimeout(6000)
  await page.setViewportSize({ width: 1200, height: 860 })
  const { NUI_TEMPLATES } = await import('../../src/components/nui/nuiDesignerModel')
  const { FLOW_TEMPLATES, DEFAULT_SQL_TABLES } = await import('../../src/components/flow/flowModel')
  const widgets = NUI_TEMPLATES.find((t) => t.id === 'saloon-shop')!.build()
  widgets.find((w) => w.name === 'Buy Lantern Oil')!.text = 'Lantern Oil · $9'
  const data = {
    version: 1,
    layout: 'full',
    identity: { framework: 'vorp', dbDriver: 'oxmysql' },
    logic: FLOW_TEMPLATES.find((t) => t.id === 'shop-purchase')!.build(),
    database: { tables: DEFAULT_SQL_TABLES },
    interface: { widgets },
    map: { features: [] },
    prompts: { items: [] },
    written: {},
  }
  const folder = root + '/sunset-store'
  await page.evaluate((files) => sessionStorage.setItem('savedFiles', JSON.stringify(files)), {
    [folder + '/fxmanifest.lua']: "game 'rdr3'\n",
    [folder + '/.scout/studio.json']: JSON.stringify(data),
  })
  await page.reload()
  const before = await disk(page)
  await page.getByRole('combobox', { name: 'Current script', exact: true }).selectOption(folder)
  await page.getByRole('button', { name: /Change a script/ }).click()
  await page
    .locator('.st-parts')
    .getByRole('button', { name: /^Overview/ })
    .click()
  const recovery = page.locator('section.recover')
  await expect(recovery).toContainText('takes 25 cash and gives 1 × saddlebag')
  await expect(recovery).toContainText('The button sends $8')
  const oil = recovery.getByRole('group', { name: 'Lantern Oil · $9' })
  const price = oil.getByLabel('Price ($)')
  await expect(price).toHaveValue('')
  await recovery.getByRole('button', { name: 'Fill missing practice IDs' }).click()
  await expect(oil.getByLabel('Inventory ID')).toHaveValue('lantern_oil')
  const create = recovery.getByRole('button', { name: 'Create practice shop' })
  await create.click()
  await expect(recovery.getByRole('alert')).toContainText('Lantern Oil')
  await price.fill('8')
  await create.click()
  const choice = page.getByRole('combobox', { name: 'Choice', exact: true })
  await choice.selectOption({ label: 'Lantern Oil · $8' })
  await page.getByRole('combobox', { name: 'Situation', exact: true }).selectOption('exact')
  await page.getByRole('button', { name: 'Run test', exact: true }).click()
  await expect(page.locator('.play-report .effects')).toContainText('$8 → $0', { timeout: 18000 })
  await expect(page.locator('.play-report')).toContainText('lantern_oil')
  const after = await disk(page)
  expect(after.files).toEqual(before.files)
  expect(after.commits).toEqual([])
})

test('Extra prompts run only the connected delivery and reject conflicting controls', async ({ page }) => {
  await page.setViewportSize({ width: 1120, height: 740 })
  await page.getByRole('button', { name: /Create something/ }).click()
  const wizard = page.getByRole('dialog')
  await wizard.getByLabel('Resource name').fill('parcel-service')
  await wizard.getByRole('button', { name: /^Delivery job/ }).click()
  await wizard.getByRole('button', { name: 'Design in Studio' }).click()
  await page
    .getByRole('navigation', { name: 'Connected activity' })
    .getByRole('button', { name: 'Hold G', exact: true })
    .click()
  await page.getByRole('button', { name: 'Extra prompts', exact: true }).click()
  await page.getByRole('button', { name: 'Add Prompt', exact: true }).click()
  await page.getByLabel('Text for prompt 1').fill('Accept parcel')
  const row = page.locator('.pr-item-row').first()
  const key = page.getByLabel('Key for prompt 1', { exact: true })
  await expect(row.getByRole('combobox', { name: 'Action', exact: true })).toHaveValue('job')
  await expect(row.getByRole('combobox', { name: 'Location' })).toBeDisabled()
  const play = page.getByRole('button', { name: 'Test prompt Accept parcel' })
  await key.selectOption('0x760A9C6F')
  await expect(page.getByText(/both use G here/).first()).toBeVisible()
  await expect(play).toBeDisabled()
  await key.selectOption('0xCEFD9220')
  for (const mode of ['native', 'bcc', 'kibook']) {
    await page.getByLabel('Write the code with').selectOption(mode)
    await page.getByLabel('How to press the key for prompt 1').selectOption(mode === 'bcc' ? 'tap' : 'hold')
    await expect(row.getByRole('status')).toHaveCount(0)
    await play.click()
    await expect(row.getByRole('status')).toContainText(
      '4 client checks passed. The client sent one job request.'
    )
  }
  await row.getByRole('combobox', { name: 'Action', exact: true }).selectOption('event')
  await row.getByLabel('Local event').fill('parcel:inspect')
  await expect(row.getByText(/No listener found/)).toBeVisible()
  await play.click()
  await expect(row.getByRole('status')).toContainText('one local event')
  await page.setViewportSize({ width: 820, height: 615 })
  await page.getByRole('button', { name: 'Show prompt Lua' }).click()
  await expect(page.getByLabel('Code for these prompts')).toContainText('parcel:inspect')
  await page.getByRole('button', { name: 'Back to prompts' }).click()
  await expect(play).toBeVisible()
  expect((await disk(page)).commits).toEqual([])
})
test('Check an activity price before changing a draft and invalidate earlier results after undo', async ({
  page,
}) => {
  test.slow()
  await page.setViewportSize({ width: 1480, height: 920 })
  await page.getByRole('button', { name: /Create something/ }).click()
  const wizard = page.getByRole('dialog')
  await wizard.getByLabel('Resource name').fill('market-draft')
  await wizard.getByRole('button', { name: /^Shop\b/ }).click()
  await wizard.getByRole('button', { name: 'Design in Studio' }).click()
  await page.getByRole('combobox', { name: 'Situation', exact: true }).selectOption('full')
  await page.getByRole('button', { name: 'Run test', exact: true }).click()
  await page.getByRole('button', { name: 'Ask Scout why', exact: true }).click()
  const question = page.getByLabel('Message to Scout')
  await expect(question).toHaveValue('Explain the selected play test and what to try next.')
  await page.getByRole('button', { name: 'Send', exact: true }).click()
  await expect(page.locator('.turn-assistant').last()).toContainText('could not carry')
  await expect(page.locator('.turn-assistant').last()).toContainText('space in the bag')
  const price = page.getByLabel('Total price ($)')
  await ask(page, 'Change bread from $5 to $3', 'Plan')
  const result = page.getByRole('region', { name: 'Proposed activity checks' })
  await expect(result).toContainText('Proposed draft · Local checks matched', { timeout: 14000 })
  await expect(result).toContainText('$3 → $0')
  await expect(result).toContainText('$2 → $2')
  await expect(result).toContainText('$4 → $1')
  await expect(result).toContainText('Completed receipts')
  await expect(price).toHaveValue('5')
  await page.getByRole('button', { name: 'Do This Plan' }).click()
  const apply = page.getByRole('button', { name: 'Update draft' })
  await expect(apply).toBeVisible({ timeout: 13000 })
  await expect(price).toHaveValue('5')
  await apply.click()
  await expect(price).toHaveValue('3')
  await expect(result.last()).toContainText('Current draft · Local checks matched')
  await page.getByRole('button', { name: 'Undo draft change' }).click()
  await expect(price).toHaveValue('5')
  await expect(result.last()).toContainText('Earlier version')
  expect((await disk(page)).commits).toEqual([])
})

test('Studio points to changed, missing and unsaved code before a creator reviews a save', async ({ page }) => {
  page.setDefaultTimeout(6000)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  await page.getByRole('button', { name: /Create something/ }).click()
  const wizard = page.getByRole('dialog')
  await wizard.getByLabel('Resource name').fill('counter-drift')
  await wizard.getByRole('button', { name: /^Shop\b/ }).click()
  await wizard.getByRole('button', { name: 'Design in Studio' }).click()
  await button('Review changes').click()
  await review(page).getByRole('button', { name: /^Save \d+ files?$/ }).click()
  await expect(button('Undo save')).toBeVisible()
  const prefix = root + '/counter-drift/'
  const initial = (await disk(page)).files
  const notice = page.locator('.file-notice')
  await expect(notice).toHaveCount(0)
  await page.evaluate((prefix) => {
    delete window.trialDisk.files[prefix + 'config.lua']
    window.trialDisk.files[prefix + 'server/main.lua'] = '-- manual handler\n'
    window.dispatchEvent(new Event('focus'))
  }, prefix)
  await expect(notice.locator('summary')).toContainText('Check 2 files')
  await expect(page.locator('.res-status')).toHaveText('Check files')
  await expect(notice.locator('summary')).toContainText('Studio tests the design only')
  await notice.locator('summary').click()
  await expect(notice).toContainText('Missing file')
  await expect(notice).toContainText('Changed on disk')
  await captureStep(page, 'files-changed')
  await expect(button('Open config.lua')).toHaveCount(0)
  await page.evaluate((files) => Object.assign(window.trialDisk.files, files), initial)
  await button('Check again').click()
  await expect(notice).toHaveCount(0)
  await expect(page.locator('.res-status')).toHaveText('Saved')
  await button('Code').click()
  await page.locator('.st-file-select').selectOption(prefix + 'config.lua')
  const editor = page.locator('.st-code-body .cm-content')
  await expect(editor).toContainText('Config')
  await editor.click()
  await page.keyboard.press('Control+Home')
  await page.keyboard.insertText('-- my own change\n')
  await button('Visual').click()
  await expect(notice.locator('summary')).toContainText('Check 1 file')
  await notice.locator('summary').click()
  await expect(notice).toContainText('Unsaved edits')
  await button('Open config.lua').click()
  await expect(page.locator('.cm-content').first()).toContainText('my own change')
  expect((await disk(page)).files).toEqual(initial)
  expect((await disk(page)).commits).toHaveLength(1)
})

test('A creator can save a checked draft, reopen it, retest a change and restore the prior version', async ({
  page,
}) => {
  test.slow()
  page.setDefaultTimeout(5500)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  await page.setViewportSize({ width: 1184, height: 736 })
  await page.getByRole('button', { name: /Create something/ }).click({ timeout: 6000 })
  const wizard = page.getByRole('dialog')
  await wizard.getByLabel('Resource name').fill('river-bakery')
  await wizard.getByRole('button', { name: /^Shop\b/ }).click()
  await wizard.getByRole('button', { name: 'Design in Studio' }).click()
  const situation = page.getByRole('combobox', { name: 'Situation', exact: true })
  const effects = page.locator('.play-report .effects')
  await situation.selectOption('exact')
  await button('Run test').click()
  await expect(effects).toContainText('$5 → $0', { timeout: 18000 })
  await expect(effects).toContainText('0 → 1')
  await effects.scrollIntoViewIfNeeded()
  const stages = page.locator('.play-report .stages')
  await expect(stages).toBeHidden()
  await captureStep(page, 'shop-success')
  await page.locator('.play-report summary').click()
  await expect(stages).toBeVisible()
  await expect(stages).toContainText('receipt · complete')
  await page.locator('.play-report summary').click()
  await button('Logic').click()
  await expect(
    page.locator('.activity-step.observed').filter({ hasText: 'Give the selected item' })
  ).toContainText('Recorded · done')
  await button('Developer').click()
  await page
    .getByRole('button', { name: /View source for Give the selected item · server · line \d+/i })
    .click()
  await expect(page.locator('.st-pre mark')).toContainText("trace(id,'grant'")
  await expect(page.locator('.st-file-select')).toHaveValue('preview:server/main.lua')
  await captureStep(page, 'shop-source')
  await button('Visual').click()
  await button('Guided').click()
  await page
    .locator('.st-parts')
    .getByRole('button', { name: /^Overview/ })
    .click()
  await situation.selectOption('full')
  await button('Run test').click()
  await expect(effects).toContainText('$5 → $5', { timeout: 18000 })
  await expect(page.locator('.play-report')).toContainText('could not carry')
  await effects.scrollIntoViewIfNeeded()
  await captureStep(page, 'shop-full')
  const save = async () => {
    await button('Review changes').click()
    const dlg = review(page)
    await expect(dlg).toContainText('Studio will save these changes together')
    await dlg.getByRole('button', { name: /^Save \d+ files?$/ }).click()
    await expect(dlg).toHaveCount(0)
  }
  const prefix = root + '/river-bakery/'
  await save()
  await expect(button('Undo save')).toBeVisible()
  const initial = (await disk(page)).files
  // The saved disk buffer and generated preview have the same name but can differ.
  await page.evaluate(() => {
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: {
        writeText: (text: string) => {
          sessionStorage.setItem('copiedCode', text)
          return Promise.resolve()
        },
      },
    })
  })
  const copyCode = async () => {
    await button('Copy this code').click()
    await expect(page.locator('.st-copy-note')).toHaveText('Copied')
    return page.evaluate(() => sessionStorage.getItem('copiedCode'))
  }
  await button('Code').click()
  const files = page.locator('.st-file-select')
  await expect(files).toHaveValue(prefix + 'config.lua')
  await expect(page.locator('.st-preview')).toHaveText('On disk')
  expect(await copyCode()).toBe(initial[prefix + 'config.lua'])
  await files.selectOption(prefix + 'fxmanifest.lua')
  await expect(page.locator('.st-code-body .cm-content')).toContainText('fx_version')
  expect(await copyCode()).toBe(initial[prefix + 'fxmanifest.lua'])
  await button('Visual').click()
  expect(initial[prefix + 'html/index.html']).toContain('aria-modal')
  expect(initial[prefix + 'config.lua']).toContain('Bread')
  const price = page.getByLabel('Total price ($)')
  await price.fill('3')
  await expect(page.locator('.res-status')).toContainText('Unsaved changes')
  await button('Code').click()
  await files.selectOption('preview:config.lua')
  await expect(page.locator('.st-preview')).toHaveText('Preview')
  const proposed = await copyCode()
  expect(proposed).not.toBe(initial[prefix + 'config.lua'])
  expect(proposed).toContain('Bread')
  await files.selectOption(prefix + 'config.lua')
  await expect(page.locator('.st-preview')).toHaveText('On disk')
  expect(await copyCode()).toBe(initial[prefix + 'config.lua'])
  await button('Visual').click()
  await expect(effects).toHaveCount(0)
  await expect(page.getByText('The design changed. Run the test again.')).toBeVisible()
  await page.getByRole('spinbutton', { name: 'X', exact: true }).fill('-326.25')
  await save()
  await expect.poll(async () => (await disk(page)).commits.length).toBe(2)
  await page.reload()
  await page.getByRole('combobox', { name: 'Current script', exact: true }).selectOption(prefix.slice(0, -1))
  await page.getByRole('button', { name: /Change a script/ }).click()
  await expect(price).toHaveValue('3')
  await expect(page.getByRole('spinbutton', { name: 'X', exact: true })).toHaveValue('-326.25')
  await expect(page.locator('.res-status')).toHaveText('Saved')
  await expect(page.locator('.res-status')).toHaveClass(/tone-ok/)
  await situation.selectOption('exact')
  await button('Run test').click()
  await expect(effects).toContainText('$3 → $0', { timeout: 18000 })
  await effects.scrollIntoViewIfNeeded()
  await captureStep(page, 'shop-reopen')
  await button('Undo save').click()
  await expect(price).toHaveValue('5')
  await expect(page.locator('.res-status')).toHaveText('Saved')
  expect((await disk(page)).files).toEqual(initial)
  await button('Run test').click()
  await expect(effects).toContainText('$5 → $0', { timeout: 18000 })
})
