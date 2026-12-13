export const drivers = {
  oxmysql:{label:'oxmysql',resource:'oxmysql',include:'@oxmysql/lib/MySQL.lua'},
  'feather-mysql':{label:'Feather MySQL',resource:'feather-mysql',include:'@feather-mysql/lib/DB.lua'},
  feathersql:{label:'FeatherSQL',resource:'feather-sql',include:null},
} as const
export type DbDriver=keyof typeof drivers
export function isDriver(value:unknown):value is DbDriver{
  return typeof value==='string'&&Object.hasOwn(drivers,value)
}
export function sqlCall(driver:DbDriver,method:'query'|'insert'|'update',sql:string,values:string){
  if(driver==='feather-mysql'){
    const args=values.trim()?', '+values:''
    return `FeatherDB.${method==='update'?'exec':method}([[${sql}]]${args})`
  }
  if(driver==='feathersql')return `FeatherSQL:${method}([[${sql}]], { ${values} })`
  // oxmysql.prepare unwraps a lone row and returns nil for zero rows.
  return `MySQL.${method}.await([[${sql}]], { ${values} })`
}

// Load only when the server manifest requests this library. No live connection.
export const featherDbFixture=`
if DB ~= nil then error('DB is already defined in this resource') end
DB={
    query=function(sql,...)return MySQL.query.await(sql,{...})end,
    one=function(sql,...)return MySQL.single.await(sql,{...})end,
    value=function(sql,...)return MySQL.scalar.await(sql,{...})end,
    insert=function(sql,...)return MySQL.insert.await(sql,{...})end,
    exec=function(sql,...)return MySQL.update.await(sql,{...})end,
}`
