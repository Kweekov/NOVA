// Publish geometry only when a widget, dialog or toolbar actually moved.
// The host applies one native region, so the gaps are outside the window.
$('#manage i').innerHTML=glyph('M3 3h7v10H3zM14 3h7v6h-7zM14 13h7v8h-7zM3 17h7v4H3z');
const collapseToolbar=$('#collapseToolbar');
$('#barMore').innerHTML=glyph('M5 12h.2M12 12h.2M19 12h.2').replace('1.8','3.5');
function displayToolbar(visible,save=true){
 const transferFocus=under.contains(document.activeElement);
 if(!visible&&moving)endGesture(true);
 document.body.classList.toggle('viewOnly',!visible);
 under.hidden=!visible;

 const setting=$('[data-toolbar]');
 if(setting)setting.setAttribute('aria-checked',String(visible));
 if(transferFocus)(visible?collapseToolbar:panelFor('player')).focus({preventScroll:true});
 if(save){
  prefs.hideToolbar=!visible;
  layoutSave();
  scheduleShape();
 }
}
collapseToolbar.onclick=()=>{if(ui.open)ui.close();displayToolbar(false)};

displayToolbar(!prefs.hideToolbar,false);

const contextMenu=document.createElement('div');
contextMenu.id='context';contextMenu.hidden=true;contextMenu.setAttribute('role','menu');document.body.append(contextMenu);
let pendingShape=false,oldShape='';
function shape(){
 pendingShape=false;
 const rects=[];
 for(const node of [...layers(),under,contextMenu,$('#geometry'),$('#toast.visible'),ui.open?ui:null]){
 if(!node||node.hidden)continue;
 const r=node.getBoundingClientRect();
 if(!r.width||!r.height)continue;
 rects.push([r.left,r.top,r.right,r.bottom,parseFloat(getComputedStyle(node).borderTopLeftRadius)||0])
 }
 const msg={scale:devicePixelRatio,rects,grid:prefs.grid&&!under.hidden?prefs.step:0},key=JSON.stringify(msg);
 if(key!==oldShape){post('shape',msg);oldShape=key}
}
function scheduleShape(){if(!pendingShape){pendingShape=true;requestAnimationFrame(shape)}}
// Meter ticks and charts never change the native window region.
new MutationObserver(changes=>{
 if(changes.some(({target})=>target===canvas||target.classList?.contains('tile')))scheduleShape()
}).observe(canvas,{subtree:true,attributes:true,attributeFilter:['style','class'],childList:true});
for(const node of [ui,under,$('#geometry'),$('#toast')]){
 new ResizeObserver(scheduleShape).observe(node);
 new MutationObserver(scheduleShape).observe(node,{attributes:true})
}
window.addEventListener('resize',scheduleShape);
viewport.addEventListener('scroll',scheduleShape);
document.addEventListener('transitionend',scheduleShape);
document.addEventListener('animationend',scheduleShape);
window.addEventListener('blur',()=>{if(moving)endGesture(true);});
scheduleShape()


// Non-modal tool panel. The window region follows its actual bounds through shape().
const panelHead=$('.panelHead');
const panelBack=$('#panelBack');
const panelStack=[];
const panelIcons={more:'list',launch:'grid',games:'game',profiles:'head',edit:'mixer',audio:'mixer',stats:'chart',settings:'gear',manage:'grid',duck:'wave',queue:'music',theme:'palette',site:'globe',help:'star'};
const panelKey=()=>innerWidth+'x'+innerHeight;
const panelLocations=get('tool-positions',{});
let panelMove=null,panelAnchor=null,returning=false;
$('#panelGrip').innerHTML=I('sort');
panelBack.innerHTML=glyph('M14 5l-7 7 7 7');
document.addEventListener('click',e=>{
 if(e.target.closest('#dialog'))return;
 const tile=e.target.closest('.tile, .under button');
 panelAnchor=tile?.getBoundingClientRect()||null
},true);
function preparePanel(key,first){
 if(first)panelStack.length=0;
 else if(!returning&&page!==key){
  const nested={more:['help','settings','manage','theme','queue'],settings:['games','audio','theme','manage'],audio:['duck'],games:['edit'],launch:['site'],profiles:['edit','games']};
  if(nested[page]?.includes(key))panelStack.push({name:page,scroll:content.scrollTop,search:$('#search')?.value});
  else panelStack.length=0
 }
 panelBack.hidden=!panelStack.length;
 $('#panelSymbol').innerHTML=I(panelIcons[key]||'star');
 $('#panelTip')?.remove()
}
panelBack.onclick=()=>{
 const prev=panelStack.pop();if(!prev)return;
 returning=true;
 try{
  actions[prev.name]?.();
  if(prev.name==='launch'&&prev.search){$('#search').value=prev.search;fillLibrary()}
  content.scrollTop=prev.scroll
 }finally{returning=false}
};
function panelLimits(){
 return {x:Math.max(8,innerWidth-ui.offsetWidth-8),y:Math.max(8,innerHeight-ui.offsetHeight-(under.hidden?8:under.offsetHeight+24))}
}
function positionPanel(x,y){
 const limit=panelLimits();
 const left=clamp(Math.round(x),8,limit.x)+'px',top=clamp(Math.round(y),8,limit.y)+'px';
 if(ui.style.left!==left)ui.style.left=left;
 if(ui.style.top!==top)ui.style.top=top;
}
function placePanel(first){
 if(!ui.open||panelMove)return;
 const saved=panelLocations[panelKey()];
 if(saved){positionPanel(saved.x,saved.y);return}
 if(!first){positionPanel(ui.offsetLeft,ui.offsetTop);return}
 const tiles=layers().map(t=>t.getBoundingClientRect());
 const a=panelAnchor||$('#shell').getBoundingClientRect();
 const w=ui.offsetWidth,h=ui.offsetHeight,limit=panelLimits();
 const xs=[a.right+12,a.left-w-12,(innerWidth-w)/2,8,limit.x],ys=[a.top,a.bottom-h,a.top-h-12,a.bottom+12,(innerHeight-h)/2,8,limit.y];
 for(const r of tiles){xs.push(r.right+12,r.left-w-12);ys.push(r.bottom+12,r.top-h-12)}
 let best=null;
 for(const i of xs)for(const j of ys){
  const x=clamp(i,8,limit.x),y=clamp(j,8,limit.y);
  const overlap=tiles.reduce((v,r)=>v+Math.max(0,Math.min(x+w,r.right+7)-Math.max(x,r.left-7))*Math.max(0,Math.min(y+h,r.bottom+7)-Math.max(y,r.top-7)),0);
  const score=overlap*50+Math.abs(x+w/2-(a.x+a.width/2))+Math.abs(y+h/2-(a.y+a.height/2))*.8;
  if(!best||score<best.score)best={x,y,score}
 }
 positionPanel(best.x,best.y);
}
panelHead.onpointerdown=e=>{
 if(!e.isPrimary||e.button!==0||e.target.closest('button'))return;
 e.preventDefault();panelHead.setPointerCapture(e.pointerId);
 panelMove={id:e.pointerId,x:e.clientX,y:e.clientY,left:ui.offsetLeft,top:ui.offsetTop}
};
panelHead.onpointermove=e=>{
 const m=panelMove;if(!m||m.id!==e.pointerId)return;
 const dx=e.clientX-m.x,dy=e.clientY-m.y;
 if(!m.active&&Math.hypot(dx,dy)<3)return;
 m.active=true;panelHead.classList.add('dragging');
 positionPanel(m.left+dx,m.top+dy);scheduleShape()
};
function finishPanelMove(){
 if(!panelMove)return;
 if(panelMove.active){
  panelLocations[panelKey()]={x:ui.offsetLeft,y:ui.offsetTop};
  try{localStorage.setItem('tool-positions',JSON.stringify(panelLocations))}catch{}
 }
 panelMove=null;panelHead.classList.remove('dragging')
}
panelHead.onpointerup=panelHead.onlostpointercapture=panelHead.onpointercancel=finishPanelMove;
panelHead.ondblclick=e=>{
 if(e.target.closest('button'))return;
 delete panelLocations[panelKey()];
 try{localStorage.setItem('tool-positions',JSON.stringify(panelLocations))}catch{}
 placePanel(true)
};
new ResizeObserver(()=>placePanel(false)).observe(ui);
window.addEventListener('resize',()=>{panelAnchor=null;placePanel(true)});
ui.addEventListener('close',()=>{finishPanelMove();panelAnchor=null});
document.addEventListener('click',e=>{
 const row=e.target.closest('#contents .setting');
 if(row&&!e.target.closest('button,input,select,label'))row.querySelector('button[role=switch]')?.click()
});


function hideContext(){
 if(!contextMenu.hidden){contextMenu.hidden=true;scheduleShape()}
}
document.addEventListener('contextmenu',e=>{
 if(e.target.closest('input:not([type=range]),textarea'))return;
 e.preventDefault();
 const tile=e.target.closest('.tile'),id=e.target.closest('.launchers [data-run]')?.dataset.run;
 const k=e.target.closest('#mixDock')?'mix':e.target.closest('#auto')?'auto':tile?.dataset.tile;
 const rows=[],add=(name,icon,fn)=>rows.push({name,icon,fn});
 const specific={player:['Музыка','music','queue'],launch:['Приложения и сайты','grid','launch'],game:['Игровые профили','game','games'],profiles:['Профили звука','head','profiles'],system:['Система','chart','system'],mix:['Открыть микшер','mixer','audio'],auto:['Автоприглушение','wave','duck']}[k];
 if(id&&pins.includes(id)){
  const i=pins.indexOf(id);
  if(i>0)add('Переместить назад','up',()=>post('order',{key:id,target:pins[i-1]}));
  if(i<pins.length-1)add('Переместить вперёд','down',()=>post('order',{key:id,target:pins[i+1]}));
  add('Открепить','close',()=>post('pin',{key:id}));
 }
 if(specific)add(specific[0],specific[1],actions[specific[2]]);
 if(k==='player')add('В островок','fold',actions.mini);
 if(rows.length)rows.push(null);
 if(prefs.lock&&under.hidden)add('Показать панель','grid',()=>displayToolbar(true));
 if(prefs.lock||under.hidden)add('Изменить расположение','unlocked',()=>{displayToolbar(true);if(prefs.lock)togglePref('lock')});
 if(!under.hidden)add('Скрыть панель','down',()=>displayToolbar(false));
 add('Виджеты','grid',()=>{displayToolbar(true);manage()});
 add('Настройки','gear',actions.settings);
 add('Другие действия','list',actions.more);
 contextMenu.replaceChildren();
 for(const row of rows){
  if(!row){contextMenu.append(document.createElement('hr'));continue}
  const b=document.createElement('button');b.setAttribute('role','menuitem');b.innerHTML=I(row.icon)+h(row.name);
  b.onclick=()=>{hideContext();panelAnchor=tile?.getBoundingClientRect();row.fn()};
  contextMenu.append(b)
 }
 contextMenu.hidden=false;
 contextMenu.style.left=clamp(e.clientX,6,innerWidth-contextMenu.offsetWidth-6)+'px';
 contextMenu.style.top=clamp(e.clientY,6,innerHeight-contextMenu.offsetHeight-6)+'px';
 contextMenu.querySelector('button').focus({preventScroll:true});scheduleShape()
});
document.addEventListener('pointerdown',e=>{if(!contextMenu.contains(e.target))hideContext()},true);
window.addEventListener('blur',hideContext);window.addEventListener('resize',hideContext);
document.addEventListener('keydown',e=>{
 if(contextMenu.hidden)return;
 if(['ArrowDown','ArrowUp','Escape','Tab','Enter',' '].includes(e.key)){
  e.stopImmediatePropagation();e.preventDefault();
  const buttons=all('#context button'),i=buttons.indexOf(document.activeElement);
  if(e.key==='Escape'||e.key==='Tab')hideContext();
  else if(e.key==='Enter'||e.key===' ')buttons[i]?.click();
  else buttons[(i+(e.key==='ArrowDown'?1:-1)+buttons.length)%buttons.length].focus()
 }else hideContext()
},true);

// Reordering shortcuts is independent of locking widget positions.
let shortcut=null;
document.addEventListener('pointerdown',e=>{
 const item=e.target.closest('.launchers button[data-run]');
 if(!item||e.button!==0||!e.isPrimary||!pins.includes(item.dataset.run))return;
 shortcut={item,id:e.pointerId,x:e.clientX,y:e.clientY}
});
document.addEventListener('pointermove',e=>{
 const m=shortcut;if(!m||e.pointerId!==m.id)return;
 if(!m.active&&Math.hypot(e.clientX-m.x,e.clientY-m.y)<5)return;
 if(!m.item.isConnected){cancelShortcut();return}
 if(!m.active){m.active=true;m.item.setPointerCapture(m.id);m.item.classList.add('holding')}
 const row=m.item.parentElement,r=row.getBoundingClientRect();
 if(row.scrollHeight>row.clientHeight)row.scrollTop+=e.clientY>r.bottom-6?32:e.clientY<r.top+6?-32:0;
 if(row.scrollWidth>row.clientWidth)row.scrollLeft+=e.clientX>r.right-12?18:e.clientX<r.left+12?-18:0;
 const t=document.elementFromPoint(e.clientX,e.clientY)?.closest('.launchers button[data-run]');
 if(m.target!==t){m.target?.classList.remove('dropTarget');m.target=t;t?.classList.add('dropTarget')}
});
function cancelShortcut(){
 shortcut?.item.classList.remove('holding');shortcut?.target?.classList.remove('dropTarget');shortcut=null
}
document.addEventListener('pointerup',e=>{
 const m=shortcut;if(!m||e.pointerId!==m.id)return;
 if(m.active){
  const block=e=>{e.preventDefault();e.stopImmediatePropagation()};
  document.addEventListener('click',block,{capture:true,once:true});setTimeout(()=>document.removeEventListener('click',block,true),0);
  if(m.target&&m.target!==m.item)post('order',{key:m.item.dataset.run,target:m.target.dataset.run})
 }
 cancelShortcut()
});
window.addEventListener('blur',cancelShortcut);
document.addEventListener('pointercancel',cancelShortcut);
