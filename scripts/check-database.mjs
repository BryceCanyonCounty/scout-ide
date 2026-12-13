import assert from 'node:assert/strict'
import { createServer } from 'vite'
import { withDatabase } from './disposable-database.mjs'

const vite = await createServer({
  server: { middlewareMode: true, watch: null, hmr: false, ws:false },
  optimizeDeps: { noDiscovery: true, include: [] },
})
try {
  const { createRecipe } = await vite.ssrLoadModule('/src/core/studio/interaction.ts')
  const { compileInteraction } = await vite.ssrLoadModule('/src/core/studio/compiler.ts')
  const { installSql, schemaPlan } = await vite.ssrLoadModule('/src/core/studio/database.ts')
  await withDatabase(async ({ query }) => {
    console.log('Disposable database', query('SELECT VERSION()'))
    const { design, prompt, points } = createRecipe()
    design.receipt = 'sql'
    const sample = compileInteraction({
      design,
      prompts: [prompt],
      points,
      resource: 'bakery',
      framework: 'standalone',
      driver: 'oxmysql',
    })
    const table = sample.tableName
    assert.deepEqual(sample.errors, [])
    query(sample.sql)
    query(sample.sql)
    const statement = (op) => {
      const match = sample.serverLua.split('\n').find((l) => l.includes("stmt = '" + op))
      assert.ok(match)
      return match.split("stmt = '")[1].replace("' .. C.tableName .. '", table).slice(0, -1)
    }
    const insert = statement('INSERT')
    const update = statement('UPDATE')
    const execute = (stmt, values) =>
      "PREPARE action FROM '" + stmt + "'; EXECUTE action USING " + values + '; DEALLOCATE PREPARE action;'
    const order = execute(insert, "'a1','player','id','bread',2,5,'pending',7")
    query(order)
    assert.throws(() => query(order), /1062|Duplicate entry/)
    assert.equal(query('SELECT count(*) FROM ' + table), '1')
    assert.equal(query('SELECT item,quantity,amount,balance,state FROM ' + table), 'bread\t2\t5\t7.00\tpending')
    query(execute(update, "'complete',2,'a1','wrong-owner'"))
    assert.equal(query('SELECT state FROM ' + table), 'pending')
    const finish = execute(update, "'complete',2,'a1','player'")
    query('RENAME TABLE ' + table + ' TO unavailable;')
    assert.throws(() => query(finish), /1146|doesn't exist/)
    query('RENAME TABLE unavailable TO ' + table + ';')
    query(finish)
    query(finish)
    assert.equal(query('SELECT purchase_id,customer,state,balance FROM ' + table), 'a1\tplayer\tcomplete\t2.00')
    console.log(
      'Parameter order, duplicate ID, owner scope, failed update, repeated recovery and final balance passed.'
    )
    const ship = [
      {
        name: 'entries',
        columns: [
          { name: 'parent_id', type: 'INT', references: { table: 'parents', column: 'id' }, index: 'normal' },
        ],
      },
      { name: 'parents', columns: [{ name: 'id', type: 'INT', autoInc: true, primary: true, notNull: true }] },
    ]
    query(installSql(ship))
    query('INSERT INTO parents () VALUES (); INSERT INTO entries VALUES (1);')
    assert.throws(() => query('INSERT INTO entries VALUES (12);'), /1452|foreign key/)
    const old = installSql(ship)
    ship[0].columns.push({ name: 'memo', type: 'VARCHAR(64)', defaultVal: "'none'" })
    const plan = schemaPlan(ship, old)
    assert.equal(plan.changes.length, 1)
    query(plan.changes.join('\n'))
    assert.equal(query('SELECT memo FROM entries'), 'none')
    const rename = schemaPlan(ship, '').rollback
    query(rename.join('\n'))
    assert.equal(query('SELECT parent_id FROM entries_archive'), '1')
    console.log('Foreign keys, indexes, additive migration, archive rollback and preserved data passed.')
  })
} finally {
  await vite.close()
}
