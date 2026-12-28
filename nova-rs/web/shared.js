const $=s=>document.querySelector(s),all=s=>[...document.querySelectorAll(s)],I=k=>icons[k],fmt=t=>Math.floor((t||0)/60)+':'+String(Math.floor((t||0)%60)).padStart(2,'0'),h=s=>String(s).replace(/[&<>"']/g,x=>'&#'+x.charCodeAt(0)+';')
const ui=$('#dialog'),content=$('#contents'),root=document.documentElement;
all('[data-icon]').forEach(n=>n.innerHTML=I(n.dataset.icon));
let toastT;
function tip(t){if(ui.open){let box=$("#panelTip")||ui.appendChild(document.createElement("div"));box.id="panelTip";box.textContent=t;clearTimeout(toastT);toastT=setTimeout(()=>box.remove(),2600);return}$('#toast').textContent=t;$('#toast').classList.add('visible');clearTimeout(toastT);toastT=setTimeout(()=>$('#toast').classList.remove('visible'),2300)}
const src=clips.map(([path])=>path);
const tracks=[['Night Drive','Pulse District',0,0],['Stillwater','Mountain Air',1,1],['Frostline','Quiet Atlas',2,2],['Afterglow','Northern Echo',3,3]].map(([t,u,p,id],i)=>({t,u,p,id,audio:src[i],wave:clips[i][1],url:scene(p,id).slice(5,-2)}));
function folding(){cfg.fold=!cfg.fold;fold();save()}
function fold(){$('#fold').setAttribute('aria-expanded',!cfg.fold);$('#sliders').classList.toggle('folded',cfg.fold);$('#channels').inert=cfg.fold}
$('#fold').onclick=folding;
async function readWave(song){
 const ctx=new OfflineAudioContext(1,1,16000);
 const buf=await ctx.decodeAudioData(await song.file.arrayBuffer());
 const samples=buf.getChannelData(0),part=Math.floor(samples.length/110);
 if(part<1)return;
 let v=Array.from({length:110},(_,i)=>{let rms=0;for(let j=i*part;j<(i+1)*part;j+=5)rms+=samples[j]**2;return Math.sqrt(rms)});
 const max=Math.max(.001,...v);song.wave=v.map(n=>Math.round(10+85*n/max));
 if(tracks[current]===song){drawKey='';drawSignal()}
}
let coverGeneration=0;
function cover(){
 const revision=++coverGeneration,song=tracks[current],box=$('#cover');
 const clear=()=>{if(revision===coverGeneration){box.replaceChildren();box.classList.add('unavailable')}};
 if(!song.url){clear();return}
 const img=new Image();img.alt='';
 img.onload=()=>{
 if(revision!==coverGeneration||tracks[current]!==song||img.src!==song.url)return;
 box.classList.remove('unavailable');
 const old=all('#cover img');
 img.classList.toggle('album',!!song.custom&&!song.url.startsWith('blob:'));
 if(img.classList.contains('album')){
 const ambient=img.cloneNode();ambient.className='ambient ready';$('#cover').appendChild(ambient);
 img.style.setProperty('--native-size',Math.round(img.naturalWidth/window.devicePixelRatio)+'px');
 }
 $('#cover').appendChild(img);
 requestAnimationFrame(()=>requestAnimationFrame(()=>img.classList.add('ready')));
 setTimeout(()=>old.forEach(n=>n.remove()),520);
 if(song.custom)extract(img,song)
 };
 img.onerror=()=>{clear();if(current!==-1)tip('Не удалось открыть обложку')};
 img.src=song.url
}
function extract(img,song){
 const c=document.createElement('canvas');c.width=c.height=44;const ctx=c.getContext('2d');ctx.drawImage(img,0,0,44,44);
 const data=ctx.getImageData(0,0,44,44).data;let bins=Array.from({length:24},()=>[0,0,0,0]);
 for(let j=0;j<data.length;j+=4){
 const [r,g,b]=data.slice(j,j+3),v=Math.max(r,g,b),s=v-Math.min(r,g,b);if(s<20||v<42||data[j+3]<120)continue;
 const hue=(Math.atan2(1.732*(g-b),2*r-g-b)+Math.PI)*24/(Math.PI*2),bin=bins[Math.floor(hue)%24],w=s*s;
 bin[0]+=w;bin[1]+=w*r;bin[2]+=w*g;bin[3]+=w*b
 }
 const [w,...rgb]=bins.sort((a,b)=>b[0]-a[0])[0];
 const color=w?'#'+rgb.map(v=>Math.round(v/w).toString(16).padStart(2,'0')).join(''):'#acbed1';
 song.dynamic=['Из обложки',mix(color,'#ffffff',.54),mix(color,'#0c0d11',.91),mix(color,'#17151e',.69),color];theme()
}
function theme(){
 const t=tracks[current],p=cfg.theme===-1?(t.dynamic||palettes[t.p]):palettes[cfg.theme];
 const [,ac,d,k,m]=p;
 Object.entries({ac,ink:d,base:mix(d,'#0e0e12',.42),plate:mix(d,k,.42),glow:mix(k,m,.31),rim:mix(k,d,.53)}).forEach(([name,v])=>root.style.setProperty('--'+name,v));
 $('#sky').style.backgroundImage=t.url?'url("'+t.url+'")':'none';
 $('#shell').style.setProperty('--art',t.url?'url("'+t.url+'")':'none')
}

$('#close').onclick=()=>ui.close();
ui.onclick=e=>{if(e.target===ui){let r=ui.getBoundingClientRect();if(e.clientX<r.left||e.clientX>r.right||e.clientY<r.top||e.clientY>r.bottom)ui.close()}};
$('#files').onchange=e=>{
 const files=Array.from(e.target.files).filter(f=>!f.type||music.canPlayType(f.type));if(!files.length){tip('Этот формат не поддерживается');return}
 let start=tracks.length;
 files.forEach((file,n)=>{let {p,id,url}=tracks[(start+n)%4];tracks.push({t:file.name.replace(/\.[^.]+$/,''),u:'На этом устройстве',p,id,url,audio:URL.createObjectURL(file),file,wave:Array(110).fill(22)})});
 e.target.value='';ui.close();change(start,true)
};
$('#photo').onchange=e=>{const file=e.target.files[0];if(!file)return;
 const t=tracks[current],img=new Image(),url=URL.createObjectURL(file);
 img.onload=()=>{if(t.custom)URL.revokeObjectURL(t.url);t.custom=true;t.url=url;cfg.theme=-1;save();ui.close();cover();theme()};
 img.onerror=()=>{URL.revokeObjectURL(url);ui.close();tip('Не удалось открыть изображение')};
 img.src=url;e.target.value=''
};

function palettePanel(){const name="theme";
 if(name==='theme'){
 content.innerHTML='<button data-p="-1" class="adaptive">'+I('palette')+' Цвета обложки '+I('check')+'</button><p>В этом режиме палитра меняется вместе с треком. Выбери цвет ниже, чтобы закрепить его.</p><div class="themes">'+palettes.map(([title,a,d,k,m],j)=>'<button data-p="'+j+'"><i style="background:linear-gradient(125deg,'+k+' 34%,'+m+' 34% 64%,'+a+' 64%)"></i>'+title+'</button>').join('')+'</div><button id="changeCover" class="primary">'+I('add')+'Своя обложка</button><small>Только для текущего трека до закрытия NOVA.</small>';
 const mark=()=>all('[data-p]').forEach(b=>b.setAttribute('aria-pressed',+b.dataset.p===cfg.theme));
 all('[data-p]').forEach(b=>b.onclick=()=>{cfg.theme=+b.dataset.p;theme();save();mark()});mark();$('#changeCover').onclick=()=>$('#photo').click()
 }

}
const widgetNames={launch:'Быстрый запуск',game:'Игровой режим',profiles:'Профили звука',system:'Система'};
const carURL=URL.createObjectURL(new Blob([carArt],{type:'image/svg+xml'}));
root.style.setProperty('--car','url("'+carURL+'")');
const glyph=(d)=>'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="'+d+'"/></svg>';
icons.sort='<svg viewBox="0 0 20 20" fill="currentColor">'+[6,13].flatMap(x=>[4,10,16].map(y=>'<circle cx="'+x+'" cy="'+y+'" r="1.5"/>')).join('')+'</svg>';
icons.chart=glyph('M2 13h5l3-9 4 16 3-10 2 3h3');
icons.edit=glyph('M4 16 16 4q2-2 4 0t0 4L8 20l-5 1ZM14 6l4 4');
icons.up=glyph('M5 15l7-7 7 7');
icons.disk=glyph('M4 3h13l4 4v14H3V3ZM8 3v6h8V3M8 21v-7h8v7');
function headWidget(id,icon,action,actionLabel,actionIcon){
 return '<div class="whead"><button class="wtitle" data-action="'+action+'">'+I(icon)+widgetNames[id]+'</button><div class="wtools"><button class="sort" aria-label="Переместить виджет" title="Перетащить виджет" data-handle="move">'+I('sort')+'</button><button class="tool" data-action="'+action+'" aria-label="'+actionLabel+'" title="'+actionLabel+'">'+I(actionIcon)+'</button></div></div>'
}
function plot(a,i,large=false){
 const w=large?400:118,ht=large?80:34;
 const pts=a.map((n,j)=>(w*j/(a.length-1)).toFixed(2)+','+(ht-2-(n/100)**.76*(ht-5)).toFixed(2)).join(' ');
 const id='fill'+i+large;
 return '<svg viewBox="0 0 '+w+' '+ht+'" preserveAspectRatio="none" aria-hidden="true"><defs><linearGradient id="'+id+'" x2="0" y2="1"><stop stop-color="currentColor" stop-opacity=".3"/><stop offset="1" stop-color="currentColor" stop-opacity=".015"/></linearGradient></defs><polygon points="0,'+ht+' '+pts+' '+w+','+ht+'" fill="url(#'+id+')"/><polyline points="'+pts+'" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/></svg>'
}
let page='';
function openDesk(key,title,html){
 const first=!ui.open;
 preparePanel(key,first);
 page=key;ui.dataset.page=key;
 $('#panelTitle').textContent=title;content.innerHTML=html;
 if(first)ui.show();
 content.scrollTop=0;
 placePanel(first);
}
