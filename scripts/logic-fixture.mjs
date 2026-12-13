import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'

export async function accountFixture(vite){
  const {createFlowNode,compileFlowGraph}=await vite.ssrLoadModule('/src/components/flow/flowModel.ts')
  const nodes=['trigger_netevent','fw_item','act_notify'].map((kind,i)=>{
    const node=createFlowNode(kind)
    node.id=['source','grant','notice'][i]
    if(kind==='fw_item')node.config.item='bread'
    return node
  })
  const edges=[{id:'a',from:'source',to:'grant'},{id:'b',from:'grant',to:'notice'}]
  const graph=compileFlowGraph(nodes,edges,'vorp','oxmysql','test_logic')
  assert.deepEqual(graph.issues,[])
  assert.equal(graph.policies.length,1)
  return readFileSync(new URL('./fixtures/live-market/account-check.lua',import.meta.url),'utf8')
    .replace('-- GENERATED_ACCOUNT',()=>graph.serverLua).replace('-- POLICY_NAME',()=>graph.policies[0])
}


export async function logicFixture(vite,driver,db,lua) {
  const {createFlowNode,compileFlowGraph,compileSqlSchema,compileServerDbLua}=await vite.ssrLoadModule('/src/components/flow/flowModel.ts')
  const table='scout_sample'
  const tables=[{name:table,id:table,columns:[
    {name:'id',id:'id',type:'INT',autoInc:true,primary:true,notNull:true},
    {name:'char_id',id:'cid',type:'VARCHAR(64)',notNull:true},
    {name:'status',id:'status',type:'VARCHAR(64)',notNull:true},
  ]}]
  const nodes=['trigger_command','db_select','if_rows','db_insert','db_update'].map((kind,i)=>{
    const n=createFlowNode(kind)
    n.id=['trigger','read','branch','newrow','existing'][i]
    if(kind.startsWith('db_'))Object.assign(n.config,{table,whereCol:'char_id',columns:'char_id,status',setCol:'status',setVal:'processed'})
    return n
  })
  const edges=[[0,1],[1,2],[2,3,'empty'],[2,4,'rows']].map(([a,b,branch],i)=>({id:'e'+i,from:nodes[a].id,to:nodes[b].id,branch}))
  const graph=compileFlowGraph(nodes,edges,'standalone',driver,'test_logic')
  assert.deepEqual(graph.issues,[])
  const schema=compileSqlSchema(tables)
  db.query(schema)
  const account=await accountFixture(vite)
  return lua.replace('-- ACCOUNT_CHECK',()=>account).replace('-- GENERATED_REPO',()=>compileServerDbLua(tables,driver)).replace('-- GENERATED_LOGIC',()=>graph.serverLua)
}
