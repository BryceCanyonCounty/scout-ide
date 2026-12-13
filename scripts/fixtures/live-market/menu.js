/* global window, fetch, GetParentResourceName, document, setTimeout, KeyboardEvent */
// This script is appended only to the test fixture, after the generated menu.
;(()=>{
  let method,opening
  const report=(data)=>fetch('https://'+GetParentResourceName()+'/fixtureObserved',{
    method:'POST',body:JSON.stringify(data),headers:{'Content-Type':'application/json'}
  })
  window.addEventListener('message',event=>{
    const data=event.data
    if(data?.action==='fixture'){method=data.method;return}
    if(data?.action==='open')opening=data
    if(data?.action==='stock'&&method==='buy'&&opening){
      const el=document.querySelector('#list button')
      const matches=!!el&&el.dataset.product===opening.products[0].id&&el.textContent.includes('2 left')&&el.textContent.includes('Bread')&&el.textContent.includes('$5.00')
        && document.activeElement===el
      opening=null
      report({stage:'button',matches})
      if(matches)setTimeout(()=>{el.click();el.click()},1100)
    }
    if(data?.action==='result'&&method==='buy'){
      const result=data.result
      const content=document.getElementById('status').textContent
      const matches=!!result?.ok && content.includes('Bread') && content.includes('$5.00') && content.includes('$45.00')
        && content.includes(result.requestId) && result.remaining===1 && result.receiptPending===true
        && document.querySelector('#list button')?.textContent.includes('1 left')
      report({stage:'result',matches,code:result.code,id:result.requestId})
      method=null
      document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))
    }
  })
})()
