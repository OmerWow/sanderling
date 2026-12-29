// Runs a real Chromium with the test extension and has it store one of everything.
const { chromium } = require('playwright'); const fs=require('fs');
const [,, ext, profile, id, flags='']=process.argv;
(async()=>{
 const ctx=await chromium.launchPersistentContext(profile,{channel:'chromium',headless:true,ignoreDefaultArgs:['--disable-extensions'],args:[`--load-extension=${ext}`,...(flags?[flags]:[])]});
 const page=await ctx.newPage(); await page.goto(`chrome-extension://${id}/page.html`);
 const out=await page.evaluate(async(big)=>{
  await chrome.storage.local.set({token:'secret ü 😀',list:[1,2.5,null,{a:true}],big:'x'.repeat(200000)});
  await chrome.storage.local.set({gone:1}); await chrome.storage.local.remove('gone');
  await chrome.storage.sync.set({theme:'dark',n:7});
  await chrome.declarativeNetRequest.updateDynamicRules({addRules:[{id:7,action:{type:'block'},condition:{urlFilter:'/dynamic'}}]});
  await chrome.declarativeNetRequest.updateEnabledRulesets({disableRulesetIds:['first'],enableRulesetIds:['second']});
  await chrome.declarativeNetRequest.updateStaticRules({rulesetId:'second',disableRuleIds:[2]});
  localStorage.setItem('latin','é plain'); localStorage.setItem('wide 漢','字 😀'); localStorage.setItem('gone','1'); localStorage.removeItem('gone');
  const open=(n,v,up)=>new Promise((r,j)=>{const q=indexedDB.open(n,v);q.onupgradeneeded=()=>up(q.result,q.transaction);q.onsuccess=()=>r(q.result);q.onerror=()=>j(q.error)});
  const db=await open('main ü',3,(d)=>{
    const a=d.createObjectStore('inline',{keyPath:'id',autoIncrement:true}); a.createIndex('by name','name',{unique:true}); a.createIndex('tags','tags',{multiEntry:true}); a.createIndex('pair',['id','name']);
    d.createObjectStore('outline'); d.createObjectStore('counted',{autoIncrement:true}); d.createObjectStore('empty',{keyPath:['a','b.c']});});
  const aes=await crypto.subtle.generateKey({name:'AES-GCM',length:256},false,['encrypt','decrypt']);
  const hmac=await crypto.subtle.generateKey({name:'HMAC',hash:'SHA-256'},false,['sign','verify']);
  const ec=await crypto.subtle.generateKey({name:'ECDSA',namedCurve:'P-256'},false,['sign','verify']);
  const iv=new Uint8Array(12); const sealed=await crypto.subtle.encrypt({name:'AES-GCM',iv},aes,new TextEncoder().encode('opened'));
  const t=db.transaction(['inline','outline','counted'],'readwrite'); const o=t.objectStore('outline');
  for(let i=0;i<300;i++) t.objectStore('inline').add({name:'n'+i,tags:['t'+i%3,'all'],text:'word '.repeat(i)});
  const cyc={name:'loop'}; cyc.self=cyc; cyc.list=[cyc,,undefined,3]; cyc.list.extra='e';
  const buf=new Uint8Array([1,2,3,4,5,6,7,8]).buffer;
  const vals={undef:undefined,nul:null,t:true,f:false,i:-5,u:4000000000,d:1.25,neg0:-0,nan:NaN,inf:-Infinity,big:-123456789012345678901234567890n,zero:0n,
    s:'plain é',w:'漢字 😀',date:new Date(86400000),bo:new Boolean(false),no:new Number(4),so:new String('obj'),re:/a+\/b/gi,map:new Map([[1,{a:1}],['k',new Set([1,'2'])]]),
    cyc,buf,u8:new Uint8Array(buf,2,3),f64:new Float64Array([1.5,2]),dv:new DataView(buf,1,4),bi:new BigInt64Array([-3n]),err:new RangeError('bad'),sparse:(()=>{const a=[];a[500]=1;return a})(),
    huge:'z'.repeat(300000)+Math.random(), noise:Array.from(crypto.getRandomValues(new Uint8Array(60000))).concat(Array.from(crypto.getRandomValues(new Uint8Array(60000)))),
    blob:{b:new Blob(['blob text'],{type:'text/plain'}),f:new File(['file text'],'a ü.txt',{type:'text/x',lastModified:1234567890000})},
    bigblob:new Blob([new Uint8Array(big).fill(7)]), empty:'', emptyobj:{}, emptyarr:[], aes,hmac,ec,sealed};
  for(const [k,v] of Object.entries(vals)) o.put(v,k);
  o.put('num',-1.5);o.put('date key',new Date(5));o.put('arr key',[1,'a',[new Date(7),new Uint8Array([0,255,8])]]);o.put('bin key',new Uint8Array([9,0,1,2,3,4,5,6,7,8]).buffer);o.put('inf',Infinity);o.put('empty string key','');
  const c=t.objectStore('counted'); for(let i=0;i<5;i++) c.add('c'+i); c.delete(5);c.delete(4);
  await new Promise((r,j)=>{t.oncomplete=r;t.onabort=()=>j(t.error)}); db.close();
  (await open('second',1,(d)=>d.createObjectStore('s'))).close();
  const g=await open('deleted',1,(d)=>d.createObjectStore('s')); g.close(); await new Promise(r=>{indexedDB.deleteDatabase('deleted').onsuccess=r});
  return (await indexedDB.databases());
 },Number(process.env.BIG||200000));
 console.log(JSON.stringify(out)); await new Promise(r=>setTimeout(r,Number(process.env.LIVE||0)));
 await ctx.close();
})().catch(e=>{console.error(e);process.exit(1)});
