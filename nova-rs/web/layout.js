
// Workspace geometry uses CSS pixels. Player height stores only its cover/transport;
// folding or removing controls never overwrites the user's preferred cover size.
const canvas=$('#canvas'),viewport=$('main'),bottom=$('.bottom'),under=$('.under');
const titles={player:'Плеер',mix:'Микшер',auto:'Автоприглушение',...widgetNames};
const detached={mix:$('#mixDock'),auto:$('#auto')};
const clamp=(v,lo,hi)=>Math.max(lo,Math.min(hi,v)),keyDesk='nova-layout-free-v1';
const panelFor=k=>canvas.querySelector('[data-tile="'+k+'"]');
const layers=()=>all('#canvas .tile');
const blank=()=>({poses:{},z:[],apart:[]});
let prefs={grid:false,snap:false,step:24,lock:false,wide:blank(),narrow:blank()};
try{Object.assign(prefs,JSON.parse(localStorage.getItem(keyDesk))||{})}catch{}
const layoutSave=()=>{try{localStorage.setItem(keyDesk,JSON.stringify(prefs))}catch{}};
const viewType=()=>viewport.clientWidth<796?'narrow':'wide';
let view=viewType(),layout=prefs[view],moving=null,historyBack=[],historyNext=[],drawPending=0;
function snapshot(){return structuredClone({layout,hidden:desk.hidden,order:desk.order})}
function remember(prev){
 if(JSON.stringify(snapshot())===JSON.stringify(prev))return;
 historyBack.push(prev);if(historyBack.length>50)historyBack.shift();
 historyNext=[];layoutSave();updateBar()
}
function replay(redo=false){
 const from=redo?historyNext:historyBack,to=redo?historyBack:historyNext;
 if(!from.length||moving||prefs.lock)return;
 to.push(snapshot());let a=from.pop();layout=prefs[view]=a.layout;desk.hidden=a.hidden;desk.order=a.order;
 buildDesk();updateBar();layoutSave()
}
function bring(tile){
 let k=tile.dataset.tile;
 if(layout.z.at(-1)!==k){layout.z=layout.z.filter(i=>i!==k);layout.z.push(k)}
 stack()
}
function stack(){for(const t of layers())t.style.zIndex=String(2+layout.z.indexOf(t.dataset.tile))}
function wrap(node,k){
 const t=document.createElement('div');t.className='tile';t.dataset.tile=k;t.setAttribute('role','group');t.setAttribute('aria-label',titles[k]);t.tabIndex=0;
 node.before(t);t.append(node);
 for(const dir of ['n','e','s','w','ne','nw','se','sw']){
 const grip=document.createElement('i');grip.dataset.edge=dir;grip.className='edge edge-'+dir;grip.setAttribute('aria-hidden','true');
 t.append(grip)
 }
 return t
}
function syncDock(){
 for(const [k,n] of Object.entries(detached)){
 const tile=panelFor(k);
 if(layout.apart.includes(k)){
 if(!tile){canvas.append(n);wrap(n,k)}
 }else if(tile){bottom.append(n);tile.remove()}
 }
 if(bottom.contains(detached.mix)&&bottom.firstElementChild!==detached.mix)bottom.prepend(detached.mix);
 bottom.hidden=!bottom.childElementCount
}
function mountDesk(){
 if(!panelFor('player'))wrap(shell,'player');
 for(const n of all('#rack .widget'))if(!n.closest('.tile'))wrap(n,n.dataset.kind);
 syncDock();stack();renderLayout();updateBar()
}
function reposition(){
 if(mini)return;
 if(view!==viewType()){
 endGesture(true);view=viewType();layout=prefs[view];historyBack=[];historyNext=[];syncDock();stack();updateBar()
 }
 redraw()
}
const sizeWatch=new ResizeObserver(redraw);
sizeWatch.observe(bottom);sizeWatch.observe($('#auto .summary'));sizeWatch.observe($('#meter'));
new ResizeObserver(reposition).observe(viewport);
window.addEventListener('resize',reposition);

$('#fold').addEventListener('click',redraw);
new MutationObserver(redraw).observe($('#sliders'),{attributes:true,attributeFilter:['class']});
function splitDock(k){
 const prior=snapshot();
 if(layout.apart.includes(k))layout.apart=layout.apart.filter(id=>id!==k);
 else layout.apart.push(k);
 layout.squares=false;
 syncDock();stack();renderLayout();remember(prior)
}
function squareDesk(){
 if(prefs.lock||moving)return;
 const prior=snapshot();
 if(layout.squares&&layout.returnTo){
 const old=layout.returnTo;layout=prefs[view]=old.layout;desk.hidden=old.hidden;desk.order=old.order
 }else{
 const back=structuredClone(prior);delete back.layout.returnTo;
 layout=prefs[view]={...blank(),apart:['mix','auto'],squares:true,returnTo:back};
 desk.hidden=[]
 }
 buildDesk();remember(prior);viewport.scrollTop=0
}
function squareOne(k){
 const t=panelFor(k);if(!t||prefs.lock||moving||mini)return;
 const prior=snapshot(),g=geometry();
 if(k==='mix'&&cfg.fold)folding();
 layout.restoreSizes??={};
 if(t.box.w===g.min&&t.box.h===g.min){
 const prev=layout.restoreSizes[k];if(prev)layout.poses[k]=prev;else delete layout.poses[k];
 delete layout.restoreSizes[k];
 if(layout.squares&&!prev){
 const normal={player:[500,550],mix:[402,144],auto:[402,144],launch:[402,144],game:[402,168],profiles:[402,144],system:[402,144]}[k];
 layout.poses[k]={...rawBox(t),w:normal[0],h:normal[1]}
 }
 }else{
 layout.restoreSizes[k]=rawBox(t);layout.poses[k]={...rawBox(t),w:g.min,h:g.min,custom:true}
 }
 renderLayout();remember(prior)
}
$('#squares').onclick=squareDesk;
canvas.addEventListener('dblclick',e=>{
 const t=e.target.closest('.tile');if(!t||mini||prefs.lock||under.hidden)return;
 const r=t.getBoundingClientRect();
 if(e.clientX>=r.right-22&&e.clientY>=r.bottom-22)squareOne(t.dataset.tile)
});
function spreadDesk(){
 if(prefs.lock||moving)return;
 const prior=snapshot(),spread=!layout.spread;
 layout=prefs[view]=blank();layout.spread=spread;
 if(spread)layout.apart=['mix','auto'];
 desk.order=Object.keys(widgetNames);desk.hidden=[];
 buildDesk();remember(prior);viewport.scrollTop=0
}
$('#spreadDesk').onclick=spreadDesk;
function updateBar(){
 document.body.classList.toggle('locked',prefs.lock);
 canvas.classList.toggle('gridOn',prefs.grid);canvas.classList.toggle('dense',prefs.step===8);canvas.style.setProperty('--step',prefs.step+'px');
 for(const [id,key] of [['showGrid','grid'],['snap','snap'],['lock','lock']])$('#'+id).setAttribute('aria-pressed',String(prefs[key]));
 $('#step').value=String(prefs.step);
 for(const field of all('[data-gridstep]'))field.value=String(prefs.step);
 $('#undo').disabled=prefs.lock||!historyBack.length;$('#redo').disabled=prefs.lock||!historyNext.length;
 $('#lock').innerHTML=I(prefs.lock?'locked':'unlocked');
 $('#lock').title=prefs.lock?'Разрешить перемещение':'Закрепить расположение';
 $('#showGrid').title=(prefs.grid?'Скрыть':'Показать')+' сетку · G'
 const square=$('#squares');
 square.innerHTML=I('grid')+'<span>'+(layout.squares?'Вернуть':'Квадраты')+'</span>';
 square.disabled=prefs.lock;square.setAttribute('aria-pressed',layout.squares===true);
 square.title=layout.squares?'Вернуть прежнюю раскладку':'Все виджеты одинаковыми квадратами';
 const spread=$('#spreadDesk');
 spread.innerHTML=(layout.spread?I('fold'):I('expand'))+'<span>'+(layout.spread?'Собрать':'Разнести')+'</span>';
 spread.disabled=prefs.lock;
 spread.title=layout.spread?'Сбросить раскладку':'Разнести все семь виджетов';
 spread.setAttribute('aria-label',spread.title)
}
icons.locked=glyph('M5 10h14v11H5zM8 10V7a4 4 0 1 1 8 0v3M12 14v3');
icons.unlocked=glyph('M5 10h14v11H5zM8 10V7a4 4 0 1 1 8 0M12 14v3');
$('#undo').innerHTML=glyph('M9 5 3 11l6 6M3 11h12q6 0 6 8');
$('#redo').innerHTML=glyph('M15 5l6 6-6 6m6-6H9q-6 0-6 8');
$('#showGrid').innerHTML=glyph('M8 3v18M16 3v18M3 8h18M3 16h18')+'<span>Сетка</span>';
$('#snap').innerHTML=glyph('M4 4v10a8 8 0 0 0 16 0V4h-5v10a3 3 0 0 1-6 0V4ZM4 9h5m6 0h5')+'<span>Привязка</span>';
function togglePref(k){
 if(moving)return;
 prefs[k]=!prefs[k];
 if(k==='snap'){for(const l of [prefs.wide,prefs.narrow])for(const p of Object.values(l.poses))delete p.bypass;renderLayout()}
 updateBar();layoutSave();
 if(k==='lock')tip(prefs.lock?'Расположение закреплено':'Виджеты можно перемещать')
}
$('#showGrid').onclick=()=>togglePref('grid');$('#snap').onclick=()=>togglePref('snap');$('#lock').onclick=()=>togglePref('lock');
$('#step').onchange=e=>{prefs.step=Number(e.target.value);renderLayout();updateBar();layoutSave()};
$('#undo').onclick=()=>replay();$('#redo').onclick=()=>replay(true);
function manage(){
 const lock=prefs.lock?' disabled':'';
 openDesk('manage','Расположение виджетов','<p>Тяни за фон виджета, меняй размер за край.</p>'+
 (prefs.lock?'<button class="secondary" id="unlock">Разблокировать расположение</button>':'')+
 '<div class="liblist">'+Object.entries(titles).map(([k,name])=>{
 const dock=k in detached,on=!desk.hidden.includes(k),apart=layout.apart.includes(k);
 return '<div class="librow order"><button class="focusTile" data-front="'+k+'" '+(!on?'disabled':'')+'>'+name+'</button>'+
 (dock?'<button class="split" data-split="'+k+'"'+lock+'>'+(apart?'В плеер':'Отделить')+'</button>':k==='player'?'<small>Основной</small>':'<button class="gameSwitch" role="switch" aria-label="'+name+'" aria-checked="'+on+'" data-visibility="'+k+'"'+lock+'></button>')+'</div>'
 }).join('')+'</div><div class="toolset"><button class="secondary" id="alignLayout"'+lock+'>По сетке</button><button class="secondary" id="defaultLayout"'+lock+'>Сбросить раскладку</button></div><button class="primary" data-action="done">Готово</button>');
 if($('#unlock'))$('#unlock').onclick=()=>{togglePref('lock');manage()};
 all('[data-split]').forEach(b=>b.onclick=()=>{splitDock(b.dataset.split);manage()});
 all('[data-visibility]').forEach(b=>b.onclick=()=>{
 const before=snapshot(),k=b.dataset.visibility;
 if(desk.hidden.includes(k))desk.hidden=desk.hidden.filter(a=>a!==k);else desk.hidden.push(k);
 buildDesk();if(panelFor(k))bring(panelFor(k));remember(before);manage()
 });
 all('[data-front]').forEach(b=>b.onclick=()=>{
 const t=panelFor(b.dataset.front)||panelFor('player');ui.close();bring(t);layoutSave();
 t.focus({preventScroll:true});t.scrollIntoView({block:'nearest',behavior:'instant'})
 });
 $('#alignLayout').onclick=()=>{
 const before=snapshot();layout.poses={};layout.restoreSizes={};prefs.snap=true;prefs.grid=true;
 updateBar();renderLayout();remember(before);layoutSave();ui.close();viewport.scrollTop=0
 };
 $('#defaultLayout').onclick=()=>{
 const before=snapshot();desk.hidden=[];desk.order=Object.keys(widgetNames);layout=prefs[view]=blank();buildDesk();remember(before);ui.close()
 }
}


function moveNow(x,y,alt){
 const m=moving,dx=x-m.x,dy=y-m.y+viewport.scrollTop-m.scroll;
 if(!m.active){
 if(Math.hypot(dx,dy)<4)return;
 m.active=true;m.t.setPointerCapture(m.id);
 m.t.classList.add('manipulating');document.body.classList.add('busy');
 m.t.focus({preventScroll:true});
 }
 m.bypass=alt&&prefs.snap?prefs.step:null;const a=nextBox(m.t,m.box,m.dir,dx,dy,prefs.snap&&!alt);setBox(m.t,a);
 const hint=$('#geometry');hint.hidden=false;
 hint.textContent=m.dir?a.w+' × '+a.h+' px':'X '+a.x+'　Y '+a.y;
 hint.style.left=clamp(x+18,5,innerWidth-164)+'px';
 hint.style.top=(y+52>innerHeight?y-47:y+16)+'px'
}
function endGesture(cancel){
 if(!moving)return;const m=moving;moving=null;
 if(m.t.hasPointerCapture(m.id))m.t.releasePointerCapture(m.id);
 m.t.classList.remove('manipulating');document.body.classList.remove('busy');$('#geometry').hidden=true;
 if(cancel){
 layout=prefs[view]=m.prev.layout;stack();renderLayout();layoutSave();return
 }
 if(m.active){layout.poses[m.t.dataset.tile]={...rawBox(m.t),custom:true,bypass:m.bypass};remember(m.prev);renderLayout()}
 else layoutSave()
}
canvas.addEventListener('pointerdown',e=>{
 if(mini||under.hidden||moving||e.button!==0||!e.isPrimary)return;
 const t=e.target.closest('.tile');if(!t)return;
 const prev=snapshot();if(!prefs.lock)bring(t);
 if(prefs.lock||e.target.closest('input,select,textarea,a,label,.titles,.wave,button:not(.sort):not(.wtitle)'))return;
 const dir=e.target.closest('.edge')?.dataset.edge||'';
 moving={t,prev,dir,x:e.clientX,y:e.clientY,id:e.pointerId,box:{...t.box},scroll:viewport.scrollTop,active:false};
 if(!e.target.closest('button')){e.preventDefault();t.focus({preventScroll:true});t.setPointerCapture(e.pointerId)}
});
document.addEventListener('pointermove',e=>{
 if(!moving||e.pointerId!==moving.id)return;
 if(viewport.scrollHeight>viewport.clientHeight&&moving.active){
 const edge=viewport.getBoundingClientRect().bottom;
 if(e.clientY>edge-16)viewport.scrollTop+=14;else if(e.clientY<15)viewport.scrollTop-=14
 }
 moveNow(e.clientX,e.clientY,e.altKey)
});
document.addEventListener('pointerup',e=>{if(moving?.id===e.pointerId)endGesture(false)});
document.addEventListener('pointercancel',e=>{if(moving?.id===e.pointerId)endGesture(true)});
canvas.addEventListener('lostpointercapture',e=>{if(moving?.id===e.pointerId&&moving.t===e.target)endGesture(true)});
window.addEventListener('blur',()=>endGesture(true));
canvas.addEventListener('focusin',e=>{const t=e.target.closest('.tile');if(t&&!under.hidden&&!prefs.lock&&!mini)bring(t)});
document.addEventListener('keydown',e=>{
 if(mini||ui.open&&e.target.closest('#dialog')||e.target.matches('input:not([type=range]),select,textarea,[contenteditable=true]'))return;
 if(moving){if(e.key==='Escape'){e.preventDefault();endGesture(true)}return}
 const k=e.code;
 if(under.hidden&&k!=='KeyT')return;
 if(e.ctrlKey||e.metaKey){
 if(k==='KeyZ'||k==='KeyY'){e.preventDefault();replay(k==='KeyY'||e.shiftKey)}
 return
 }
 if(k==='KeyT'&&!e.ctrlKey&&!e.metaKey&&!e.altKey&&!e.shiftKey&&!e.repeat){e.preventDefault();displayToolbar(under.hidden);return}
 if(k==='KeyG'&&!e.repeat)togglePref('grid');
 if(k==='KeyS'&&!e.repeat&&!e.altKey)togglePref('snap');
 if(prefs.lock||!e.target.matches('.tile,.sort')||!k.startsWith('Arrow'))return;
 e.preventDefault();
 const t=e.target.closest('.tile'),step=e.altKey?1:prefs.snap?prefs.step:8,dx=step*(Number(k==='ArrowRight')-Number(k==='ArrowLeft')),dy=step*(Number(k==='ArrowDown')-Number(k==='ArrowUp'));
 const prior=snapshot(),r=nextBox(t,t.box,e.shiftKey?(dx?'e':'s'):'',dx,dy,prefs.snap&&!e.altKey);
 setBox(t,r);layout.poses[t.dataset.tile]={...rawBox(t,r),custom:true,bypass:e.altKey&&prefs.snap?prefs.step:null};remember(prior)
},true);
buildDesk();
document.fonts.ready.then(redraw)

