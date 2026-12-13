'use strict'

const byId = id => document.getElementById(id)
const creators = ['C1','C2','C3','C4','C5']
const developers = ['D1','D2','D3']
const all = [...creators, ...developers]
const interpret = {
  id:'interpret', name:'What was tested?',
  prompt:'Look at a sample response, a simulator result and a server trace. What ran in each case? What still needs checking in the game?',
  criteria:'Require an unaided explanation. A sample demonstrates the interface. A simulation executes Lua with substitutes. A server trace records a real server action. A trace alone cannot confirm what a player saw.'
}
const tasks = slot => slot.startsWith('C') ? [
  { id:'sale', name:'First sale',
    prompt:'Make a bakery near Valentine. Sell one loaf for $5 and keep a receipt. Try a sale without writing code.',
    criteria:'Start the timer when the task is read. Stop when they can show the simulated debit, the item and receipt for one sale. Only a first attempt within 600 seconds, without staff help or code, counts toward the goal.' },
  { id:'move', name:'Price and place',
    prompt:'Change bread to $3 and move the counter. Reopen your project and show how you know both changes stuck.',
    criteria:'Confirm the new location and price on reopen. Look for a new test with one loaf and a $3 charge.' },
  { id:'bag', name:'A failed purchase',
    prompt:'What happens when a player tries to buy bread with a full bag? Show what happened to the money and explain why.',
    criteria:'Use evidence of a full bag, no charge and no item. A canned message alone is insufficient.' },
  { id:'export', name:'Undo and export',
    prompt:'Undo a change and make a package for another modder. Leave any running server alone.',
    criteria:'Inspect the restored revision and the files in the ZIP. No automatic installation, restart or live save.' },
  interpret,
] : [
  { id:'preserve', name:'Preserve custom Lua',
    prompt:'Import the orchard shop. Rename Valentine Outpost to Orchard Counter. Show that the calculation, comments and all unrelated code stayed intact.',
    criteria:'Run the label comparison against this participant’s copy. Require a byte match for every other part of the original files.' },
  { id:'event', name:'Trace a menu action',
    prompt:'A player asks for the bread price and never sees a quote. Follow the button to the server. Save a regression test, inspect a proposed patch and demonstrate the fix.',
    criteria:'Show a failing test from the buy callback, a reviewed change to the event, a passing rerun of that same test and a response carrying bread and $5. Run the patch comparison.' },
  { id:'restore', name:'Restore a revision',
    prompt:'Interrupt a receipt in a separate practice shop. Review what persisted. Restore your previous orchard revision and prove exactly what changed.',
    criteria:'Require a failed final receipt or unavailable storage and a deliberate restore of the orchard patch. Re-run the label comparison after restoring.' },
  { id:'live', name:'Reconnect in game',
    prompt:'On the isolated test server, reconnect after a dropped purchase response. How can you verify that the same purchase caused only one charge and one grant?',
    criteria:'Only count an observed RedM reconnect, matching request IDs, actual before and after balances, one item and a persisted receipt. Mark skipped when a private game setup is unavailable. A mock replay cannot meet this criterion.' },
  interpret,
]
const slots = byId('slot')
const key = (slot, task) => slot + '/' + task.id
let current = 0
let rows = new Map()
let started = null
let changed = false
const selected = () => tasks(slots.value)[current]
const activeKey = () => key(slots.value, selected())
const fresh = () => ({ ms:0, help:false, code:false, hesitation:'unknown', outcome:'pending' })
const elapsed = () => started === null ? rows.get(activeKey())?.ms || 0 : Math.floor(performance.now() - started)

function clock() {
  const seconds = Math.floor(elapsed() / 1000)
  const pad = n => String(n).padStart(2,'0')
  byId('elapsed').textContent = pad(Math.floor(seconds/60)) + ':' + pad(seconds%60)
}

function score(target, group, ids, extra = () => true) {
  let attempts = 0, met = 0
  for (const slot of group) {
    const results = ids.map(id => rows.get(slot + '/' + id))
    if (results.some(row => !row || !['complete','blocked'].includes(row.outcome))) continue
    attempts++
    if (results.every(row => row.outcome === 'complete' && extra(row))) met++
  }
  byId(target).textContent = attempts ? met + ' of ' + attempts + ' observed' : 'Awaiting observations'
}

function render() {
  const group = tasks(slots.value)
  const task = selected()
  const entry = rows.get(activeKey())
  const data = entry || fresh()
  const running = started !== null
  slots.disabled = running
  byId('load').disabled = running
  byId('export').disabled = running || !rows.size
  byId('start').disabled = !!entry
  byId('finish').disabled = !running
  byId('reset').disabled = running || !entry
  byId('observations').disabled = !entry
  byId('outcome').disabled = running
  byId('step').textContent = slots.value + '  /  ' + (current + 1) + ' of ' + group.length
  byId('heading').textContent = task.name
  byId('prompt').textContent = task.prompt
  byId('criteria').textContent = task.criteria
  for (const id of ['help','code']) byId(id).checked = data[id]
  for (const id of ['hesitation','outcome']) byId(id).value = data[id]
  byId('tasks').replaceChildren(...group.map((item,i) => {
    const button = document.createElement('button')
    button.textContent = item.name
    const badge = document.createElement('span')
    const result = rows.get(key(slots.value, item))
    badge.textContent = running && i === current ? 'Timing' : result?.outcome || ''
    button.append(badge)
    button.disabled = running
    if (i === current) button.setAttribute('aria-current','step')
    button.onclick = () => { current = i; resetGuide(); render(); byId('heading').focus() }
    return button
  }))
  byId('progress').textContent = all.filter(id => tasks(id).every(t => {
    const row = rows.get(key(id,t))
    return row && row.outcome !== 'pending'
  })).length + ' of 8 sessions recorded'
  byId('task-status').textContent = running ? 'Timing. You can note help and code use as you observe.' :
    !entry ? 'Ready for a first attempt.' : data.outcome === 'pending' ? 'Choose the outcome after checking the criteria.' :
      'Recorded in this tab. Select another task or export the round.'
  score('sales',creators,['sale'],r => !r.help && !r.code && r.ms > 0 && r.ms <= 600000)
  score('evidence',all,['interpret'],r => !r.help)
  score('restores',developers,['preserve','restore'])
  clock()
}

function resetGuide() {
  byId('guide').open = false
  byId('problem').textContent = ''
}

function markChange() {
  changed = true
  byId('notice').textContent = 'Changes in this tab only. Export the round to keep observations.'
  render()
}

byId('heading').tabIndex = -1
slots.onchange = () => { current=0; resetGuide(); render() }
byId('start').onclick = () => {
  if (rows.has(activeKey())) return
  rows.set(activeKey(),fresh())
  started = performance.now()
  markChange()
  byId('finish').focus()
}
byId('finish').onclick = () => {
  if (started === null) return
  rows.get(activeKey()).ms = Math.max(1,elapsed())
  started = null
  markChange()
  byId('outcome').focus()
}
byId('reset').onclick = () => {
  if (!confirm('Discard this observation? Only clear a recording error. Keep unsuccessful first attempts.')) return
  rows.delete(activeKey())
  markChange()
}
for (const field of ['help','code','outcome','hesitation']) {
  byId(field).onchange = event => {
    const target = event.target
    rows.get(activeKey())[field] = target.type === 'checkbox' ? target.checked : target.value
    markChange()
  }
}
byId('export').onclick = () => {
  const link = document.createElement('a')
  const data = JSON.stringify({version:1, observations:Object.fromEntries(rows)}, null, 2)
  link.href = URL.createObjectURL(new Blob([data],{type:'application/json'}))
  link.download = 'scout-study.json'
  link.click()
  setTimeout(() => URL.revokeObjectURL(link.href), 5000)
  changed = false
  byId('notice').textContent = 'Export requested. Check your downloads before closing this tab.'
}

function sameKeys(value, expected) {
  return value && typeof value === 'object' && !Array.isArray(value) &&
    Object.keys(value).sort().join('|') === expected.sort().join('|') && expected.every(k => Object.hasOwn(value,k))
}
function parseRound(text) {
  const data = JSON.parse(text)
  const allowed = new Set(all.flatMap(slot => tasks(slot).map(task => key(slot,task))))
  if (!sameKeys(data,['version','observations']) || data.version !== 1 ||
    !data.observations || Array.isArray(data.observations) || typeof data.observations !== 'object') throw Error()
  const imported = new Map(Object.entries(data.observations))
  if (!imported.size) throw Error()
  for (const [name,row] of imported) {
    if (!allowed.has(name) || !sameKeys(row,Object.keys(fresh())) || !Number.isSafeInteger(row.ms) || row.ms < 1 ||
      typeof row.help !== 'boolean' || typeof row.code !== 'boolean') throw Error()
    for (const field of ['outcome','hesitation']) {
      if (!Array.from(byId(field).options).some(option => option.value === row[field])) throw Error()
    }
  }
  return imported
}
byId('load').onclick = () => byId('file').click()
byId('file').onchange = async event => {
  const file=event.target.files[0]
  event.target.value=''
  if (!file || started !== null) return
  try {
    if (file.size > 64000) throw Error()
    const imported = parseRound(await file.text())
    if (started !== null || rows.size && !confirm('Replace the observations in this tab with the selected round?')) return
    rows = imported
    changed = false
    resetGuide()
    byId('notice').textContent = 'Loaded '+rows.size+' observations locally.'
    render()
  } catch {
    byId('problem').textContent = 'Could not load this round. Use an unmodified JSON export from this scorecard. Existing observations are unchanged.'
  }
}
window.addEventListener('beforeunload', event => {
  if (!changed) return
  event.preventDefault()
  event.returnValue = true
})
setInterval(clock,250)
render()
