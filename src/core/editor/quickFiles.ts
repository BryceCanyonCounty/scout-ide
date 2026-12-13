type Searchable={name:string,relPath:string,context:string}
const norm=(s:string)=>s.replace(/\\/g,'/').toLowerCase()

export function quickFiles<T extends Searchable>(files:T[],query:string,limit=60):T[]{
  const q=norm(query.trim())
  if(!q)return files.slice(0,limit)
  const terms=q.split(/\s+/)
  const matches:{file:T,score:number}[]=[]
  for(const file of files){
    const name=norm(file.name),path=norm(file.relPath)
    const hay=name+' '+path+' '+norm(file.context)
    if(!terms.every(t=>hay.includes(t)))continue
    // Preserve recency/search order within each tier. An exact filename should
    // beat a suffix even for "resource name.lua" and after many partial matches.
    const score=path===q?5:path.endsWith('/'+q)?4:terms.includes(name)?3:
      terms.some(t=>name.startsWith(t))?2:terms.some(t=>name.includes(t))?1:0
    matches.push({file,score})
  }
  return matches.sort((a,b)=>b.score-a.score).slice(0,limit).map(m=>m.file)
}
