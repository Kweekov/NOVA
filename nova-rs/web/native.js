
const post=(cmd,params={})=>window.ipc.postMessage(JSON.stringify({cmd,...params}));
const get=(key,defaults)=>{try{return {...defaults,...JSON.parse(localStorage.getItem(key))}}catch{return defaults}};
const cfg=get('player',{theme:-1,fold:false,game:''}),save=()=>localStorage.setItem('player',JSON.stringify(cfg));
const desk=get('desk',{order:Object.keys(widgetNames),hidden:[]}),keep=()=>localStorage.setItem('desk',JSON.stringify(desk));
const shell=$('#shell'),rack=$('#rack'),mini=false;
let state={apps:[],media:{sources:[]},settings:{},profiles:{},pinned:[],stats:[],outputs:[],duck:{sources:[],targets:[],extra:[]}};
let items=[],pins=[],pictures={},current=-1,mode='auto',coverUrl='',extKey='',trackKey='',pendingSeek=0;
const music=new Audio(),pct=v=>Math.round(v*100),external=()=>mode==='auto'&&!!(state.media.source||state.media.title);
const render=(el,html)=>{if(el&&el._html!==html){el.innerHTML=html;el._html=html}};
const textAt=(s,t)=>{const a=$(s);if(a&&a.textContent!==String(t))a.textContent=t};
const clip=s=>'<em class="clip">'+h(s)+'</em>';
function playing(){return external()?state.media.playing:!music.paused}
function report(art){
 if(mode!=='local'||!tracks[current])return;
 const t=tracks[current];post('local',{title:t.t,artist:t.u,playing:!music.paused,time:music.currentTime,duration:music.duration,art})
}
function localCover(){
 const t=tracks[current],image=new Image();
 image.onload=()=>{if(external()||tracks[current]!==t)return;let a=document.createElement('canvas');a.width=a.height=128;
 let s=Math.min(image.width,image.height);
 try{a.getContext('2d').drawImage(image,(image.width-s)/2,(image.height-s)/2,s,s,0,0,128,128);report(a.toDataURL().split(',')[1])}catch{}};
 image.src=t.url
}
function change(i,start=false){
 if(!tracks.length)return;
 if(external()&&state.media.playing&&state.media.play)post('play');
 mode='local';trackKey='';current=(i+tracks.length)%tracks.length;
 const song=tracks[current];music.src=song.audio;
 if(song.file&&song.file.size<100*1024*1024&&!song.decoded){song.decoded=true;readWave(song).catch(()=>{})}
 showTrack();if(start)playLocal()
}
function playLocal(){music.play().catch(e=>{if(e.name!=='AbortError')tip('Не удалось воспроизвести файл')})}
function control(cmd){
 if(external())return post(cmd);
 if(mode!=='local')return queue();
 if(cmd==='play'){if(music.paused)playLocal();else music.pause()}
 else change(current+(cmd==='prev'?-1:1),playing())
}

// Each bin belongs to an absolute fraction of the current track. Unheard
// sections stay blank, even across a seek, pause or width change.
const signal=document.createElement('canvas'),peaks=new Float32Array(448);
signal.id='signal';signal.setAttribute('aria-hidden','true');
$('.wave').prepend(signal);
let sampleKey='',drawKey='';
function resetSignal(){
 const key=external()?trackKey:'';
 if(sampleKey!==key){peaks.fill(0);sampleKey=key;drawKey='';signal.width=1}
 drawKey='';$('.wave').style.setProperty('--pulse','0px')
}
function appID(value){
 const key=String(value||'').toLowerCase().replace(/\.exe$/,'').replace(/[\s._-]/g,'');
 return ({'яндексмузыка':'yandexmusic',googlechrome:'chrome',microsoftedge:'msedge','медиаплеер':'musicui'})[key]||key
}
function showMeters({master,channels}){
 const source=external()?appID(state.media.source):'nova';
 let peak=null;
 for(const a of state.apps){
  if(appID(a.app)!==source||channels[a.key]==null)continue;
  peak=Math.max(peak||0,a.muted||a.volume<=0?0:channels[a.key])
 }
 for(const el of all('#master,[data-volume]')){
  const raw=el.id==='master'?master:channels[el.dataset.volume];
  const value=Math.round(100*Math.max(0,1+Math.log10(Math.min(1,raw||0.00001))/2.7));
  if(el._meter!==value){el._meter=value;el.style.setProperty('--meter',value+'%')}
 }
 const strength=playing()&&peak?Math.min(1,Math.sqrt(peak)*2):0;
 $('.wave').style.setProperty('--pulse',Math.round(strength*5)+'px');
 if(!external()||!playing()||!state.media.duration||peak===null||performance.now()<pendingSeek||$('#seek').matches(':active'))return;
 const bin=clamp(Math.floor(state.media.position/state.media.duration*peaks.length),0,peaks.length-1);
 if(peak>peaks[bin]){
  peaks[bin]=Math.min(1,peak);drawKey='';drawSignal()
 }
}
function drawSignal(){
 if(!$('.wave').matches(':hover,:focus-within'))return;
 const w=signal.clientWidth,h=signal.clientHeight,dpr=devicePixelRatio;
 const data=external()?peaks:songNow().wave;
 if(!w||!h||!data?.length)return;
 const count=Math.max(8,Math.min(94,Math.floor(w/5)));
 const ac=getComputedStyle(signal).getPropertyValue('--ac').trim();
 const key=[w,h,dpr,ac].join('/');
 if(key===drawKey)return;
 drawKey=key;
 signal.width=Math.round(w*dpr);signal.height=Math.round(h*dpr);
 const ctx=signal.getContext('2d');ctx.setTransform(dpr,0,0,dpr,0,0);
 const fade=ctx.createLinearGradient(0,0,0,h);
 fade.addColorStop(0,ac);fade.addColorStop(1,'transparent');
 ctx.fillStyle=fade;ctx.strokeStyle=ac;ctx.lineWidth=1;
 ctx.beginPath();ctx.moveTo(0,h);
 let x=0,y=h;
 for(let j=0;j<count;j++){
  const start=Math.floor(j*data.length/count),end=Math.floor((j+1)*data.length/count);
  let amp=0;
  for(let i=start;i<end;i++)amp+=external()?Math.min(1,Math.pow(data[i]*2,.6)):data[i]/100;
  const nx=(j+.5)*w/count,ny=h-(h-1)*amp/Math.max(1,end-start);
  ctx.quadraticCurveTo(x,y,(x+nx)/2,(y+ny)/2);
  x=nx;y=ny
 }
 ctx.quadraticCurveTo(x,y,w,h);ctx.stroke();ctx.fill()
}
$('.wave').addEventListener('pointerenter',drawSignal);
$('#seek').addEventListener('focus',drawSignal);
new ResizeObserver(drawSignal).observe(signal);
function showTrack(){
 let a=songNow();$('#title').textContent=a.t;$('#artist').textContent=a.u;
 resetSignal();cover();theme();pendingSeek=0;progress();
 if(mode==='local'){localCover();report()}
}
function syncPlayer(){
 const m=state.media;
 if(external()){
 const stamp=JSON.stringify([m.source,m.title,m.artist,m.duration]);
 if(stamp!==trackKey||extKey!==coverUrl||current!==-1){
 trackKey=stamp;extKey=coverUrl;current=-1;
 tracks[-1]={t:m.title||m.source,u:m.artist||m.source,url:coverUrl,custom:!!coverUrl,p:0,wave:null};
 post('local',{title:null});showTrack()
 }
 }else if(mode==='auto'&&(current!==-1||tracks[-1])){current=-1;delete tracks[-1];trackKey='';extKey='';showTrack()}
 progress()
}
function progress(){
 if(!playing())$('.wave').style.setProperty('--pulse','0px');
 const m=state.media,ext=external(),t=ext?m.position:mode==='local'?music.currentTime:0,d=ext?m.duration:mode==='local'?music.duration||0:0;
 const idle=!ext&&mode==='auto';
 shell.classList.toggle('emptyPlayer',idle);
 render($('#play'),I(idle?'add':playing()?'pause':'play'));$('#play').ariaLabel=idle?'Выбрать музыку':playing()?'Пауза':'Воспроизвести';
 for(const key of ['prev','play','next'])$('#'+key).disabled=ext?!m[key]:key!=='play'&&(idle||tracks.length<2);
 $('#seek').disabled=idle||!d||ext&&!m.seek;textAt('#total',fmt(d));
 if(performance.now()>=pendingSeek&&!$('#seek').matches(':active'))positionAt(t,d);
 if(ui.open&&page==='queue')refreshMusic();
}
function positionAt(t,d){
 const p=d?Math.min(1,t/d):0;textAt('#elapsed',fmt(t));$('.wave').style.setProperty('--part',(p*100)+'%');
 $('#seek').value=Math.round(p*1000);drawSignal();$('#seek').setAttribute('aria-valuetext',fmt(t)+' из '+fmt(d))
}
for(const cmd of ['play','next','prev'])$('#'+cmd).onclick=()=>control(cmd);
music.onended=()=>{if(mode==='local'&&current+1<tracks.length)change(current+1,true);else progress()};
music.onplay=music.onpause=music.ontimeupdate=music.ondurationchange=()=>{if(mode==='local'){progress();report()}};
$('#seek').oninput=e=>{
 const p=+e.target.value/1000,d=external()?state.media.duration:music.duration;
 if(external()){pendingSeek=performance.now()+650;post('seek',{value:d*p});positionAt(d*p,d)}
 else if(d)music.currentTime=d*p;
 else{change(current);music.addEventListener('loadedmetadata',()=>music.currentTime=music.duration*p,{once:true})}
};
$('#seek').onpointermove=e=>{let r=e.target.getBoundingClientRect(),p=Math.min(1,Math.max(0,(e.clientX-r.left)/r.width));textAt('#peek',fmt(p*(external()?state.media.duration:music.duration||0)));$('#peek').style.left=p*100+'%'};
$('.titles').onclick=()=>queue();
$('.titles').onkeydown=e=>{if(e.key==='Enter'||e.code==='Space'){e.preventDefault();e.stopPropagation();queue()}};
function paintRange(el,v){el.style.setProperty('--pos',v+'%')}
const lookup=id=>state.apps.find(a=>a.app===id)?.name||({'discord':'Discord','яндекс музыка':'Яндекс Музыка',spotify:'Spotify',steam:'Steam',teamspeak:'TeamSpeak'})[id]||id;
function rangeHTML(a){
 return '<div class="channel"><div class="line"><button data-mute="'+h(a.key)+'" title="'+h(a.name+' · '+a.device)+'">'+I(a.muted?'mute':/music|музыка|spotify|nova/i.test(a.app)?'music':/chrome|msedge|browser|firefox/i.test(a.app)?'globe':/valorant|cs2|game/i.test(a.app)?'game':'volume')+clip(a.name)+'<i></i></button></div><div class="fader"><input data-volume="'+h(a.key)+'" aria-label="Громкость · '+h(a.name)+'" type="range" min="0" max="100"><output></output></div></div>'
}
function levels(){
 const d=state.duck,apps=[...state.apps].sort((a,b)=>{const rank=a=>(state.pinned.includes(a.key)?state.pinned.indexOf(a.key):a.app==='system'?999:900)+(a.key.startsWith(state.device+'|')?0:1);return rank(a)-rank(b)});
 const quick=apps.filter((a,j)=>state.pinned.includes(a.key)||apps.findIndex(o=>o.app===a.app)===j).slice(0,3);
 const short=a=>({'яндекс музыка':'Музыка','yandex music':'Музыка','system':'Система',chrome:'Chrome',msedge:'Edge','valorant-win64-shipping':'VALORANT'})[a.app]||a.name;
 if(!$('#channels input:active'))render($('#channels'),quick.map(a=>rangeHTML({...a,name:short(a),muted:false})).join('')||'<button class="empty" data-action="audio">Открыть микшер Windows</button>');
 const master=$('#master');
 if(!master.matches(':active')&&(!master.until||performance.now()>master.until))master.value=pct(state.master);
 paintRange(master,state.muted?0:master.value);textAt('#masterV',(state.muted?0:master.value)+'%');render($('#mute'),I(state.muted?'mute':'volume'));
 $('#mute').title=state.muted?'Включить звук':'Выключить весь звук';
 $('#devices').title=(state.output||'Аудиоустройства')+' · Все приложения';
 all('[data-volume]').forEach(el=>{
 const a=state.apps.find(a=>a.key===el.dataset.volume);
 if(!a)return;
 const duck=d.active&&d.targets.includes(a.app);
 const row=el.closest('.channel');row.classList.toggle('ducking',duck);
 const b=row.querySelector('button');b.classList.toggle('live',!a.muted&&a.peak>.002);b.classList.toggle('silent',!!a.muted);b.ariaPressed=String(a.muted);
 if(!el.matches(':active')&&(!el.until||performance.now()>el.until))el.value=pct(a.volume);
 const v=a.muted?0:Math.round(el.value*(duck?(d.gain??d.amount/100):1));paintRange(el,v);if(el.nextElementSibling.textContent!==v+'%')el.nextElementSibling.textContent=v+'%'
 });
 $('#on').setAttribute('aria-checked',d.on);$('#auto').classList.toggle('disabled',!d.on);
 const names=(list,empty)=>list.length?h(lookup(list[0]))+(list.length>1?' +'+(list.length-1):''):empty;
 render($('#details'),'<span>'+names(d.sources,'Источник')+'</span>'+I('arrow')+'<span>'+names(d.targets,'Цель')+'</span><b>до '+d.amount+'%</b>');
 $('#details').title=d.sources.map(lookup).join(', ')+' → '+d.targets.map(lookup).join(', ');
 $('#test').disabled=!d.on;render($('#test'),d.active?I('wave')+'Тише':I('play')+'Проверить');
}
document.addEventListener('input',e=>{
 let el=e.target;if(el.id!=='master'&&el.dataset.volume===undefined)return;
 const key=el.dataset.volume||'',value=+el.value;
 el.until=performance.now()+450;paintRange(el,value);post('volume',{key,value});
 if(key)el.nextElementSibling.textContent=value+'%';else textAt('#masterV',value+'%')
});
$('#mute').onclick=()=>post('mute',{key:'',on:!state.muted});
$('#test').onclick=()=>post('test');
$('#on').onclick=()=>post('duck',{key:'enabled',on:!state.duck.on});
const gamesList=()=>items.filter(e=>e.game).sort((a,b)=>Number(pins.includes(b.id))-Number(pins.includes(a.id))).filter((e,i,all)=>all.findIndex(v=>v.key===e.key)===i),selectedGame=()=>gamesList().find(e=>e.key===(state.game?.key||cfg.game))||gamesList()[0];
const profileNames=()=>Object.keys(state.profiles).filter(k=>!k.startsWith('game/'));
function badge(e){
 if(e.tool)return '<i class="appbadge nativeIcon">'+({
 explorer:glyph('M2 7V5h7l3 3h10v12H2Z M2 11h20'),
 calc:glyph('M5 2h14v20H5Z M8 6h8 M8 11h1m3 0h1m3 0h.1 M8 15h1m3 0h1m3 0h.1 M8 18h1m3 0h4'),
 screen:glyph('M2 7h5l2-3h6l2 3h5v13H2Z M16 13a4 4 0 1 1-8 0 4 4 0 1 1 8 0'),
 notes:glyph('M4 3h16v12l-6 6H4z M14 21v-6h6 M8 8h8 M8 12h5'),
 bluetooth:glyph('M6 6l12 12-6 4V2l6 4L6 18')
 })[e.id]+'</i>';
 let src=pictures[e.id];
 return '<i class="appbadge '+(e.site&&!src?'web':'nativeIcon')+'">'+(e.site&&!src?I('globe'):src?'<img draggable="false" alt="" src="'+src+'">':h(e.name.slice(0,1).toUpperCase()))+'</i>'
}
function paintLaunch(){
 const row=$('.launchers');if(!row)return;
 const chosen=pins.map(id=>items.find(e=>e.id===id)).filter(Boolean);
 const visible=(chosen.length?chosen:[...gamesList(),...items.filter(e=>!e.game)].slice(0,4));
 render(row,visible.map(e=>'<button data-run="'+h(e.id)+'" title="'+h(e.name)+'">'+badge(e)+'<span>'+h(e.name)+'</span></button>').join('')+(visible.length<5?'<button data-action="launch"><i class="appbadge add">'+I('add')+'</i><span>Добавить</span></button>':''))
}
function paintGame(){
 const w=$('#w-game'),s=state.game,e=selectedGame(),manual=s&&!s.key;
 $('#endHidden').hidden=!!w||!s;if(!w)return;
 const name=manual?'Вручную':e?.name||'Добавить игру',id=manual?(state.settings.mix?'Игры':'off'):e?.profile||'game/'+e?.key;
 const art=!manual&&pictures[e?.id];
 const kind=art?'icon':manual?'none':/valorant/i.test(name)?'valorant':/counter-strike|cs2/i.test(name)?'cs':'night';
 if(w._art!==art||w.dataset.art!==kind){
  w._art=art;w.dataset.art=kind;
  w.style.setProperty('--game-icon',art?'url("'+art+'")':'none')
 }
 render(w,'<div class="whead"><button class="wtitle" data-action="games">'+I('game')+'Игровой режим</button><div class="wtools"><button class="sort" data-handle="move" title="Перетащить виджет" aria-label="Переместить виджет">'+I('sort')+'</button><button class="tool" data-action="games" title="Профили для игр">'+I('gear')+'</button><button class="gameSwitch" role="switch" aria-checked="'+!!s+'" aria-label="Игровой режим" data-action="manual"></button></div></div>'+
 '<div class="gameInfo"><button class="gameChoice" title="'+h(name)+'" data-action="games">'+clip(name)+I('down')+'</button>'+
 (s||state.profiles[id]?'<small>'+(s?'<time id="timer"></time>':'')+(state.profiles[id]?(s?' · ':'')+h('Профиль «'+(id.startsWith('game/')?'Личный':id)+'»'):'')+'</small>':'')+'</div><button class="startGame" data-action="'+(s?'manual':e?'runGame':'games')+'">'+I(s?'stop':'play')+(s?'Завершить':e?'Запустить':'Выбрать')+'</button>');
 if(s)textAt('#timer',fmt(s.seconds))
}
function paintProfiles(){
 const w=$('#w-profiles');if(!w)return;
 const names=profileNames(),active=names.find(k=>Object.entries(state.profiles[k]).every(([id,l])=>{let a=id?state.apps.find(a=>a.key===id):{volume:state.master,muted:state.muted};return a&&Math.abs(a.volume-l.Volume)<.006&&l.Muted===a.muted}));
 const list=names.slice(0,3);if(active&&!list.includes(active))list[2]=active;
 render(w,headWidget('profiles','head','profiles','Настроить и сохранить профили','mixer')+'<div class="presets">'+(list.map(k=>'<button data-mix="'+h(k)+'" title="'+h(k)+'" aria-pressed="'+(k===active)+'">'+I(/игр/i.test(k)?'game':/муз/i.test(k)?'music':'head')+'<span>'+h(k)+'</span></button>').join('')||'<button data-action="create">Сохранить микс</button>')+'<button aria-label="Сохранить текущий микс" title="Сохранить текущий микс" data-action="create">'+I('add')+'</button></div>')
}
const metrics=['CPU','GPU','RAM'];
function drawStats(){
 metrics.forEach((name,i)=>{
 const values=state.stats.slice(-38).map(a=>a[i]),val=values.at(-1),s=val>=0?val+'%':'—';
 textAt('#num'+i,s);textAt('#value'+i,s);
 const arr=values.filter(x=>x>=0);
 for(const large of [false,true])render($('#'+(large?'graph':'chart')+i),arr.length>1?plot(arr,i,large):'')
 })
}
function buildDesk(){
 const ids=desk.order.filter(k=>!desk.hidden.includes(k));
 rack.innerHTML=ids.map(id=>'<section class="widget" id="w-'+id+'" data-kind="'+id+'"></section>').join('');
 $('.workspace').classList.toggle('alone',!ids.length);
 if($('#w-launch'))$('#w-launch').innerHTML=headWidget('launch','grid','launch','Библиотека и ссылки','add')+'<div class="launchers"></div>';
 if($('#w-system'))$('#w-system').innerHTML=headWidget('system','chart','system','Подробнее','right')+'<div class="stats">'+metrics.map((n,j)=>'<button data-action="system"><span>'+n+'<b id="num'+j+'"></b></span><i id="chart'+j+'"></i></button>').join('')+'</div>';
 paintGame();paintProfiles();paintLaunch();drawStats();keep();mountDesk()
}
const endHidden=document.createElement('button');endHidden.id='endHidden';endHidden.hidden=true;
endHidden.title='Завершить сеанс';endHidden.innerHTML=I('stop')+'Завершить сеанс';endHidden.onclick=()=>post('manual');$('.under').append(endHidden);
fold();showTrack();

