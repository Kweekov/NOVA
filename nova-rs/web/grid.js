// One lattice for drawing, frame bounds, drag, keyboard and resize.
// Work in integer CSS pixels. A free gesture (Alt) bypasses the lattice only.
const tileMinimum=128;
function geometry(snap=prefs.snap){
 const unit=snap?prefs.step:1;
 const round=n=>Math.round(n/unit)*unit,up=n=>Math.ceil(n/unit)*unit,down=n=>Math.floor(n/unit)*unit;
 return {unit,round,up,down,W:down(canvas.clientWidth),H:down(canvas.clientHeight),
    gap:Math.max(unit,round(16)),clear:8,min:up(tileMinimum)}
}
function plan(g){
 const {round,down,up,W,min,gap}=g,boxes={};
 const H=down(viewport.clientHeight);
 const width=n=>clamp(round(n),min,W);
 const center=(size,n)=>Math.max(0,round((size-n)/2));
 const ids=desk.order.filter(k=>panelFor(k));
 const audio=['mix','auto'].filter(k=>panelFor(k));
 const allIds=['player',...audio,...ids];
 const put=(k,x,y,w,h)=>{boxes[k]={x,y,w,h}};
 if(layout.squares){
 const cols=Math.max(1,Math.min(allIds.length,Math.floor((W+gap)/(min+gap))));
 const top=center(H,Math.ceil(allIds.length/cols)*(min+gap)-gap);
 allIds.forEach((k,i)=>{
 const row=Math.floor(i/cols),count=Math.min(cols,allIds.length-row*cols);
 put(k,center(W,count*(min+gap)-gap)+(i%cols)*(min+gap),top+row*(min+gap),min,min)
 });
 return boxes
 }
 const short=k=>k==='mix'&&cfg.fold&&!layout.squares?up(64):min;
 const spans=(keys,desired,total)=>{
 const minimum=keys.map(short);
 const sizes=desired.map((v,i)=>Math.max(minimum[i],round(v)));
 const sum=()=>sizes.reduce((a,b)=>a+b,0);
 const target=Math.max(minimum.reduce((a,b)=>a+b,0),total-(keys.length-1)*gap);
 while(sum()!==target){
 const sign=sum()>target?-1:1;
 let best=-1,cost=Infinity;
 sizes.forEach((n,j)=>{
 if(sign<0&&n<=minimum[j])return;
 const dist=sign*(n-desired[j]);
 if(dist<cost){best=j;cost=dist}
 });
 if(best<0)break;
 sizes[best]+=sign*g.unit
 }
 return sizes
 };
 const height=keys=>keys.reduce((sum,k)=>sum+short(k),Math.max(0,keys.length-1)*gap);
 const stack=(keys,x,y,w,sizes)=>keys.forEach((k,j)=>{put(k,x,y,w,sizes[j]);y+=sizes[j]+gap});
 const defaultH={launch:139,game:157,profiles:128,system:139,auto:135,mix:cfg.fold?64:135};
 const attached=2-audio.length;
 const full=round(591);
 if(layout.spread&&W>=1080&&ids.length===4){
 const usable=down(Math.min(W-32,1330))-2*gap;
 const a=round(usable*.295),b=usable-2*a;
 const left=['launch','game','profiles'],middle=audio.includes('mix')?['player','mix']:['player'],right=audio.includes('auto')?['system','auto']:['system'];
 const hh=Math.max(round(528),height(left),height(middle),height(right));
 const x=center(W,usable+2*gap),y=center(H,hh);
 stack(left,x,y,a,spans(left,[144,226,128],hh));
 const mix=cfg.fold?up(64):Math.max(min,round(136));
 stack(middle,x+a+gap,y,b,[hh-(middle.length===2?gap+mix:0),mix]);
 const auto=Math.max(min,round(186));
 stack(right,x+a+b+2*gap,y,a,[hh-(right.length===2?gap+auto:0),auto]);
 return boxes
 }
 const single=view==='narrow'||!ids.length;
 const widthTotal=down(Math.min(W-20,945));
 const a=single?width(Math.min(526,W-20)):round((widthTotal-gap)*.56);
 const b=widthTotal-a-gap;
 const hh=Math.max(full,height(ids),height(audio)+up(238)+(audio.length?gap:0));
 const x=center(W,single?a:widthTotal);
 const lh=audio.map(k=>Math.max(short(k),round(defaultH[k])));
 const folded=cfg.fold&&!audio.includes('mix')?round(66):0;
 const hero=single?Math.max(min,round(Math.min(343,a*.68)+attached*123)-folded):Math.max(min,hh-lh.reduce((n,m)=>n+m+gap,0)-folded);
 const y=single&&ids.length?up(10):center(H,hh);
 stack(['player',...audio],x,y,a,[hero,...lh]);
 if(ids.length){
 const top=single?y+hero+gap+lh.reduce((n,m)=>n+m+gap,0):y;
 const sizes=single?ids.map(k=>Math.max(min,round(defaultH[k]))):spans(ids,ids.map(k=>defaultH[k]),hh);
 stack(ids,single?x:x+a+gap,top,single?a:b,sizes)
 }
 return boxes
}
function hits(a,b,space=8){
 return a.x<b.x+b.w+space && b.x<a.x+a.w+space && a.y<b.y+b.h+space && b.y<a.y+a.h+space
}
// Projection onto the nearest vacant rectangle. Valid extrema are canvas borders
// or a neighbour's edge. Evaluate these, not every pixel of the desktop.
function vacant(box,other,g,extend=false){
 const {W,H,clear,up,down}=g;
 if(!other.some(r=>hits(box,r,clear)))return box;
 const xs=new Set([box.x,0,W-box.w]),ys=new Set([box.y,0,H-box.h]);
 for(const r of other){
 xs.add(up(r.x+r.w+clear));xs.add(down(r.x-box.w-clear));
 ys.add(up(r.y+r.h+clear));ys.add(down(r.y-box.h-clear))
 }
 let best=null,dist=Infinity;
 for(const x of xs)for(const y of ys){
 if(x<0||y<0||x+box.w>W||(!extend&&y+box.h>H))continue;
 const d=(box.x-x)**2+(box.y-y)**2+(y+box.h>H?W*W+H*H:0);
 if(d>=dist)continue;
 const r={...box,x,y};if(other.some(b=>hits(r,b,clear)))continue;
 best=r;dist=d
 }
 return best
}
function normalize(box,g,k){
 const w=clamp(g.round(box.w),g.min,g.W),floor=k==='mix'&&cfg.fold&&!layout.squares?g.up(64):g.min;
 const h=cfg.fold&&k==='mix'?floor:clamp(g.round(box.h),floor,g.H);
 return {x:clamp(g.round(box.x),0,g.W-w),y:clamp(g.round(box.y),0,g.H-h),w,h}
}
function setBox(t,p){
 t.style.width=p.w+'px';t.style.height=p.h+'px';
 t.style.transform='translate3d('+p.x+'px,'+p.y+'px,0)';
 t.box=p
}
function actualHeight(k,p){
 if(k!=='player'||p.outer)return p.h;
 return p.h+bottom.offsetHeight
}
function renderLayout(){
 if(mini||moving||!viewport.clientWidth)return;
 const g=geometry(),defaults=plan(g);
 let height=Math.max(viewport.clientHeight,...Object.values(defaults).map(p=>p.y+p.h));
 if(view==='narrow')height+=g.up(12);
 const tiles=layers(),saved=layout.poses;
 // Preserve freeform coordinates. The old release stored interior player heights
 // and left the original right-hand stack partially unsnapped.
 const legacy=tiles.filter(t=>{const p=saved[t.dataset.tile];return p&&!p.outer});
 const oldStack=prefs.snap&&legacy.length&&legacy.every(t=>{
 const k=t.dataset.tile,p=saved[k],d=defaults[k];
 return Math.abs(p.x-d.x)<64&&Math.abs(p.y-d.y)<88&&Math.abs(p.w-d.w)<64&&Math.abs(actualHeight(k,p)-d.h)<96
 });
 const requested=tiles.map(t=>{
 const k=t.dataset.tile,p=saved[k];
 const custom=p&&!(oldStack&&!p.outer);
 const box=custom?{x:p.x,y:p.y,w:p.w,h:actualHeight(k,p)}:defaults[k];
 const free=custom&&p.bypass===prefs.step;
 if(view==='narrow'&&custom)height=Math.max(height,box.y+box.h);
 return {k,t,box,free,custom}
 });
 // Keep non-edited panels in their calculated slots where possible. If there is
 // no room (e.g. old overlapping layouts) allow vertical scrolling as a fallback.
 g.H=g.down(height);const filled=[];
 for(const a of requested.sort((a,b)=>Number(b.custom)-Number(a.custom))){
 const measure=a.free?{...geometry(false),H:height}:g;
 const rect=normalize(a.box,measure,a.k);
 const found=vacant(rect,filled,measure,true);
 const box=found||{...rect,y:measure.up(Math.max(0,...filled.map(b=>b.y+b.h))+8)};
 setBox(a.t,box);filled.push(box);
 height=Math.max(height,box.y+box.h);g.H=g.down(height)
 }
 canvas.style.height=height+'px'
}
function redraw(){cancelAnimationFrame(drawPending);drawPending=requestAnimationFrame(renderLayout)}
function rawBox(t,p=t.box){
 const k=t.dataset.tile;
 return {...p,h:k==='mix'&&cfg.fold&&!layout.squares?layout.poses.mix?.h||135:p.h,outer:true}
}
function nextBox(t,b,dir,dx,dy,snapping){
 const g=geometry(snapping),k=t.dataset.tile;
 const {W,H,round,up,down,min,clear}=g;
 const rest=layers().filter(el=>el!==t).map(el=>el.box);
 const base=normalize(b,g,k);
 if(!dir)return vacant(normalize({...base,x:b.x+dx,y:b.y+dy},g,k),rest,g)||b;
 const left=dir.includes('w'),right=dir.includes('e');
 const fixed=k==='mix'&&cfg.fold&&!layout.squares,top=!fixed&&dir.includes('n'),bot=!fixed&&dir.includes('s');
 const l=base.x,r=l+base.w,u=base.y,d=u+base.h;
 const endX=left?clamp(round(b.x+dx),0,r-min):right?clamp(round(b.x+b.w+dx),l+min,W):r;
 const endY=top?clamp(round(b.y+dy),0,d-min):bot?clamp(round(b.y+b.h+dy),u+min,H):d;
 const xs=[endX,left?l:r],ys=[endY,top?u:d];
 for(const a of rest){
 if(left)xs.push(up(a.x+a.w+clear));if(right)xs.push(down(a.x-clear));
 if(top)ys.push(up(a.y+a.h+clear));if(bot)ys.push(down(a.y-clear))
 }
 let best=b,dist=Infinity;
 for(const x of xs)for(const y of ys){
 if((x-endX)*(x-(left?l:r))>0||(y-endY)*(y-(top?u:d))>0)continue;
 const v={x:left?x:l,y:top?y:u,w:left?r-x:x-l,h:top?d-y:y-u};
 const cost=(x-endX)**2+(y-endY)**2;
 if(v.w<min||(!fixed&&v.h<min)||cost>=dist||rest.some(a=>hits(v,a,clear)))continue;
 best=v;dist=cost
 }
 return best
}


