
const button=(action,text,icon='right',cls='secondary')=>'<button class="'+cls+'" data-action="'+action+'">'+(I(icon)||'')+h(text)+'</button>';
const pick=(label,key,on,attr='setting')=>'<div class="setting"><span>'+h(label)+'</span><button role="switch" class="gameSwitch" aria-label="'+h(label)+'" aria-checked="'+!!on+'" data-'+attr+'="'+h(key)+'"></button></div>';
const options=(pairs,key)=>pairs.map(([v,t])=>'<option value="'+h(v)+'" '+(key===v?'selected':'')+'>'+h(t)+'</option>').join('');
const toggle=(key,name)=>pick(name,key,state.settings[key]);
const group=(key,label)=>'<h3>'+label+'</h3><div class="picks">'+[...new Set([...state.apps.map(a=>a.app),...state.duck.extra,...state.duck.sources,...state.duck.targets,'discord','teamspeak','steam','яндекс музыка','spotify'])].map(a=>'<button class="pick" data-group="'+key+'" data-app="'+h(a)+'" aria-pressed="'+state.duck[key].includes(a)+'">'+I('check')+h(lookup(a))+'</button>').join('')+'</div>';
function duckPanel(){
 const d=state.duck;
 const slider=(k,label,min,max,step)=>'<label>'+label+'<output id="'+k+'V"></output><input type="range" min="'+min+'" max="'+max+'" step="'+step+'" value="'+d[k]+'" data-duck="'+k+'"></label>';
 openDesk('duck','Автоприглушение',pick('Включить','enabled',d.on,'ducken')+'<p>Реагирует на звук приложений, включая уведомления. Микрофон не используется.</p>'+group('sources','Где говорят')+group('targets','Что приглушить')+button('pickDuck','Добавить программу','add')+
 '<div class="adjust">'+slider('amount','Оставить от громкости',0,100,1)+slider('hold','Ждать после речи',10,50,1)+slider('release','Плавно вернуть за',100,3000,50)+'</div><p id="example"></p>'+button('checkDuck','Проверить на 2 секунды','play','primary'));
 refreshDuck();
 all('[data-duck]').forEach(el=>{el.oninput=()=>{post('duck',{key:el.dataset.duck,value:+el.value});showAmount()}});showAmount()
}
function showAmount(){
 all('[data-duck]').forEach(el=>{const key=el.dataset.duck;textAt('#'+key+'V',key==='amount'?el.value+'%':Number(el.value/(key==='hold'?10:1000)).toLocaleString('ru')+' с')});
 const a=state.apps.find(a=>state.duck.targets.includes(a.app));
 textAt('#example',a?a.name+'  ·  '+pct(a.volume)+'% → '+Math.round(a.volume*+$('[data-duck=amount]').value)+'%':'Запусти звук в одном из выбранных приложений для проверки.')
}
function refreshDuck(){
 const d=state.duck;
 all('[data-group]').forEach(b=>b.ariaPressed=String(d[b.dataset.group].includes(b.dataset.app)));
 $('[data-ducken]').setAttribute('aria-checked',d.on);showAmount()
}
function audioPanel(){
 openDesk('audio','Микшер Windows','<h3>Устройство вывода</h3><select class="field" id="output">'+options(state.outputs,state.device)+'</select><p>Клик по имени выключает звук. Звезда закрепляет канал.</p><div id="allChannels"></div><small>'+h(state.error)+'</small>'+button('duck','Автоприглушение','wave'));
 $('#output').onchange=e=>post('output',{key:e.target.value});refreshAudio();levels()
}
function refreshAudio(){
 if($('#allChannels input:active'))return;
 const groups=new Map();
 for(const a of state.apps){
  const key=a.key.split('|')[0];
  if(!groups.has(key))groups.set(key,[]);
  groups.get(key).push(a)
 }
 const star=glyph('M12 2l3 6.4 7 1-5 5 1.2 7L12 18l-6.2 3.4 1.2-7-5-5 7-1z');
 const row=a=>'<div class="mixrow">'+rangeHTML({...a,muted:false})+'<button data-mixpin="'+h(a.key)+'" class="tool" aria-label="Закрепить" aria-pressed="'+state.pinned.includes(a.key)+'">'+star+'</button></div>';
 const opened=all('#allChannels details[open]').map(el=>el.dataset.device);
 const active=state.device||groups.keys().next().value;
 const html=(groups.get(active)||[]).map(row).join('')+[...groups].filter(([k])=>k!==active).map(([k,apps])=>'<details data-device="'+h(k)+'"><summary>'+h(apps[0].device)+' · '+apps.length+'</summary>'+apps.map(row).join('')+'</details>').join('');
 render($('#allChannels'),html||'<p>Запусти музыку или игру, чтобы увидеть каналы.</p>');
 all('#allChannels details').forEach(el=>{if(opened.includes(el.dataset.device))el.open=true});
}
let lastLocal=0;
function queue(){
 openDesk('queue','Музыка',
 '<select id="sources" class="field" aria-label="Источник музыки"></select>'+
 '<div id="musicNow"><i id="nowArt"></i><div class="nowText"><strong id="nowTitle"></strong><span id="nowArtist"></span></div>'+
 ['prev','play','next'].map(k=>'<button data-transport="'+k+'"></button>').join('')+'</div>'+
 '<div id="sourceLink"></div><div class="picks" id="modes"></div>'+
 '<label id="sleepRow">Таймер сна<select class="field" id="sleep">'+options([[0,'Выключен'],[15,'15 мин'],[30,'30 мин'],[60,'1 час']],0)+'</select></label>'+
 '<small id="musicHint"></small><div id="queue"></div>'+button('load','Добавить аудиофайлы','add'));
 $('#sources').onchange=e=>{
  const value=e.target.value;
  if(value==='local'){change(lastLocal,true);return}
  if(mode==='local'){lastLocal=current;music.pause();mode='auto';post('local',{title:null})}
  post('source',{value:value==='auto'?null:+value});syncPlayer()
 };
 $('#sleep').onchange=e=>{post('sleep',{value:+e.target.value});e.target.value='0'};
 for(const b of all('[data-transport]'))b.onclick=()=>control(b.dataset.transport);
 refreshMusic();placePanel(false)
}
function refreshMusic(){
 if(page!=='queue'||!ui.open||!$('#sources'))return;
 const m=state.media,local=mode==='local',ext=external(),song=songNow();
 const sources=[['auto','Автоматически'],...m.sources.map((v,i)=>[i,v])];
 if(tracks.length)sources.push(['local','Мои файлы · '+tracks.length]);
 render($('#sources'),options(sources,local?'local':m.selected??'auto'));
 $('#musicNow').hidden=!ext&&!local;
 const art=$('#nowArt');
 if(art._url!==song.url){
  art._url=song.url;
  if(song.url){const img=new Image();img.alt='';img.src=song.url;art.replaceChildren(img)}
  else art.innerHTML=I('music')
 }
 textAt('#nowTitle',song.t);textAt('#nowArtist',[song.u,ext&&song.u!==m.source?m.source:''].filter(Boolean).join(' · '));
 for(const b of all('[data-transport]')){
  const k=b.dataset.transport,original=$('#'+k);
  b.disabled=original.disabled;b.ariaLabel=b.title=original.ariaLabel;render(b,I(k==='play'&&playing()?'pause':k))
 }
 const source=ext&&appID(m.source),app=source&&items.find(a=>!a.site&&!a.tool&&appID(a.name)===source);
 render($('#sourceLink'),app?'<button class="secondary" data-run="'+h(app.id)+'">'+I('expand')+h(source==='yandexmusic'?'Открыть Яндекс Музыку':'Открыть '+app.name)+'</button>':'');
 render($('#modes'),ext?(m.shuffle?button('shuffle',m.shuffled?'Вперемешку ✓':'Вперемешку','','pick'):'')+(m.repeat?button('repeat',['Без повтора','Повтор списка','Один трек'][m.loop]||'Повтор','','pick'):''):'');
 $('#sleepRow').hidden=!ext;
 const timer=$('#sleep');
 textAt('#sleep option',m.sleep?'Отключить · '+fmt(m.sleep):'Выключен');
 textAt('#musicHint',local?'Мои файлы · '+(current+1)+' из '+tracks.length+' · до выхода из NOVA':m.error||(ext?(source==='yandexmusic'?'Очередь треков открывается в плеере Яндекс Музыки.':'Следующие треки доступны в самом плеере.'):'Включи музыку в приложении или добавь свои файлы.'));
 const list=$('#queue');
 if(list.childElementCount!==(local?tracks.length:0)){
  list.replaceChildren();
  if(local)tracks.forEach((t,i)=>{
   const b=document.createElement('button');b.dataset.track=i;b.title=t.t;
   b.innerHTML='<span>'+h(t.t)+'</span><i></i>';list.append(b)
  })
 }
 for(const b of list.children){
  const active=current===+b.dataset.track;
  if(b.ariaPressed!==String(active)){b.ariaPressed=String(active);if(active)b.scrollIntoView({block:'nearest'})}
  render(b.lastChild,I(active&&playing()?'pause':'play'))
 }
}
function more(){
 const backup=under.hidden?[]:['squares','spreadDesk','showGrid','snap','undo','redo','lock'].filter(k=>!$('#'+k).offsetWidth);
 const shortcuts=backup.map(k=>{const el=$('#'+k);return '<button class="secondary" data-shortcut="'+k+'" '+(el.disabled?'disabled':'')+'>'+h(el.title)+'</button>'}).join('');
 openDesk('more','Другие действия','<div class="moreRows">'+button('mini','Свернуть в островок','fold')+button('monitor','Перенести на другой монитор','expand')+button('hideNova','Скрыть NOVA','down')+button('help','Справка и клавиши','list')+shortcuts+(!under.hidden&&!$('#step').offsetWidth?'<label>Шаг сетки<select class="field" data-gridstep>'+$('#step').innerHTML+'</select></label>':'')+'</div>');
 for(const b of all('[data-shortcut]'))b.onclick=()=>{ui.close();$('#'+b.dataset.shortcut).click()};
 const field=$('[data-gridstep]');
 if(field){field.value=String(prefs.step);field.onchange=()=>$('#step').onchange({target:field})}
}
let settingsTab=0;
function updateStatus(){
 const el=$('#checkUpdate');if(!el)return;
 const s=state.settings;
 el.disabled=!!s.busy;
 el.textContent=s.ready?'Установить и перезапустить':s.busy?'Проверяю…':'Проверить обновления';
 textAt('#updateStatus',s.update||'Обновления из GitHub Releases');
 el.onclick=()=>post(state.settings.ready?'installUpdate':'checkUpdate')
}
function settings(tab=settingsTab){
 settingsTab=tab;
 const tabs='<div class="tabs">'+['Общие','Островок','Клавиши','Версия'].map((name,i)=>'<button data-tab="'+i+'" aria-pressed="'+(i===tab)+'">'+name+'</button>').join('')+'</div>';
 const body=[
  pick('Панель виджетов · T','visible',!under.hidden,'toolbar')+toggle('startup','Автозапуск в трее с Windows')+toggle('top','Поверх других окон')+toggle('motion','Плавные анимации')+toggle('art','HD-обложки из кэша Яндекс Музыки')+button('monitor','Перенести на другой монитор','expand')+'<div class="toolset">'+button('audio','Микшер','head')+button('games','Игры','game')+'</div>',
  toggle('island','Показывать островок')+toggle('wheel','Громкость колёсиком')+toggle('hide','Скрывать в играх')+'<p>Перетаскивай островок мышью между мониторами.</p>'+button('follow',state.settings.follow?'Следует за окном NOVA':'Вернуть на монитор NOVA','expand'),
  '<h3>Открыть NOVA</h3><select class="field" id="hotkey">'+options([[0,'Ctrl + Alt + Space'],[1,'Ctrl + Alt + N'],[2,'Ctrl + Shift + Space']],state.settings.hotkey)+'</select>'+[['Островок','Ctrl + Alt + I'],['Запуск','Ctrl + Alt + K'],['Игровой режим','Ctrl + Alt + G'],['Панель виджетов','T'],['Сетка','G'],['Привязка','S']].map(([label,key])=>'<div class="setting">'+label+'<kbd>'+key+'</kbd></div>').join(''),
  toggle('updates','Автообновления')+'<p>Проверять GitHub раз в сутки. Новая версия загрузится в фоне и установится при выходе из NOVA.</p><h3 id="updateStatus"></h3><button class="primary" id="checkUpdate"></button>'
 ][tab];
 openDesk('settings','Настройки NOVA',tabs+body+'<div class="foot"><span>NOVA 8.2.2</span>'+button('quit','Выйти из NOVA','close','exit')+'</div>');
 updateStatus();
 all('[data-tab]').forEach(el=>el.onclick=()=>settings(+el.dataset.tab));
 if($('#hotkey'))$('#hotkey').onchange=e=>post('setting',{key:'hotkey',value:+e.target.value})
}
const iconQueue=new Set();
const iconWatch=new IntersectionObserver(entries=>{
 const ids=[];
 for(const entry of entries){
  const id=entry.target.dataset.run;
  if(entry.isIntersecting&&id&&!pictures[id]&&!iconQueue.has(id)&&entry.target.isConnected){
   iconQueue.add(id);ids.push(id)
  }
 }
 while(ids.length)post('icons',{ids:ids.splice(0,48)})
},{root:content,rootMargin:'140px'});
function library(){
 openDesk('launch','Быстрый запуск','<div class="searchBlock"><input class="field" type="search"  id="search" placeholder="Поиск программ и игр" aria-label="Поиск программ и игр"><div class="toolset">'+button('pick','Программа','add')+button('site','Сайт','globe')+button('rescan','Обновить','list')+'</div></div><div class="liblist" id="apps"></div>');
 $('#search').oninput=fillLibrary;fillLibrary();$('#search').focus()
}
function fillLibrary(){
 const q=$('#search').value.toLowerCase();
 iconWatch.disconnect();
 render($('#apps'),[...items].filter(e=>e.name.toLowerCase().includes(q)).sort((a,b)=>(pins.indexOf(a.id)+1||Infinity)-(pins.indexOf(b.id)+1||Infinity)).map(e=>'<div class="librow"><button class="libname" title="Запустить" data-run="'+h(e.id)+'">'+badge(e)+clip(e.name)+'</button>'+(e.site?'<button class="tool" title="Удалить ссылку" data-remove="'+h(e.id)+'">'+I('close')+'</button>':'')+'<button class="tool" title="Закрепить или убрать" data-pin="'+h(e.id)+'" aria-pressed="'+pins.includes(e.id)+'">'+I(pins.includes(e.id)?'check':'add')+'</button></div>').join('')||'<p>Нет совпадений</p>')
 all('#apps .libname[data-run]').forEach(b=>{if(b.dataset.run.startsWith('app:'))iconWatch.observe(b)})
}
function site(){
 openDesk('site','Добавить сайт','<form id="site"><input class="field" id="siteName" required maxlength="45" placeholder="Название"><input class="field" required id="siteURL" type="url" placeholder="https://"><button class="primary">Закрепить</button></form>');
 $('#site').onsubmit=e=>{e.preventDefault();const url=new URL($('#siteURL').value);if(!['http:','https:'].includes(url.protocol)||!$('#siteName').value.trim())return tip('Укажи название и адрес сайта');post('addsite',{key:$('#siteName').value,url:url.href});library()}
}
function profiles(){
 openDesk('profiles','Профили звука','<p>Сохрани уровни и отключённые каналы. Клик по профилю применяет микс, карандаш открывает редактор.</p><div class="liblist">'+profileNames().map(k=>'<div class="librow"><button class="libname" data-mix="'+h(k)+'">'+I('head')+clip(k)+'</button><button class="tool" data-edit="'+h(k)+'" title="Редактировать">'+I('edit')+'</button></div>').join('')+'</div>'+button('create','Сохранить текущий микс','add','primary')+(state.undo?button('undoMix','Вернуть предыдущий микс','prev'):'')+button('games','Привязать к игре','game'))
}
function editor(key=''){
 const old=state.profiles[key],personal=key.startsWith('game/');
 const apps=[{name:'Общая громкость',volume:state.master,muted:state.muted,key:'',device:state.output},...state.apps];
 const rows=[...new Set([...apps.map(a=>a.key),...Object.keys(old||{})])].map(k=>{
 const a=apps.find(a=>a.key===k),l=old?.[k];
 return {key:k,name:a?.name||lookup(k.split('|').at(-1)),device:a?.device||'Сейчас не запущено',volume:pct(l?.Volume??a.volume),muted:l?.Muted??a.muted,active:!old||!!l}
 });
 openDesk('edit',personal?'Личный микс игры':old?'Изменить профиль':'Новый профиль',(personal?'':'<input id="pname" class="field" placeholder="Название профиля" value="'+h(key)+'" maxlength="40" '+(old?'readonly':'')+'>')+'<p>Отметь нужные каналы. Остальные останутся без изменений.</p>'+rows.map((r,j)=>'<div class="editing"><div class="setting"><label><input type="checkbox" data-row="'+j+'" '+(r.active?'checked':'')+'>'+h(r.name)+'</label><button class="tool" data-silent="'+j+'">'+I(r.muted?'mute':'volume')+'</button></div><small>'+h(r.device)+'</small><div class="fader"><input type="range" data-level="'+j+'" value="'+r.volume+'" min="0" max="100"><output>'+r.volume+'%</output></div></div>').join('')+'<button id="saveMix" class="primary">Сохранить</button>'+(old?'<button id="delMix" class="secondary">Удалить профиль</button>':''));
 all('[data-level]').forEach(el=>{paintRange(el,el.value);el.oninput=()=>{paintRange(el,el.value);el.nextElementSibling.textContent=el.value+'%';rows[+el.dataset.level].volume=+el.value;$('[data-row="'+el.dataset.level+'"]').checked=true}});
 all('[data-silent]').forEach(el=>el.onclick=()=>{let r=rows[+el.dataset.silent];r.muted=!r.muted;el.innerHTML=I(r.muted?'mute':'volume');$('[data-row="'+el.dataset.silent+'"]').checked=true});
 $('#saveMix').onclick=()=>{
 const name=personal?key:$('#pname').value.trim();
 if(!name||!personal&&(/^game\//.test(name)||['off','__proto__','constructor'].includes(name)))return tip('Укажи другое название');
 if(!old&&Object.hasOwn(state.profiles,name))return tip('Этот профиль уже существует');
 const mix=Object.fromEntries(rows.filter((r,i)=>$('[data-row="'+i+'"]').checked).map(r=>[r.key,{Volume:r.volume/100,Muted:r.muted}]));
 if(!Object.keys(mix).length)return tip('Выбери хотя бы один канал');
 post('save',{key:name,mix});if(personal){let e=gamesList().find(e=>'game/'+e.key===key);if(e)post('rule',{key:e.id,profile:''})}ui.close()
 };
 if(old)$('#delMix').onclick=e=>{if(e.target.dataset.ready){post('delete',{key});ui.close()}else{e.target.dataset.ready='1';e.target.textContent='Подтвердить удаление'}}
}
function gamePage(){
 const list=gamesList(),g=list.find(e=>e.key===cfg.game)||selectedGame();
 openDesk('games','Игровой режим',toggle('auto','Включать при запуске игр')+toggle('mix','Профиль «Игры» в ручном режиме')+
 '<p>После выхода из игры громкость восстановится.</p>'+
 (g?'<h3>Игра</h3><select class="field" id="gselect">'+options(list.map(e=>[e.id,e.name]),g.id)+'</select>'+pick('Отслеживать эту игру',g.id,g.enabled,'watch')+'<h3>Профиль звука</h3><select class="field" id="gprofile">'+options([['off','Не менять звук'],['',state.profiles['game/'+g.key]?'Личный профиль':'Личный · ещё не настроен'],...profileNames().map(k=>[k,k])],g.profile)+'</select>'+button('personal','Настроить личный микс','mixer')+'<details><summary>Процесс игры</summary><p>Для игры с лаунчером укажи имя игрового процесса. Пустое поле вернёт автоматический выбор.</p><input class="field" id="process" placeholder="'+h(g.process||'Автоматически')+'"><button id="procSave" class="secondary">Сохранить процесс</button></details><button class="primary" data-run="'+h(g.id)+'">'+I('play')+'Запустить</button>':'<p>Добавь исполняемый файл или ярлык игры.</p>')+button('pickGame','Добавить игру','add'));
 if(!g)return;
 $('#gselect').onchange=e=>{cfg.game=list.find(a=>a.id===e.target.value).key;save();paintGame();gamePage()};
 $('#gprofile').onchange=e=>post('rule',{key:g.id,profile:e.target.value});
 $('#procSave').onclick=()=>{post('rule',{key:g.id,process:$('#process').value});ui.close()};
 $('[data-action=personal]').onclick=()=>editor('game/'+g.key)
}
function statsPage(){
 openDesk('stats','Система','<p>Показания Windows за последние 38 секунд. Если счётчик недоступен, появится прочерк.</p>'+['Процессор · CPU','Видеокарта · GPU','Память · RAM'].map((l,i)=>'<div class="statDetail">'+l+'<b id="value'+i+'"></b><div id="graph'+i+'"></div></div>').join('')+button('taskmgr','Диспетчер задач','chart','primary'));drawStats()
}

const actions={
 more,mini:()=>{ui.close();post('mini')},hideNova:()=>{ui.close();post('hide')},
 launch:library,profiles,games:gamePage,system:statsPage,settings,audio:audioPanel,duck:duckPanel,queue,theme:()=>{openDesk('theme','Оформление','');palettePanel()},
 help:()=>openDesk('help','Как пользоваться NOVA','<h3>Музыка</h3><p>Нажми на название трека или открой «Музыку» на нижней панели. Нажми на шкалу для перемотки, если её поддерживает приложение. Наведи курсор на шкалу, чтобы увидеть волну. Для внешних плееров рисунок заполняется во время прослушивания.</p><h3>Микшер</h3><p>Наушники открывают устройства и все каналы. Клик по приложению отключает его звук.</p><h3>Раскладка</h3><p>Тяни за фон или точки. Меняй размер за край, дважды нажми на нижний правый угол для квадрата. В «Виджетах» можно отделить микшер и автоприглушение.</p><p>T · Скрыть или вернуть панель виджетов<br>G · Сетка<br>S · Привязка<br>Alt · Без привязки<br>Ctrl + Z · Отменить<br>Ctrl + K · Запуск<br>Пробел · Пауза</p>'+button('settings','Настройки','gear')),
 create:()=>editor(),done:()=>ui.close(),load:()=>$('#files').click(),site,manual:()=>post('manual'),
 runGame:()=>{const e=selectedGame();if(e)post('run',{key:e.id})},
 pickDuck:()=>post('duck',{key:'pick'}),checkDuck:()=>{if(!state.duck.on)post('duck',{key:'enabled',on:true});post('test');ui.close()},
 follow:()=>{post('setting',{key:'follow'});ui.close()},stopSleep:()=>{post('sleep',{value:0});ui.close()},
 pick:()=>post('pick'),pickGame:()=>post('pick',{on:true}),rescan:()=>post('rescan'),undoMix:()=>{post('undo');ui.close()},
 monitor:()=>post('monitor'),quit:()=>post('quit'),taskmgr:()=>post('taskmgr'),shuffle:()=>post('shuffle'),repeat:()=>post('repeat')
};
$('#manage').onclick=()=>manage();
document.addEventListener('click',e=>{
 const b=e.target.closest('button');if(!b||b.disabled)return;
 const d=b.dataset,on=b.getAttribute('aria-checked')!=='true';
 if(d.action||d.panel)actions[d.action||d.panel]?.();
 if(d.run){post('run',{key:d.run});ui.close()}
 if(d.pin)post('pin',{key:d.pin});
 if(d.remove)post('removeSite',{key:d.remove});
 if(d.mixpin)post('mixpin',{key:d.mixpin});
 if(d.mix){post('profile',{key:d.mix});ui.close()}
 if(d.edit)editor(d.edit);
 if(d.toolbar)displayToolbar(under.hidden);
 if(d.setting)post('setting',{key:d.setting,on});
 if(d.watch)post('rule',{key:d.watch,on});
 if(d.mute)post('mute',{key:d.mute,on:!state.apps.find(a=>a.key===d.mute)?.muted});
 if(d.group)post('duck',{key:d.group,app:d.app});
 if(d.ducken)post('duck',{key:'enabled',on});
 if(d.track!==undefined){const i=+d.track;if(i===current)control('play');else change(i,true);refreshMusic()}
});
ui.addEventListener('close',()=>{if(!ui.open)page=''});
document.addEventListener('keydown',e=>{
 if(e.key==='Escape'&&ui.open&&!e.defaultPrevented){e.preventDefault();ui.close();return}
 if(e.defaultPrevented)return;
 if(e.ctrlKey&&e.code==='KeyK'){e.preventDefault();library();return}
 if(ui.open||e.target.matches('input,select,textarea,button'))return;
 if(e.code==='Space'){e.preventDefault();if(!e.repeat)control('play')}
 if(e.key==='Escape')post('hide')
});
document.addEventListener('wheel',e=>{
 const row=e.target.closest('.launchers');if(!row||row.scrollWidth<=row.clientWidth)return;e.preventDefault();row.scrollBy({left:Math.sign(e.deltaY)*row.clientWidth*.65,behavior:'smooth'})
},{passive:false});
window.chrome?.webview?.addEventListener('message',e=>window.receive(...e.data));
window.receive=function(kind,v){
 if(kind==='meter'){showMeters(v);return}
 if(kind==='state'&&'artwork' in v){coverUrl=v.artwork||'';delete v.artwork}
 if(kind==='tip'){tip(v);return}
 if(kind==='control'){control(v);return}
 if(kind==='toolbar'){displayToolbar(true);return}
 if(kind==='page'){actions[v]?.();return}
 if(kind==='library'||kind==='icons'){
 if(kind==='library'){
 const added=items.length?v.items.find(e=>e.game&&!items.some(old=>old.game&&old.id===e.id)):null;
 if(added&&page==='games'){cfg.game=added.key;save()}
 items=v.items.concat(Object.keys(v.sites).map(id=>({id,site:true,name:id.slice(5)})));
 pins=[...items.filter(e=>e.pin!=null).map(e=>[e.pin,e.id]),...v.pins.map((id,i)=>[i,id]).filter(([,id])=>id.startsWith('site:'))].sort((a,b)=>a[0]-b[0]).map(a=>a[1]);
 if(ui.open&&page==='games')gamePage()
 }else pictures=v;
 paintLaunch();paintGame();if(ui.open&&page==='queue')refreshMusic();if(ui.open&&page==='launch')fillLibrary();return
 }
 const prev=state;state=v;
 if(ui.open&&page==='games'&&JSON.stringify(prev.profiles)!==JSON.stringify(v.profiles))gamePage();
 root.classList.toggle('still',!v.settings.motion);
 if(ui.open){
 if(page==='duck'){if(JSON.stringify(prev.duck.extra)!==JSON.stringify(v.duck.extra))duckPanel();else refreshDuck()}
 if(page==='audio'){if(prev.device!==v.device||JSON.stringify(prev.outputs)!==JSON.stringify(v.outputs))audioPanel();else refreshAudio()}
 if(page==='settings')updateStatus();
 all('[data-setting]').forEach(b=>b.setAttribute('aria-checked',!!state.settings[b.dataset.setting]))
 }
 if(v.media.error&&prev.media.error!==v.media.error)tip(v.media.error);
 if(v.error&&prev.error!==v.error)tip(v.error);
 syncPlayer();levels();paintGame();paintProfiles();drawStats()
};

