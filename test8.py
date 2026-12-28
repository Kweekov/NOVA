from pathlib import Path
from playwright.sync_api import sync_playwright
d=Path(__file__).parent
web=d/'nova-rs'/'web'
def load(s):return (web/s).read_text('utf8')
out=d/'qa8.html'
out.write_text(load('index.html').replace('/*STYLES*/',load('base.css')+load('native.css')).replace('/*CODE*/','\n'.join(load(x+'.js') for x in ['assets','shared','native','panels','grid','layout','desktop'])+"\npost('ready');"),'utf8')
with sync_playwright() as pw:
 br=pw.chromium.launch(channel='chrome',args=['--mute-audio'])
 p=br.new_page(viewport={'width':1100,'height':760})
 errors=[]
 p.on('pageerror',lambda e: errors.append(str(e)))
 p.add_init_script('window.events=[]; window.ipc={postMessage:s=>events.push(JSON.parse(s))}')
 p.goto(out.as_uri())
 p.set_default_timeout(2500)
 p.wait_for_timeout(300)
 assert not errors,errors
 ev=p.evaluate
 ev("""() => {
 receive('library',{items:[{name:'VALORANT',id:'val',game:true,enabled:true,key:'valorant',pin:0,profile:'Игры'},{name:'Проводник',id:'explorer',tool:true,pin:1}],sites:{},pins:[]});
 receive('state',{...state,master:.55,stats:[[16,20,45],[20,12,43]],apps:['discord','яндекс музыка','firefox'].map((app,i)=>({key:'d|'+i,device:'Headphones',app,name:app,volume:.6,muted:false})),duck:{on:true,sources:['discord'],targets:['firefox'],amount:35,hold:15,release:550,extra:[]},settings:{motion:true},media:{sources:[]},profiles:{'Игры':{'d|0':{Volume:.6,Muted:false}}}})
 }""")
 def shot(n):p.screenshot(path=d/('v8-'+n+'.png'))
 def check(s=''):
  p.wait_for_timeout(130)
  assert not errors,errors
  rect=ev("layers().map(t=>[t.dataset.tile,...['x','y','width','height'].map(k=>t.getBoundingClientRect()[k])])")
  for i,(k,x,y,w,h) in enumerate(rect):
   if s=='snap':assert all(round(v)%24==0 for v in [x,y,w,h]),rect
   if s=='sq':assert w==h==128,rect
   for _,xx,yy,ww,hh in rect[:i]:
    assert x+w<=xx or y+h<=yy or xx+ww<=x or yy+hh<=y,rect
  if s=='sq':assert len(rect)==7,rect
 check();shot('start')
 click=p.click
 def toolbar_visible(want):
  p.wait_for_timeout(175)
  assert not errors,errors
  assert p.is_visible('#widgetToolbar')==want
  assert not p.locator('#shell .navtools, #shell [data-action=settings], #restoreToolbar').count()
  assert ev("events.filter(e=>e.cmd==='shape').at(-1).rects.length===layers().length+Number(!under.hidden)")
  assert not ev("events.some(e=>e.cmd==='hide')")
 before=ev("layers().map(t=>t.box)")
 click('#collapseToolbar');toolbar_visible(False);shot('hidden')
 assert before==ev("layers().map(t=>t.box)")
 assert ev('JSON.parse(localStorage.getItem(keyDesk)).hideToolbar')
 p.keyboard.press('t');toolbar_visible(True)
 p.keyboard.press('t');toolbar_visible(False)
 ev("receive('toolbar',true)");toolbar_visible(True)
 click('[data-action=settings]');click('[data-toolbar]');p.keyboard.press('Escape');toolbar_visible(False)
 p.keyboard.press('t');toolbar_visible(True)
 for width in [360,410,480,535,710,725,770,840,1100]:
  p.set_viewport_size(dict(width=width,height=760));check()
  assert ev("under.scrollWidth<=under.clientWidth+1"),(width,ev("[under.clientWidth,under.scrollWidth]"))
 for sel in ['#rule','[data-panel=queue]','[data-panel=theme]','#devices','[data-action=settings]','#manage','#w-launch .wtitle','#w-game .wtitle','#w-system .wtitle','#w-profiles .wtitle','[data-action=create]']:
  click(sel)
  assert ev('ui.open'),sel
  if sel=='#rule':
   click('[data-group=sources][data-app=steam]')
   click('[data-group=targets][data-app="яндекс музыка"]')
   shot('duck')
  if sel=='[data-action=create]':
   p.fill('#pname','Тест')
   click('#saveMix')
   assert ev("events.filter(e=>e.cmd!=='shape').at(-1).cmd")=='save'
  else:p.keyboard.press('Escape')
  p.wait_for_timeout(120)
  assert not errors,errors
 click('#squares');check('sq');shot('squares')
 click('#collapseToolbar');toolbar_visible(False);check('sq')
 assert ev("!$('#shell .navtools')")
 p.keyboard.press('t');toolbar_visible(True)
 click('#squares');click('#showGrid');click('#snap');check('snap')
 click('#spreadDesk');check('snap')
 click('#snap');check()
 for size in [(380,650),(810,780),(1500,790),(1040,720)]:
  p.set_viewport_size(dict(width=size[0],height=size[1]));check()
 click('#spreadDesk');check()
 for sel in ['#w-system .sort','[data-tile=profiles] .edge-se']:
  r=p.locator(sel).bounding_box()
  p.mouse.move(r['x']+r['width']/2,r['y']+r['height']/2);p.mouse.down()
  p.mouse.move(110,120,steps=12);p.mouse.up();check()
  assert ev('historyBack.length')>0
 ev("receive('state',{...state,media:{source:'Тест',title:'Трек',artist:'Автор',playing:true,play:true,seek:true,duration:180,position:30,sources:['Тест']}})")
 r=p.locator('#seek').bounding_box()
 p.mouse.click(r['x']+r['width']*.75,r['y']+r['height']*.5)
 assert abs(ev("events.filter(e=>e.cmd==='seek').at(-1).value")-135)<2
 assert ev("events.filter(e=>e.cmd==='duck').length")>=2
 assert not errors,errors
 print('PASS 11 panels, profile save, multi-select, squares, snap, spread, no collisions, gestures, click seek',ev('events.length'))
 click('#collapseToolbar');toolbar_visible(False)
 p.reload();p.wait_for_timeout(450);toolbar_visible(False)
 p.keyboard.press('t');toolbar_visible(True)
 print('PASS toolbar, persistent visibility, compact controls, geometry, tray event')
 click('#squares');click('#collapseToolbar');toolbar_visible(False)
 assert ev("all('.edge,.sort').every(e=>!e.getClientRects().length)")
 ev("""()=>{
 setBox(panelFor('player'),{x:0,y:0,w:296,h:296});
 const appids=['explorer','calc','screen','notes','bluetooth'];
 const list=[...appids.map((id,pin)=>({id,tool:true,name:id,pin})),...['A','B','C','D'].map((id,i)=>({name:id,id,pin:i+5,key:id,game:i===0}))];
 receive('library',{items:list,sites:{},pins:[]});
 receive('icons',{A:'data:image/svg+xml,'+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><circle cx="32" cy="32" r="30" fill="cyan"/></svg>')});
 receive('state',{...state,device:'d',apps:[{key:'d|1',app:'яндекс музыка',name:'Музыка',device:'Выход',volume:.7,muted:false}],media:{source:'Яндекс Музыка',title:'Трек',artist:'Автор',playing:true,play:true,seek:true,duration:180,position:30,sources:[]}});
 pendingSeek=0;for(let i=0;i<60;i++)receive('meter',{master:.25,channels:{'d|1':.04+i%6/10,'d|0':.8}});
 }""")
 assert ev("$('#w-game').dataset.art==='icon' && $('#master')._meter===78 && peaks[74]>.5")
 ev("receive('meter',{master:.25,channels:{'d|1':0,'d|0':.9}})")
 assert ev("peaks[74]>.5&&document.querySelector('[data-volume=\"d|1\"]')._meter===0")
 ev("receive('state',{...state,media:{...state.media,playing:false}});receive('meter',{master:.75,channels:{'d|1':.4}})")
 assert ev('peaks[74]>.5 && peaks.filter(Boolean).length===1')
 ev("pendingSeek=0;receive('state',{...state,media:{...state.media,playing:true,position:90}});receive('meter',{master:.5,channels:{'d|1':.4}})")
 assert ev("peaks[74]>.5 && peaks[224]>.39 && peaks.filter(Boolean).length===2")
 ev("receive('state',{...state,media:{...state.media,title:'Следующая'}})")
 assert ev("!peaks.some(Boolean)")
 assert ev("all('.launchers .appbadge').every(e=>{let b=e.getBoundingClientRect(),a=$('.launchers').getBoundingClientRect();return b.top>=a.top-1&&b.bottom<=a.bottom+1})")
 p.click('.launchers button',button='right')
 p.wait_for_timeout(100)
 assert ev("!contextMenu.hidden&&events.filter(e=>e.cmd==='shape').at(-1).rects.length===8")
 p.get_by_text('Изменить расположение',exact=True).click()
 toolbar_visible(True)
 def drag(sel,x,y):
  r=p.locator(sel).first.bounding_box()
  p.mouse.move(r['x']+r['width']/2,r['y']+r['height']/2);p.mouse.down()
  p.mouse.move(x,y,steps=12);p.mouse.up()
 r=p.locator('.launchers button').nth(3).bounding_box()
 drag('.launchers button',r['x']+r['width']/2,r['y']+r['height']/2)
 assert ev("events.some(e=>e.cmd==='order'&&e.key==='explorer'&&e.target==='notes')&&!events.some(e=>e.cmd==='run')")
 click('[data-action=settings]')
 prev=ev('[ui.offsetLeft,ui.offsetTop]')
 drag('#panelTitle',415,110)
 assert ev('ui.offsetHeight<=528&&ui.offsetWidth<=376')
 assert prev!=ev('[ui.offsetLeft,ui.offsetTop]')
 for tab in [1,2,3,0]:
  click('[data-tab="'+str(tab)+'"]')
  if tab==3:assert p.is_visible('#checkUpdate')
 shot('settings')
 click('#dialog [data-action=audio]');assert p.is_visible('#panelBack')
 click('#panelBack');assert ev("page==='settings'")
 click('#close')
 assert not errors,errors
 print('PASS 9 shortcuts, drag reorder without launch, right-click, floating dialog, tabs, master and session meters, pause')
 click('#barMore')
 assert p.is_visible('[data-action=mini]') and p.is_visible('[data-action=hideNova]')
 click('#close')
 ev("receive('state',{...state,artwork:null,media:{sources:[]}})")
 click('.titles')
 assert ev("page==='queue'&&!tracks.length&&!$('#queue').children.length&&!$('#musicNow').offsetHeight")
 ev("""()=>{receive('library',{items:[{id:'ym',name:'Яндекс Музыка'}],sites:{},pins:[]});
 receive('state',{...state,artwork:scene(0,0).slice(5,-2),media:{source:'Яндекс Музыка',sources:['Яндекс Музыка'],title:'Орбита',artist:'Спутник',next:true,play:true,prev:true,seek:true,playing:true,duration:199,position:23}})}""")
 p.wait_for_timeout(300)
 assert ev("$('#nowTitle').textContent==='Орбита' && $('#nowArt img').naturalWidth>0 && $('#sourceLink button').dataset.run==='ym'")
 shot('music')
 click('[data-transport=next]')
 assert ev("events.some(e=>e.cmd==='next')")
 ev("receive('state',{...state,artwork:null,media:{...state.media,playing:false,title:'Луна',artist:'Ночь',sleep:140}})")
 assert ev("$('#nowTitle').textContent==='Луна' && $('#nowArtist').textContent.includes('Ночь') && !$('#nowArt img') && $('#sleep option').textContent.includes('2:20') && !$('#queue').childElementCount")
 import wave,io
 f=io.BytesIO()
 with wave.open(f,'wb') as wav:
  wav.setparams((1,2,8000,0,'NONE','NONE'))
  wav.writeframes(bytes(80000))
 p.set_input_files('#files',[dict(name=x+'.wav',mimeType='audio/wav',buffer=f.getvalue()) for x in ('One','Two')])
 p.wait_for_function("() => mode==='local' && !music.paused")
 assert ev("$('#queue').childElementCount===2 && $('#nowTitle').textContent==='One'")
 click('[data-transport=next]')
 assert ev("$('#queue [aria-pressed=true]').dataset.track==='1' && $('#nowTitle').textContent==='Two'")
 shot('local')
 p.select_option('#sources','auto')
 assert ev("mode==='auto'&&music.paused&&$('#nowTitle').textContent==='Луна'&&!$('#queue').childElementCount")
 ev("receive('state',{...state,media:{sources:[]}})")
 assert ev("$('#shell').classList.contains('emptyPlayer')&&!$('#musicNow').offsetHeight")
 p.select_option('#sources','local')
 assert ev("$('#nowTitle').textContent==='Two'")
 p.select_option('#sources','auto')
 assert ev("current===-1 && !$('#musicNow').offsetHeight")
 assert not errors,errors
 print('PASS empty player, live Windows session, transport, local files, source switching')
 br.close()

