import {parse,type Expression} from 'luaparse'
import {maskLuaHashes} from './cfxLua'
import {revision} from './literals'
import {scriptMatcher} from './simulation'

export type StudioDependencies={
  clientLibrary?:string
  serverLibrary?:string
  dependencies:string[]
  page:boolean
}
type Directive={kind:string; path:string; at:number}
const managedStart='-- Scout IDE Resource Studio · '
const managedEnd='-- End Scout IDE Resource Studio'
const normalize=(s:string)=>s.replaceAll('\\','/').replace(/^\.\//,'')

function directives(text:string){
  const result:Directive[]=[]
  const bom=text.startsWith('\ufeff')?1:0
  let tree
  try{tree=parse(maskLuaHashes(text.slice(bom)),{luaVersion:'5.3',ranges:true,comments:true})}
  catch{throw Error('Scout could not read this manifest. Check its Lua in Code before linking Studio files.')}
  for(const statement of tree.body){
    if(statement.type!=='CallStatement'||!statement.range)continue
    const e=statement.expression
    if(e.base.type!=='Identifier'||!/^(?:(?:server|client|shared)_scripts?|ui_page|files?|dependency|dependencies)$/.test(e.base.name))continue
    const kind=e.base.name==='dependencies'?'dependency':e.base.name.replace(/s$/,'')
    const at=statement.range[0]+bom
    function add(arg:Expression){
      if(arg.type==='TableConstructorExpression'){
        for(const row of arg.fields)if(row.type==='TableValue')add(row.value)
      }else if(arg.type==='StringLiteral'){
        const raw=arg.raw
        const brackets=raw.match(/^\[(=*)\[/)?.[0].length
        const quotes=brackets||1
        result.push({kind,path:normalize(raw.slice(quotes,-quotes)),at})
      }else if(kind==='ui_page')result.push({kind,path:'',at})
    }
    if(e.type==='StringCallExpression')add(e.argument)
    else if(e.type==='TableCallExpression')add(e.arguments)
    else for(const arg of e.arguments)add(arg)
  }
  return {entries:result,comments:tree.comments??[],bom}
}

// Replace only a previous, intact block of Scout's own directives. A user's
// similarly spelled Lua string, comment or manual directive stays untouched.
function withoutManaged(text:string){
  if(!text.includes(managedStart))return text
  const {comments,bom}=directives(text)
  const markers=comments.filter(c=>c.raw.startsWith(managedStart))
  if(!markers.length)return text
  const first=markers[0],at=first.range?.[0]
  const end=comments.find(c=>c.raw===managedEnd && (c.range?.[0]??0)>(at??0))
  const fail=()=>Error('The Studio section of fxmanifest.lua changed in Code. Keep any custom lines outside its two marker comments and review the section before saving.')
  if(markers.length!==1||!first.range||!end?.range)throw fail()
  const contents=text.slice(bom+first.range[1],bom+end.range[0]).replace(/\r\n/g,'\n')
  if(!contents.startsWith('\n')||revision(contents)!==first.raw.slice(managedStart.length).trim())throw fail()
  const after=text.slice(bom+end.range[1])
  if(after&&!/^\r?\n/.test(after))throw fail()
  return text.slice(0,bom+first.range[0])+after.replace(/^\r?\n/,'')
}

const generated=['scout/config.lua','scout/client.lua','scout/server.lua']
export function patchManifest(original:string,options:StudioDependencies,protectPage=true){
  const text=withoutManaged(original)
  const {entries,bom}=directives(text)
  const page=entries.filter(e=>e.kind==='ui_page')
  if(protectPage&&options.page&&page.some(p=>p.path!=='scout/index.html'))
    throw Error('This script already has a menu. Use its current page in Code or start a new resource. No files were changed.')
  for(const e of entries){
    if(!e.kind.endsWith('_script')||e.path.startsWith('@'))continue
    if(/[*?]/.test(e.path)&&generated.some(p=>scriptMatcher(e.path).test(p)))
      throw Error('The script pattern '+e.path+' also loads Studio files. Narrow the pattern so each file runs once on the right side.')
    const i=generated.indexOf(e.path)
    if(i>=0&&e.kind!==['shared_script','client_script','server_script'][i])
      throw Error(e.path+' is on the wrong side. Check its directive in fxmanifest.lua.')
  }
  const lines:string[]=[]
  const has=(kind:string,path:string)=>entries.some(e=>e.kind===kind&&e.path===path)
  for(const dep of new Set(options.dependencies)){
    if(!/^[\w.-]+$/.test(dep))throw Error('Check the name of the required resource.')
    if(!has('dependency',dep))lines.push("dependency '"+dep+"'")
  }
  let offset=text.length
  const script=(kind:string,name:string,before?:string)=>{
    const declared=entries.filter(e=>e.kind===kind&&e.path===name)
    if(declared.length>1)throw Error(name+' loads more than once. Keep one directive in fxmanifest.lua.')
    const target=before&&entries.find(e=>e.path===before&&e.kind===kind)
    if(target&&declared[0]&&declared[0].at>=target.at)
      throw Error('Load '+name+' before '+before+' in fxmanifest.lua.')
    if(declared.length)return
    if(target)offset=Math.min(offset,target.at)
    lines.push(kind+" '"+name+"'")
  }
  script('shared_script',generated[0])
  if(options.clientLibrary)script('client_script',options.clientLibrary,generated[1])
  script('client_script',generated[1])
  if(options.serverLibrary)script('server_script',options.serverLibrary,generated[2])
  script('server_script',generated[2])
  if(options.page&&!page.length)lines.push("ui_page 'scout/index.html'")
  if(options.page&&(!page.length||page.some(p=>p.path==='scout/index.html'))&&!has('file','scout/index.html'))
    lines.push("files { 'scout/index.html' }")
  if(!lines.length)return text===original?null:text
  const eol=text.includes('\r\n')?'\r\n':'\n'
  const payload='\n'+lines.join('\n')+'\n'
  const block=(managedStart+revision(payload)+payload+managedEnd+'\n').replaceAll('\n',eol)
  if(offset!==text.length){
    const line=Math.max(bom,text.lastIndexOf('\n',offset-1)+1)
    if(!text.slice(line,offset).trim())offset=line
  }
  const prefix=text.slice(0,offset)
  const patched=prefix+(prefix.length>bom&&!prefix.endsWith('\n')?eol:'')+block+text.slice(offset)
  return patched===original?null:patched
}
