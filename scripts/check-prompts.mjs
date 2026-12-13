import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createHash } from 'node:crypto'

// Set these paths to check the local copies without vendoring third-party Lua.
// The game native boundary stays in the verifier even with libraries installed.
function replacement(style) {
  const path =
    style === 'bcc'
      ? process.env.SCOUT_BCC_PROMPTS
      : style === 'kibook'
        ? process.env.SCOUT_KIBOOK_PROMPTS
        : null
  if (!path) return
  const code = readFileSync(path, 'utf8')
  console.log('Checking installed', style, createHash('sha256').update(code).digest('hex'))
  return [
    {
      path: 'mock-natives.lua',
      code: `
function GetRandomIntInRange() return 100 end
function CheckVar(value,fallback) if value==nil then return fallback else return value end end
for _,key in ipairs({'RegisterBegin','RegisterEnd','SetControlAction','SetText','SetGroup','SetActiveGroupThisFrame',
    'SetEnabled','SetVisible','SetStandardMode','SetHoldMode','HasHoldModeCompleted','HasStandardModeCompleted','Delete'}) do
    _G['Prompt'..key]=_G['UiPrompt'..key]
end
local base=Citizen.InvokeNative
Citizen.InvokeNative=function(hash,...)
  if hash==0x94073D5CA3F16B7B then return UiPromptSetHoldMode(...) end
  if hash==0x00EDE88D4D13CF59 then return UiPromptDelete(...) end
  if hash==0xC5F428EE08FA7F2C then return end
  return base(hash,...)
end
exports['bcc-utils']={initiate=function()return {Prompts=PromptsAPI} end}
`,
    },
    { path: style + '.lua', code },
  ]
}

export async function checkPrompts(vite, api, run) {
  const { promptTrials, checkPrompt } = await vite.ssrLoadModule('/src/core/studio/promptTrials.ts')
  for (const style of ['native', 'bcc', 'kibook']) {
    const library = replacement(style)
    if (style==='bcc') {
      const {createFlowNode,compileFlowGraph}=await vite.ssrLoadModule('/src/components/flow/flowModel.ts')
      const trigger=createFlowNode('trigger_prompt')
      const action=createFlowNode('act_notify')
      trigger.config.holdMs='1350'
      const graph=compileFlowGraph([trigger,action],[{id:'p',from:trigger.id,to:action.id}],'standalone','oxmysql','errands')
      assert.deepEqual(graph.issues,[])
      assert.ok(graph.clientLua.includes('holdtime = 1350'))
      for(const completed of ['tap','hold']){
        const result=await run('errands',{
          side:'client',
          coords:trigger.config.coords.split(',').map(Number), control:Number(trigger.config.controlHash),
          completed, dispatch_local:true,
          scripts:[
            ...(library??[]),
            {path:'flow.lua',code:graph.clientLua},
            {path:'stop.lua',code:"TriggerEvent('onResourceStop','unrelated') TriggerEvent('onResourceStop',GetCurrentResourceName()) TriggerEvent('onResourceStop',GetCurrentResourceName())"},
          ],
          actions:[{kind:'startup',expect:[
            {kind:'server',name:trigger.config.serverEvent,count:completed==='hold'?1:0},
            {kind:'call',name:'UiPromptDelete',count:1},
          ]}],
        })
        assert.ok(result.ok,[style,completed,result.error].join(' · '))
        assert.deepEqual(result.evidence.checks.filter(c=>!c.passed),[])
      }
    }
    for (const mode of ['hold', 'tap']) {
      for (const recipe of ['delivery', 'shop']) {
        api.startActivity('errands', recipe, 'standalone')
        api.promptStyle.value = style
        api.addPromptRow()
        api.addPromptRow()
        const [p, other] = api.customPrompts.value
        p.mode = mode
        other.mode = mode
        other.action = 'event'
        other.event = 'errands:other'
        const files = api.assembledFiles.value
        const input = api.activityInput.value
        assert.deepEqual(files.errors, [])
        assert.equal(p.action, recipe === 'delivery' ? 'job' : 'menu')
        if (style === 'bcc') assert.ok(files.fxmanifest.includes("'bcc-utils'"))
        if (style === 'kibook')
          assert.ok(
            files.fxmanifest.indexOf("'@uiprompt/uiprompt.lua'") >= 0 &&
              files.fxmanifest.indexOf("'@uiprompt/uiprompt.lua'") <
                files.fxmanifest.indexOf("'client/main.lua'")
          )
        for (const key of [p, other]) {
          const trials = promptTrials(key, input.points, files, style, input.design)
          for (const { task } of trials) {
            task.actions[0].expect.push(
              key === p
                ? { kind: 'local', name: other.event, count: 0 }
                : recipe === 'delivery'
                  ? { kind: 'server', name: 'errands:order', count: 0 }
                  : { kind: 'call', name: 'SetNuiFocus', count: 0 }
            )
          }
          const verify = async () => {
            try {
              assert.equal((await checkPrompt(trials, files.res, run)).length, 4)
            } catch (e) {
              throw new Error([style, mode, recipe, key.action, e.message].join(' · '))
            }
          }
          await verify()
          if (library) {
            for (const { task } of trials)
              task.scripts = task.scripts.flatMap((s) => (s.path === 'prompt-fixture.lua' ? library : [s]))
            await verify()
          }
        }
      }
      // The generated group runs on a scheduled thread. Simulate releasing a
      // hold early, a complete press, repeat frames, exit and a fresh entry.
      const p = api.customPrompts.value[0]
      p.action = 'event'
      p.event = 'door:read'
      const at = api.activityInput.value.points.find((point) => point.id === p.locationId)
      const steps = promptTrials(
        p,
        api.activityInput.value.points,
        api.assembledFiles.value,
        style,
        api.interaction.value
      )
      for (const real of library ? [false, true] : [false]) {
        const scripts = [
          {
            path: 'ticks.lua',
            code: `
local threads={}
function CreateThread(cb) threads[#threads+1]=coroutine.wrap(cb) end
Wait=coroutine.yield
local hold,tap=UiPromptHasHoldModeCompleted,UiPromptHasStandardModeCompleted
local moved,finished=false,false
function UiPromptHasHoldModeCompleted(h) return finished and hold(h) end
function UiPromptHasStandardModeCompleted(h) return finished and tap(h) end
function GetEntityCoords() return vector3(${at.x}+(moved and 100 or 0),${at.y},${at.z}) end
local deleted={}
local clear=UiPromptDelete
function UiPromptDelete(h)
    assert(not deleted[h],'prompt deleted twice')
    deleted[h]=true
    clear(h)
end
local total=0
AddEventHandler('door:read',function() total=total+1 end)
local function tick(outside,down,expected)
    moved,finished=outside,down
    for _,thread in ipairs(threads) do thread() end
    assert(total==expected,'expected '..expected..' calls, got '..total)
end
function CheckLifecycle()
    tick(false,false,0)
    tick(true,true,0)
    tick(false,false,0)
    tick(false,true,1)
    tick(false,true,1)
    tick(true,false,1)
    tick(false,false,1)
    tick(false,true,2)
    TriggerEvent('onResourceStop','unrelated')
    assert(next(deleted)==nil)
    TriggerEvent('onResourceStop',GetCurrentResourceName())
    for _,thread in ipairs(threads) do thread() end
end
`,
          },
          ...(real ? library : steps[0].task.scripts.filter((s) => s.path === 'prompt-fixture.lua')),
          { path: 'extras.lua', code: api.generatedPromptLua.value },
          { path: 'stop.lua', code: 'CheckLifecycle()' },
        ]
        const result = await run('errands', {
          side: 'client',
          control: Number(p.controlHash),
          completed: mode,
          dispatch_local: true,
          scripts,
          actions: [
            {
              kind: 'startup',
              expect: [
                { kind: 'local', name: p.event, count: 2 },
                { kind: 'call', name: 'UiPromptDelete', count: 2 },
              ],
            },
          ],
        })
        assert.ok(result.ok, [style, mode, real, result.error].join(' · '))
        assert.deepEqual(
          result.evidence.checks.filter((c) => !c.passed),
          []
        )
      }
    }
  }
  api.resetStudioParts()
}
