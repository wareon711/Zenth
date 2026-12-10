const $=s=>document.querySelector(s),$$=s=>[...document.querySelectorAll(s)];
document.addEventListener('contextmenu',e=>e.preventDefault());
document.addEventListener('keydown',e=>{
 if(e.key==='F12'||(e.ctrlKey&&e.shiftKey&&['I','J','C','i','j','c'].includes(e.key))||(e.ctrlKey&&['u','U'].includes(e.key))){
  e.preventDefault();
 }
});
let list=[],S={},busy=0,libFilter='all',lastVol=50;
const isVid=n=>/\.(mp4|webm|mkv|mov)$/i.test(n),url=n=>'/media/'+encodeURIComponent(n),nice=n=>n.replace(/\.[^.]+$/,''),extTag=n=>(n.split('.').pop()||'FILE').toUpperCase();
const api=(p,q)=>fetch('/api/'+p+'?'+new URLSearchParams(q),{method:'POST'});
function toast(t){const e=$('#toast');e.textContent=t;e.classList.add('show');clearTimeout(toast.t);toast.t=setTimeout(()=>e.classList.remove('show'),2300)}
function media(n,play){return isVid(n)?`<video src="${url(n)}#t=0.1" muted loop playsinline preload="metadata" ${play?'autoplay':''}></video>`:`<img src="${url(n)}" alt="">`}
function render(){
 const q=$('#q').value.toLowerCase();
 const f=list.filter(n=>{
  if(libFilter==='vid'&&!isVid(n))return false;
  if(libFilter==='img'&&isVid(n))return false;
  return n.toLowerCase().includes(q);
 });
 const cnt=$('#lib-cnt');if(cnt)cnt.textContent=`${list.length} ${list.length===1?'fondo':'fondos'}`;
 $('#grid').innerHTML=f.length?f.map(n=>`<div class="glass card ${n===S.current?'on':''}" data-n="${encodeURIComponent(n)}" tabindex="0">
 <div class="m">${media(n)}</div>
 <div class="badges"><span class="badge">${eh(extTag(n))}</span>${n===S.current?'<span class="badge owned">Activo</span>':''}</div>
 <div class="n">${eh(nice(n))}</div><button class="x" title="Eliminar" aria-label="Eliminar ${eh(nice(n))}">✕</button></div>`).join(''):
 `<div class="empty" style="grid-column:1/-1">${list.length?'Nada coincide con tu filtro o búsqueda.':'Aún no tienes fondos.<br>Arrastra videos o imágenes aquí, o pulsa Añadir fondos.'}</div>`;
 const h=S.current&&list.includes(S.current);$('#hero').hidden=!h;
 if(h){
  if($('#hero').dataset.n!==S.current){$('#hm').innerHTML=media(S.current,1);$('#hero').dataset.n=S.current}
  $('#hn').textContent=nice(S.current);
  const hfmt=$('#hfmt');if(hfmt)hfmt.textContent=(isVid(S.current)?'Video · ':'Imagen · ')+extTag(S.current);
  const hst=$('#hst');
  if(hst){
   hst.className='st-pill '+(S.status==='paused'?'paused':S.status==='off'?'off':'');
   hst.textContent=S.status==='playing'?'Reproduciendo':S.status==='off'?'Apagado':'En pausa';
  }
  const why={manual:'pausado manualmente',battery:'ahorro de batería',screen:'pantalla apagada',locked:'sesión bloqueada',covered:'ventana maximizada encima'};
  $('#hp').textContent=S.status==='playing'?'Reproduciendo a 60 Hz con aceleración Direct3D 11.':S.status==='off'?'El fondo animado está apagado (0% CPU / GPU).':'En pausa inteligente ('+(why[S.reason]||'ahorro automático')+').';
  const hpBtn=$('#h-pause'),hoBtn=$('#h-off'),hmBtn=$('#h-mute');
  if(hpBtn)hpBtn.textContent=(S.manual_pause||S.status==='off')?'▶ Reanudar':'⏸ Pausar';
  if(hoBtn)hoBtn.textContent=S.status==='off'?'⏻ Encender':'⏻ Apagar';
  if(hmBtn)hmBtn.textContent=(S.volume||0)>0?`🔊 ${S.volume}%`:'🔇 Silenciado';
 }
}
$('#lib-filter').onclick=e=>{const b=e.target.closest('button');if(!b)return;libFilter=b.dataset.lf;$$('#lib-filter button').forEach(x=>x.classList.toggle('on',x===b));render()};
async function ctrlAct(act){await api('ctrl',{act});setTimeout(load,150)}
async function toggleMute(){
 const cur=S.volume||0;
 if(cur>0){lastVol=cur;S.volume=0}else{S.volume=lastVol||50}
 sync();render();await api('cfg',{k:'volume',v:S.volume});
 toast(S.volume>0?`Volumen al ${S.volume}%`:'Audio silenciado');
}
async function resetPlaybackCfg(){
 await api('ctrl',{act:'reset_cfg'});toast('Ajustes de reproducción restablecidos');setTimeout(load,200);
}
const WMETA=[
 ['Reloj','Reloj y fecha','Hora y fecha actual sobre el escritorio'],
 ['Reloj Analógico','Reloj Analógico Minimalista','Esfera circular con manecillas y segundero en vivo'],
 ['Música / Apps','Música y apps conectadas','Controles reales para Spotify, YouTube, Edge, Chrome, Apple Music y VLC'],
 ['Anillos Apple','Anillos de Actividad (CPU/RAM/Disco)','Anillos concéntricos reales en tiempo real'],
 ['CPU / RAM / Bat','Monitor CPU, RAM y Batería','Porcentajes reales, GB en uso y estado de carga'],
 ['Disco C:','Almacenamiento (Disco C:)','Espacio usado y barra de capacidad real del disco'],
 ['Red + IP','Velocidad de Red e IP local','Descarga, subida en vivo y estado de conexión'],
 ['Calendario','Calendario del mes','Mini calendario mensual destacando el día actual'],
 ['Visualizador Cava','Espectro de audio estilo Cava','Barras reactivas al audio real del sistema'],
 ['Nota / Conky','Nota o frase personalizada','Texto libre editable sobre el escritorio'],
 ['Neofetch','Ficha del Sistema (Neofetch)','Resumen estilo Linux de CPU, RAM y Uptime'],
 ['Reloj Mundial','Reloj Mundial (NY, MAD, UTC, TOK)','Zonas horarias internacionales en vivo'],
 ['Enfoque 25m','Temporizador Enfoque Interactivo','Clic izq: Iniciar/Pausar · Clic der: Reiniciar 25m'],
 ['Spotlight','Búsqueda Rápida (Win+S)','Barra lanzadora real: haz clic para abrir la búsqueda de Windows']
];
let selW=0;
function getW(i){return (S.widgets&&S.widgets[i])||{on:false,color:'#ffffff',accent:'#0a84ff',alpha:96,style:0,pos:0,scale:100,font:0,radius:20,ox:0,oy:0}}
function syncWEditor(){
 const w=getW(selW),m=WMETA[selW];
 let activeCnt=0;for(let i=0;i<14;i++){if(getW(i).on)activeCnt++}
 const wcnt=$('#wg-cnt');if(wcnt)wcnt.textContent=`${activeCnt} ${activeCnt===1?'activo':'activos'}`;
 $('#wpills').innerHTML=WMETA.map((x,i)=>`<button class="${i===selW?'on':''}" data-wi="${i}"><span class="wdot ${getW(i).on?'active':''}"></span>${x[0]}</button>`).join('');
 $('#we-title').textContent=m[1];$('#we-desc').textContent=m[2];
 $$('.wclock-only').forEach(r=>r.style.display=selW===0?'flex':'none');
 $$('.wnote-only').forEach(r=>r.style.display=selW===9?'flex':'none');
 $$('[data-wf]').forEach(e=>{
  if(e.contains(document.activeElement)&&(e.type==='range'||e.type==='color'))return;
  const f=e.dataset.wf,v=w[f];
  if(e.classList.contains('seg'))e.querySelectorAll('button').forEach(b=>b.classList.toggle('on',+b.dataset.v===+v));
  else if(e.type==='checkbox')e.checked=!!v;
  else if(e.type==='color'){if(v)e.value=v}
  else if(e.type==='range'){e.value=v;e.nextElementSibling.textContent=(f==='radius'||f==='ox'||f==='oy')?v+' px':v+'%'}
 });
}
function sync(){
 $('#dot').className='dot '+(S.status||'');
 const why={manual:'pausa manual',battery:'por la batería',screen:'pantalla apagada',locked:'sesión bloqueada',covered:'hay una ventana encima'};
 $('#stat').textContent=S.status==='playing'?'Reproduciendo':S.status==='off'?'Apagado · consumo 0':'En pausa · '+(why[S.reason]||'ahorrando');
 $$('[data-k]').forEach(e=>{if(e.contains(document.activeElement)&&(e.type==='range'||e.type==='color'||e.type==='search'))return;const v=S[e.dataset.k];
  if(e.classList.contains('seg'))e.querySelectorAll('button').forEach(b=>b.classList.toggle('on',+b.dataset.v===+v));
  else if(e.type==='checkbox')e.checked=!!v;else if(e.type==='color'){if(v)e.value=v}else if(e.type==='search'){e.value=v||''}else if(e.type==='range'){e.value=v;const k=e.dataset.k;e.nextElementSibling.textContent=(k==='speed'||k==='tb_alpha'||k==='tb_max_alpha'||k==='dim'||k==='volume')?v+'%':(k==='tb_blur')?v+' px':v}});
 if(S.version){
  $('#ver-tag').textContent='v'+S.version;
  if(!updKnownAvail)$('#upd-stat').textContent='Zenth v'+S.version;
 }
 const utRam=$('#ut-ram'),utBoot=$('#ut-boot'),utSt=$('#ut-st'),utUp=$('#ut-up');
 if(utRam&&S.ram_mb!==undefined)utRam.textContent=S.ram_mb.toFixed(1)+' MB';
 if(utBoot)utBoot.textContent=S.auto?'Instantáneo (0 ms)':'Inicio manual';
 if(utSt)utSt.textContent=S.status==='playing'?'Activo · 60 Hz':S.status==='off'?'Apagado':'En suspensión de ahorro';
 if(utUp&&S.uptime_min!==undefined)utUp.textContent=`${Math.floor(S.uptime_min/60)}h ${S.uptime_min%60}m`;
 applyTheme(S.theme??0);
 syncTbPresetCard();
 syncWEditor();
 renderWPrev();
}
function renderWPrev(){
 const bg=$('#wprev-bg'),tbg=$('#tbprev-bg'),tb=$('#wprev-tb');
 if(S.current&&bg.dataset.n!==S.current){bg.dataset.n=S.current;const m=media(S.current,1);bg.innerHTML=m;if(tbg)tbg.innerHTML=m}
 const layer=$('#wprev-layer');
 const now=new Date(),hh=now.getHours(),mm=String(now.getMinutes()).padStart(2,'0'),ss=String(now.getSeconds()).padStart(2,'0');
 const timeStr=S.w_24h?`${String(hh).padStart(2,'0')}:${mm}${S.w_sec?':'+ss:''}`:`${String(hh%12||12).padStart(2,'0')}:${mm}${S.w_sec?':'+ss:''} ${hh<12?'AM':'PM'}`;
 const dateStr=now.toLocaleDateString('es-ES',{weekday:'long',day:'numeric',month:'long'});
 const greetStr=hh<12?'Buenos días':hh<19?'Buenas tardes':'Buenas noches';
 const fams=['"Segoe UI Variable Display",sans-serif','"Segoe UI Variable Display",sans-serif','Georgia,serif','Consolas,monospace','"Segoe UI Variable Display",sans-serif'];
 const wts=[600,900,700,700,300];
 const groups=[[],[],[],[],[],[],[]];
 for(let i=0;i<14;i++){const w=getW(i);if(w.on)groups[w.pos||0].push([i,w])}
 let html='';
 const posCss=[
  'left:50%;top:50%;transform:translate(-50%,-50%);align-items:center;text-align:center',
  'left:14px;top:12px;align-items:flex-start;text-align:left',
  'right:14px;top:12px;align-items:flex-end;text-align:right',
  'left:14px;bottom:14px;align-items:flex-start;text-align:left',
  'right:14px;bottom:14px;align-items:flex-end;text-align:right',
  'left:50%;top:12px;transform:translateX(-50%);align-items:center;text-align:center',
  'left:50%;bottom:14px;transform:translateX(-50%);align-items:center;text-align:center'
 ];
 for(let p=0;p<7;p++){
  if(!groups[p].length)continue;
  html+=`<div class="wgrp" style="${posCss[p]}">`;
  for(const [i,w] of groups[p]){
   const sc=(w.scale||100)/100,col=w.color||'#ffffff',acc=w.accent||'#0a84ff',st=w.style||0,al=(w.alpha||96)/100,rad=w.radius??20;
   const bgc=st===1?'rgba(15,18,26,.6)':st===2?'rgba(245,247,255,.68)':st===3?'rgba(12,14,22,.74)':'transparent';
   const bd=st===3?`1.5px solid ${col}`:st?'1px solid rgba(255,255,255,.22)':'none';
   const bf=st?'blur(12px)':'none';
   const sh=st===0?'0 2px 10px rgba(0,0,0,.75)':'0 1px 4px rgba(0,0,0,.3)';
   const fam=fams[w.font||0],wt=wts[w.font||0],fs=w.font===2?'italic':'normal';
   const tx=Math.round((w.ox||0)*0.22),ty=Math.round((w.oy||0)*0.22);
   let inner='';
   if(i===0)inner=`<div class="wt" style="font-size:${Math.round((S.w_sec?26:34)*sc)}px">${timeStr}</div><div class="wd" style="font-size:${Math.round(11*sc)}px">${dateStr}</div>`;
   else if(i===1)inner=`<div style="width:${Math.round(48*sc)}px;height:${Math.round(48*sc)}px;border-radius:50%;border:2px solid ${col};position:relative;margin:auto"><div style="position:absolute;left:50%;top:50%;width:2px;height:36%;background:${col};transform:translate(-50%,-100%) rotate(30deg);transform-origin:bottom"></div><div style="position:absolute;left:50%;top:50%;width:1.5px;height:42%;background:${acc};transform:translate(-50%,-100%) rotate(140deg);transform-origin:bottom"></div></div>`;
   else if(i===2)inner=`<div class="wmed" style="transform:scale(${Math.min(1.4,sc)});transform-origin:left center"><div class="wmed-art">♪</div><div class="wmed-info"><div class="ws" style="font-size:10.5px">Canción actual</div><div style="font-size:9px;opacity:.76">Spotify · YouTube · VLC</div><div class="wbars" style="margin-top:4px"><div class="wbar-i"><i style="width:42%;background:${acc}"></i></div></div><div class="wmed-times"><span>1:24</span><span>3:45</span></div><div class="wmed-ctrl"><span>⏮</span><span class="p" style="background:${acc}">⏸</span><span>⏭</span></div></div></div>`;
   else if(i===3)inner=`<div style="display:flex;align-items:center;gap:8px"><svg width="${Math.round(36*sc)}" height="${Math.round(36*sc)}" viewBox="0 0 36 36"><circle cx="18" cy="18" r="14" fill="none" stroke="rgba(255,60,90,.25)" stroke-width="3.2"/><circle cx="18" cy="18" r="14" fill="none" stroke="#ff385c" stroke-width="3.2" stroke-dasharray="62 88" stroke-linecap="round"/><circle cx="18" cy="18" r="10" fill="none" stroke="rgba(50,225,110,.25)" stroke-width="3.2"/><circle cx="18" cy="18" r="10" fill="none" stroke="#52e16e" stroke-width="3.2" stroke-dasharray="44 63" stroke-linecap="round"/><circle cx="18" cy="18" r="6" fill="none" stroke="${acc}" stroke-width="3.2" stroke-dasharray="24 38" stroke-linecap="round"/></svg><div class="ws" style="font-size:${Math.round(9*sc)}px;text-align:left">RAM 46%<br>DISCO 62%<br>CPU 18%</div></div>`;
   else if(i===4)inner=`<div class="ws" style="font-size:${Math.round(10*sc)}px">CPU 18% · RAM 46% · BAT 62%</div><div class="wbars"><div class="wbar-i"><i style="background:${acc}"></i></div><div class="wbar-i"><i style="width:62%;background:${acc}"></i></div></div>`;
   else if(i===5)inner=`<div class="ws" style="font-size:${Math.round(10*sc)}px">DISCO C: 180 / 512 GB (35%)</div><div class="wbars"><div class="wbar-i"><i style="width:35%;background:${acc}"></i></div></div>`;
   else if(i===6)inner=`<div class="ws" style="font-size:${Math.round(10*sc)}px"><span style="color:#38e07a">●</span> RED ↓ 1.2 MB/s · ↑ 140 KB/s<br><span style="opacity:.75;font-size:9px">IP local: 192.168.1.x</span></div>`;
   else if(i===7)inner=`<div class="ws" style="font-size:${Math.round(9.5*sc)}px;letter-spacing:2px">L M X J V S D<br>1 2 3 4 <span style="background:${acc};color:#fff;padding:0 3px;border-radius:4px">5</span> 6 7</div>`;
   else if(i===8){const hs=[35,70,95,55,80,45,90,65,40,85,60,30];inner=`<div style="display:flex;align-items:flex-end;gap:3px;height:${Math.round(24*sc)}px">${hs.map((h,idx)=>`<i style="display:block;width:${Math.max(3,Math.round(4*sc))}px;height:${h}%;border-radius:3px;background:${idx%2?col:acc}"></i>`).join('')}</div>`}
   else if(i===9)inner=`<div class="ws" style="font-size:${Math.round(11*sc)}px">${eh(S.w_note||'✦ Zenth')}</div>`;
   else if(i===10)inner=`<div class="ws" style="font-size:${Math.round(10*sc)}px"><b style="color:${acc}">✦ ZENTH · WIN x64</b><br>CPU 12 núcleos · RAM 16 GB</div>`;
   else if(i===11)inner=`<div class="ws" style="font-size:${Math.round(10*sc)}px">NY 14:20 · MAD 20:20<br>UTC 19:20 · TOK 04:20</div>`;
   else if(i===12)inner=`<div class="ws" style="font-size:${Math.round(10*sc)}px">▶ ENFOQUE 25:00 · LISTO</div><div class="wbars"><div class="wbar-i"><i style="width:20%;background:${acc}"></i></div></div>`;
   else inner=`<div class="ws" style="font-size:${Math.round(10*sc)}px;display:flex;align-items:center;gap:8px"><span style="color:${acc}">⌕</span><span>Buscar apps, archivos o web...</span><span style="opacity:.65;font-size:9px">Win+S</span></div>`;
   html+=`<div class="wbox ${i===selW?'sel':''}" data-pick="${i}" style="color:${col};opacity:${al};background:${bgc};backdrop-filter:${bf};border:${bd};border-radius:${Math.round(rad*0.7)}px;transform:translate(${tx}px,${ty}px);text-shadow:${sh};font-family:${fam};font-weight:${wt};font-style:${fs}">${inner}</div>`;
  }
  html+='</div>';
 }
 layer.innerHTML=html;
 const tm=S.tb_mode||0,tc=S.tb_color||'#141824',ta=(S.tb_alpha||65)/100,tbBlur=S.tb_blur||10;
 const r=parseInt(tc.slice(1,3),16)||20,g=parseInt(tc.slice(3,5),16)||24,b=parseInt(tc.slice(5,7),16)||36;
 tb.style.background=tm===0?'rgba(24,24,28,.88)':tm===1?'transparent':tm===4?`rgb(${r},${g},${b})`:`rgba(${r},${g},${b},${ta})`;
 tb.style.backdropFilter=tm===2?`blur(${tbBlur}px)`:tm===3?'blur(14px)':'none';
 tb.style.borderTop=S.tb_border?'1px solid rgba(255,255,255,.32)':'none';
 tb.style.justifyContent=S.tb_align===0?'flex-start':'center';
 tb.style.paddingLeft=S.tb_align===0?'14px':'0';
 const tbClk=$('#wprev-clock');
 if(tbClk)tbClk.textContent=S.tb_clocksec?`${String(hh).padStart(2,'0')}:${mm}:${ss}`:`${String(hh).padStart(2,'0')}:${mm}`;
 const darkIcons=tm!==1&&tm!==0&&(r*0.299+g*0.587+b*0.114)>175;
 if(tbClk)tbClk.style.color=darkIcons?'rgba(17,19,24,.86)':'rgba(255,255,255,.88)';
}
const TB_CARDS=[
 [1,'#141824',0,10,0],[3,'#141824',72,12,0],[3,'#eef3ff',82,12,1],[3,'#0c1e38',76,16,0],
 [3,'#1b1026',78,18,1],[3,'#0d261c',78,14,1],[3,'#2a0e18',78,16,1],[3,'#1e1e2e',84,14,1],
 [3,'#2e3440',82,14,1],[4,'#09090b',100,10,1],[0,'#141824',65,10,1]
];
function syncTbPresetCard(){
 const p=$('#tb-custom-panel');
 if(p&&p.style.display==='block')return;
 const btns=$$('#tbpresets button');if(!btns.length)return;
 const m=S.tb_mode??0,c=(S.tb_color||'#141824').toLowerCase(),a=S.tb_alpha??65;
 let idx=TB_CARDS.findIndex(x=>x[0]===m&&(m===0||m===1||(x[1]===c&&Math.abs(x[2]-a)<=2)));
 if(idx<0)idx=btns.length-1;
 btns.forEach((b,i)=>b.classList.toggle('on',i===idx));
}
async function setTbCol(c){S.tb_color=c;sync();api('cfg',{k:'tb_color',v:c})}
function pickTbCard(btn,mode,col,alpha,blur,border){
 $$('#tbpresets button').forEach(b=>b.classList.toggle('on',b===btn));
 const p=$('#tb-custom-panel');if(p)p.style.display='none';
 tbPreset(mode,col,alpha,blur,border);
}
function openTbCustom(btn){
 $$('#tbpresets button').forEach(b=>b.classList.toggle('on',b===btn));
 const p=$('#tb-custom-panel');if(p)p.style.display='block';
}
async function tbPreset(mode,col,alpha,blur,border){
 S.tb_mode=mode;S.tb_color=col;S.tb_alpha=alpha;S.tb_blur=blur;S.tb_border=!!border;
 sync();
 await api('cfg',{k:'tb_color',v:col});
 await api('cfg',{k:'tb_alpha',v:alpha});
 await api('cfg',{k:'tb_blur',v:blur});
 await api('cfg',{k:'tb_border',v:border});
 await api('cfg',{k:'tb_mode',v:mode});
 toast('Estilo aplicado');
}
async function setWCol(c){if(S.widgets&&S.widgets[selW])S.widgets[selW].color=c;syncWEditor();renderWPrev();api('cfg',{k:`wi_${selW}_color`,v:c})}
async function setWAcc(c){if(S.widgets&&S.widgets[selW])S.widgets[selW].accent=c;syncWEditor();renderWPrev();api('cfg',{k:`wi_${selW}_accent`,v:c})}
const WG_DEF_POS=[0,2,3,1,1,1,2,2,6,4,3,2,3,5];
async function resetCurWidget(){
 const p=WG_DEF_POS[selW]??0;
 if(S.widgets&&S.widgets[selW])Object.assign(S.widgets[selW],{color:'#ffffff',accent:'#0a84ff',alpha:96,style:0,pos:p,scale:100,font:0,radius:20,ox:0,oy:0});
 syncWEditor();renderWPrev();
 for(const [f,v] of [['color','#ffffff'],['accent','#0a84ff'],['alpha',96],['style',0],['pos',p],['scale',100],['font',0],['radius',20],['ox',0],['oy',0]]){
  await api('cfg',{k:`wi_${selW}_${f}`,v});
 }
 toast('Widget restablecido');
}
async function applyWgPreset(kind){
 const map={
  min:[[0,0,0]],
  prod:[[0,0,0],[7,2,1],[12,3,1],[13,5,1]],
  mon:[[0,0,0],[3,1,1],[4,3,1],[6,2,1],[10,4,1]],
  media:[[0,0,0],[2,3,1],[8,6,0]],
  off:[]
 }[kind]||[];
 const onMap=new Map(map.map(x=>[x[0],x]));
 for(let i=0;i<14;i++){
  const cfg=onMap.get(i);
  const on=cfg?1:0;
  if(S.widgets&&S.widgets[i]){
   S.widgets[i].on=!!on;
   if(cfg){S.widgets[i].pos=cfg[1];S.widgets[i].style=cfg[2]}
  }
  await api('cfg',{k:`wi_${i}_on`,v:on});
  if(cfg){
   await api('cfg',{k:`wi_${i}_pos`,v:cfg[1]});
   await api('cfg',{k:`wi_${i}_style`,v:cfg[2]});
  }
 }
 syncWEditor();renderWPrev();
 toast(kind==='off'?'Todos los widgets apagados':'Perfil de escritorio aplicado');
}
$('#wpills').onclick=e=>{const b=e.target.closest('button');if(!b)return;selW=+b.dataset.wi;syncWEditor();renderWPrev()};
$('#wprev-layer').onclick=e=>{const b=e.target.closest('[data-pick]');if(!b)return;selW=+b.dataset.pick;syncWEditor();renderWPrev()};
setInterval(()=>{if($('#wg').classList.contains('on'))renderWPrev()},1000);
let sig='';async function load(){try{S=await(await fetch('/api/state')).json();list=await(await fetch('/api/list')).json();sync();const g=JSON.stringify([list,S.current,S.status]);if(g!==sig){sig=g;render()}}catch(e){}}
$('#grid').addEventListener('click',async e=>{const c=e.target.closest('.card');if(!c)return;const n=decodeURIComponent(c.dataset.n);
 if(e.target.closest('.x')){if(confirm('¿Eliminar "'+nice(n)+'" de tu biblioteca?')){await api('del',{name:n});toast('Eliminado');setTimeout(load,300)}return}
 await api('set',{name:n});toast('Aplicando '+nice(n));setTimeout(load,500)});
$('#grid').addEventListener('keydown',e=>{if(e.key==='Enter'&&e.target.classList.contains('card'))e.target.click()});
$('#grid').addEventListener('mouseover',e=>{const v=e.target.closest('.card')?.querySelector('video');if(v)v.play()});
$('#grid').addEventListener('mouseout',e=>{const v=e.target.closest('.card')?.querySelector('video');if(v)v.pause()});
$('#q').oninput=render;
$$('.seg[data-k]').forEach(s=>s.onclick=e=>{const b=e.target.closest('button');if(!b)return;S[s.dataset.k]=+b.dataset.v;sync();api('cfg',{k:s.dataset.k,v:b.dataset.v})});
$$('.seg[data-wf]').forEach(s=>s.onclick=e=>{const b=e.target.closest('button');if(!b)return;const f=s.dataset.wf;if(S.widgets&&S.widgets[selW])S.widgets[selW][f]=+b.dataset.v;syncWEditor();renderWPrev();api('cfg',{k:`wi_${selW}_${f}`,v:b.dataset.v})});
$$('input[type=range][data-k]').forEach(r=>{r.oninput=()=>{const k=r.dataset.k;r.nextElementSibling.textContent=(k==='speed'||k==='tb_alpha'||k==='tb_max_alpha'||k==='dim'||k==='volume')?r.value+'%':(k==='tb_blur')?r.value+' px':r.value;if(k==='tb_alpha'||k==='tb_blur'){S[k]=+r.value;renderWPrev()}if(k==='dim'){S.dim=+r.value;api('cfg',{k:'dim',v:r.value})}};r.onchange=()=>{S[r.dataset.k]=+r.value;api('cfg',{k:r.dataset.k,v:r.value})}});
$$('input[type=range][data-wf]').forEach(r=>{r.oninput=()=>{const f=r.dataset.wf;r.nextElementSibling.textContent=(f==='radius'||f==='ox'||f==='oy')?r.value+' px':r.value+'%';if(S.widgets&&S.widgets[selW])S.widgets[selW][f]=+r.value;renderWPrev()};r.onchange=()=>{api('cfg',{k:`wi_${selW}_${r.dataset.wf}`,v:r.value})}});
const mqDark=window.matchMedia('(prefers-color-scheme: dark)');
function applyTheme(mode){
 const m=+(mode??0);
 const isDark=m===2||(m===0&&(S.sys_dark!==undefined?!!S.sys_dark:mqDark.matches));
 document.body.classList.toggle('dark',isDark);
 $$('#themebar button').forEach(b=>b.classList.toggle('on',+b.dataset.th===m));
}
mqDark.addEventListener('change',()=>{if((S.theme??0)===0)applyTheme(0)});
$('#themebar').onclick=e=>{const b=e.target.closest('button');if(!b)return;const m=+b.dataset.th;S.theme=m;applyTheme(m);api('cfg',{k:'theme',v:m})};
applyTheme(0);
$$('input[type=color][data-k]').forEach(c=>{c.oninput=()=>{S[c.dataset.k]=c.value;renderWPrev()};c.onchange=()=>{S[c.dataset.k]=c.value;api('cfg',{k:c.dataset.k,v:c.value})}});
$$('input[type=color][data-wf]').forEach(c=>{c.oninput=()=>{if(S.widgets&&S.widgets[selW])S.widgets[selW][c.dataset.wf]=c.value;renderWPrev()};c.onchange=()=>{api('cfg',{k:`wi_${selW}_${c.dataset.wf}`,v:c.value})}});
$$('input[type=checkbox][data-k]').forEach(c=>c.onchange=()=>{S[c.dataset.k]=c.checked;renderWPrev();api('cfg',{k:c.dataset.k,v:c.checked?1:0})});
$$('input[type=search][data-k]').forEach(i=>i.onchange=()=>{S[i.dataset.k]=i.value;api('cfg',{k:i.dataset.k,v:i.value});toast('Guardado')});
$$('input[type=checkbox][data-wf]').forEach(c=>c.onchange=()=>{const f=c.dataset.wf;if(S.widgets&&S.widgets[selW])S.widgets[selW][f]=c.checked;syncWEditor();renderWPrev();api('cfg',{k:`wi_${selW}_${f}`,v:c.checked?1:0})});
$$('nav button').forEach(b=>b.onclick=()=>{$$('nav button').forEach(x=>x.classList.toggle('on',x===b));$$('.pg').forEach(p=>p.classList.toggle('on',p.id===b.dataset.p));if(b.dataset.p==='ws'&&!wsAll.length&&!wsLoading)loadWs(false)});
async function up(files){for(const f of files){toast('Añadiendo '+f.name+'…');await fetch('/api/upload?name='+encodeURIComponent(f.name),{method:'POST',body:f})}toast('Listo');load()}
$('#add').onclick=()=>$('#file').click();$('#file').onchange=e=>up(e.target.files);
addEventListener('dragover',e=>{e.preventDefault();$('#drop').classList.add('show')});
addEventListener('dragleave',e=>{if(!e.relatedTarget)$('#drop').classList.remove('show')});
addEventListener('drop',e=>{e.preventDefault();$('#drop').classList.remove('show');up(e.dataTransfer.files)});

let orgFolder='downloads';
$('#org-folders').onclick=e=>{const b=e.target.closest('button');if(!b)return;orgFolder=b.dataset.f;$$('#org-folders button').forEach(x=>x.classList.toggle('on',x===b));$('#org-custom').value=''};
async function execOrg(dry){
 const folder=$('#org-custom').value.trim()||orgFolder;
 const q=new URLSearchParams({folder,dry:dry?1:0,empty:S.org_clean_empty===false?0:1,dirs:S.org_move_dirs===false?0:1,links:S.org_ignore_links===false?0:1,fb:S.org_fallback_ext===false?0:1,date:S.org_by_date?1:0,skip:S.org_skip_conflict?1:0,rules:S.org_custom_rules||'',ignore:S.org_ignore_names||''});
 toast(dry?'Simulando…':'Organizando archivos…');
 try{
  const r=await fetch('/api/org/run?'+q,{method:'POST'});
  const d=await r.json();
  if(!d.ok){toast(d.error||'Error');return}
  $('#org-res').hidden=false;
  $('#org-sum').textContent=(d.dry?'[Simulación] ':'')+`${d.moved} archivos, ${d.dirs} carpetas movidas, ${d.empty} vacías eliminadas (${d.skipped} protegidos)`;
  $('#org-path').textContent=d.target;
  $('#org-log').innerHTML=d.items.length?d.items.map(x=>`<div>• ${eh(x)}</div>`).join(''):'<div>Todo ya estaba organizado.</div>';
  const mb=d.bytes/(1024*1024);
  $('#org-stats').innerHTML=[
   ['Archivos',d.moved],
   ['Carpetas',d.dirs],
   ['Vacías',d.empty],
   ['Protegidos',d.skipped]
  ].map(([label,value])=>`<div class="glass sec" style="padding:10px 12px;margin:0"><b style="display:block;font-size:18px">${value}</b><small>${label}</small></div>`).join('')+
   `<div class="glass sec" style="padding:10px 12px;margin:0;grid-column:1/-1"><small>${mb<0.1?(d.bytes+' B'):mb.toFixed(mb<10?2:1)+' MB'} procesados</small></div>`;
  $('#org-undo').hidden=!d.can_undo;
  $('#org-copy').hidden=d.items.length===0;
  $('#org-copy').dataset.report=(d.dry?'Simulación: ':'Resumen: ')+`${d.moved} archivos, ${d.dirs} carpetas, ${d.empty} vacías, ${d.skipped} protegidos\n`+d.items.join('\n');
  toast(d.dry?'Simulación lista':'¡Carpeta organizada!');
 }catch(e){toast('Error al organizar')}
}
$('#org-run').onclick=()=>execOrg(false);
$('#org-sim').onclick=()=>execOrg(true);
$('#org-copy').onclick=async()=>{
 try{await navigator.clipboard.writeText($('#org-copy').dataset.report||'');toast('Resumen copiado')}
 catch{toast('No se pudo copiar el resumen')}
};
$('#org-undo').onclick=async()=>{
 const r=await fetch('/api/org/undo',{method:'POST'});
 const d=await r.json();
 if(d.ok){$('#org-undo').hidden=true;toast(`Se restauraron ${d.restored} elementos`)}
 else toast(d.error||'Nada que deshacer');
};
async function runUtil(name,msg){await fetch('/api/util/'+name,{method:'POST'});toast(msg)}
async function openFolder(folder){
 await fetch('/api/util/open?folder='+encodeURIComponent(folder),{method:'POST'});
 toast('Abriendo carpeta…');
}
async function openOrgTarget(){
 const custom=$('#org-custom').value.trim();
 await openFolder(custom?orgFolder:orgFolder);
}
async function cleanTemp(){
 const b=$('#u-temp');b.disabled=true;toast('Limpiando temporales…');
 try{const d=await(await fetch('/api/util/temp',{method:'POST'})).json();toast(`Liberados ${d.mb} MB (${d.count} elementos)`)}
 catch{toast('Error al limpiar')}finally{b.disabled=false}
}
let updPoll=null,updKnownAvail=false;
function fmtBytes(b){
 if(!b||b<=0)return '';
 return (b/1048576).toFixed(b>=10485760?1:2)+' MB';
}
function setUpdStep(activeStep){
 $$('#upd-steps span').forEach(el=>{
  const n=+el.dataset.st;
  el.classList.toggle('done',n<activeStep);
  el.classList.toggle('active',n===activeStep);
 });
}
function goUpdateCenter(){
 const setBtn=$$('nav button').find(b=>b.dataset.p==='set');
 if(setBtn)setBtn.click();
 $('#upd-center')?.scrollIntoView({behavior:'smooth',block:'start'});
}
function renderUpdAvailable(ver,notes,sizeBytes){
 updKnownAvail=true;
 const cleanV=String(ver||'').replace(/^v/i,'');
 const sz=sizeBytes>0?` · ${fmtBytes(sizeBytes)}`:'';
 $('#upd-stat').textContent=`Zenth v${cleanV} disponible`;
 const bdg=$('#upd-badge');if(bdg){bdg.className='upd-badge avail';bdg.textContent=`Nueva v${cleanV}`}
 $('#upd-notes').textContent=`Paquete oficial verificado listo para instalar${sz}`;
 const cl=$('#upd-changelog'),clb=$('#upd-changelog-body');
 if(cl&&clb){cl.hidden=false;clb.textContent=(notes||'Mejoras de rendimiento, estabilidad y experiencia visual.').trim()}
 $('#upd-apply').hidden=false;$('#upd-apply').disabled=false;$('#upd-apply').textContent='Actualizar e instalar';
 $('#upd-cancel').hidden=true;$('#upd-chk').hidden=true;
 const ban=$('#upd-banner');
 if(ban){
  ban.hidden=false;
  $('#ub-title').textContent=`¡Zenth v${cleanV} está disponible!`;
  $('#ub-sub').textContent=`Actualización verificada${sz} · Tus fondos y ajustes se conservan`;
 }
}
async function syncCachedUpdate(){
 try{
  const s=await(await fetch('/api/update/status')).json();
  if(s.available&&s.version&&s.status!=='downloading'&&s.status!=='verifying'&&s.status!=='installing'){
   renderUpdAvailable(s.version,s.notes,s.size_bytes);
  }
 }catch{}
}
async function checkUpd(){
 const b=$('#upd-chk');b.disabled=true;b.textContent='Comprobando…';
 $('#upd-prog-box').hidden=false;setUpdStep(1);
 $('#upd-bar-fill').style.width='12%';
 $('#upd-stage-txt').textContent='Consultando servidor seguro HTTPS (GitHub Releases)…';
 $('#upd-speed-txt').textContent='TLS';
 try{
  const d=await(await fetch('/api/update/check')).json();
  if(!d.ok){
   $('#upd-prog-box').hidden=true;
   const bdg=$('#upd-badge');if(bdg){bdg.className='upd-badge err';bdg.textContent='Sin conexión'}
   $('#upd-notes').textContent=d.error||'No se pudo comprobar';
   toast(d.error||'Error al comprobar');
   return;
  }
  if(d.available){
   $('#upd-prog-box').hidden=true;
   renderUpdAvailable(d.version,d.notes,d.size_bytes);
   toast(`Nueva versión ${d.version} lista`);
  }else{
   updKnownAvail=false;
   $('#upd-prog-box').hidden=true;
   $('#upd-changelog').hidden=true;$('#upd-banner').hidden=true;
   const bdg=$('#upd-badge');if(bdg){bdg.className='upd-badge';bdg.textContent='Al día'}
   $('#upd-stat').textContent=`Zenth v${d.current}`;
   $('#upd-notes').textContent='Estás ejecutando la última versión oficial verificada.';
   $('#upd-apply').hidden=true;$('#upd-cancel').hidden=true;b.hidden=false;
   toast('Ya tienes la última versión');
  }
 }catch{
  $('#upd-prog-box').hidden=true;
  toast('Error de conexión con el servidor de actualizaciones');
 }finally{b.disabled=false;b.textContent='Buscar actualizaciones'}
}
async function applyUpd(){
 $('#upd-apply').disabled=true;$('#upd-apply').textContent='Descargando…';
 $('#upd-cancel').hidden=false;$('#upd-chk').hidden=true;
 $('#upd-prog-box').hidden=false;setUpdStep(2);
 $('#upd-bar-fill').style.width='4%';
 $('#upd-stage-txt').textContent='Iniciando descarga HTTPS…';
 $('#upd-speed-txt').textContent='0%';
 try{
  const d=await(await fetch('/api/update/apply',{method:'POST'})).json();
  if(!d.ok){
   toast(d.error||'Error al actualizar');
   $('#upd-prog-box').hidden=true;
   $('#upd-apply').disabled=false;$('#upd-apply').textContent='Actualizar e instalar';
   $('#upd-cancel').hidden=true;
   return;
  }
  clearInterval(updPoll);
  updPoll=setInterval(async()=>{
   try{
    const s=await(await fetch('/api/update/status')).json();
    const pct=Math.max(2,Math.min(100,s.pct||0));
    $('#upd-bar-fill').style.width=pct+'%';
    const spd=s.speed_kbps>1024?`${(s.speed_kbps/1024).toFixed(1)} MB/s`:s.speed_kbps>0?`${s.speed_kbps} KB/s`:'';
    $('#upd-speed-txt').textContent=[spd,pct+'%'].filter(Boolean).join(' · ');
    if(s.stage_msg)$('#upd-stage-txt').textContent=s.stage_msg;
    if(s.status==='downloading'){
     setUpdStep(2);
     $('#upd-apply').textContent=`Descargando ${pct}%`;
    }else if(s.status==='verifying'){
     setUpdStep(3);
     $('#upd-apply').textContent='Verificando SHA-256…';
     $('#upd-cancel').hidden=true;
    }else if(s.status==='installing'){
     setUpdStep(4);
     $('#upd-bar-fill').style.width='100%';
     $('#upd-apply').textContent='Instalando…';
     $('#upd-cancel').hidden=true;
     if(s.sha256)$('#upd-stage-txt').textContent=`Integridad verificada (SHA-256: ${s.sha256.slice(0,16)}…) · Reiniciando…`;
     clearInterval(updPoll);
     setTimeout(()=>{try{window.close()}catch{}},350);
    }else if(s.status==='cancelled'){
     clearInterval(updPoll);
     $('#upd-prog-box').hidden=true;
     $('#upd-apply').disabled=false;$('#upd-apply').textContent='Actualizar e instalar';
     $('#upd-cancel').hidden=true;
    }else if(s.status&&s.status.startsWith('error:')){
     clearInterval(updPoll);
     const err=s.status.slice(6);
     const bdg=$('#upd-badge');if(bdg){bdg.className='upd-badge err';bdg.textContent='Error'}
     $('#upd-stage-txt').textContent=err;
     toast(err);
     $('#upd-apply').disabled=false;$('#upd-apply').textContent='Reintentar actualización';
     $('#upd-cancel').hidden=true;
    }
   }catch{
    clearInterval(updPoll);
    try{window.close()}catch{}
    setUpdStep(4);
    $('#upd-bar-fill').style.width='100%';
    $('#upd-stage-txt').textContent='Reiniciando Zenth con la nueva versión…';
   }
  },180);
 }catch{
  toast('Error al iniciar actualización');
  $('#upd-prog-box').hidden=true;
  $('#upd-apply').disabled=false;$('#upd-apply').textContent='Actualizar e instalar';
  $('#upd-cancel').hidden=true;
 }
}
async function cancelUpd(){
 clearInterval(updPoll);
 try{await fetch('/api/update/cancel',{method:'POST'})}catch{}
 $('#upd-prog-box').hidden=true;
 $('#upd-apply').hidden=false;$('#upd-apply').disabled=false;$('#upd-apply').textContent='Actualizar e instalar';
 $('#upd-cancel').hidden=true;$('#upd-chk').hidden=false;
 $('#upd-notes').textContent='Descarga cancelada. Puedes instalar la actualización cuando quieras.';
 toast('Descarga cancelada');
}

// Workshop unificado (catálogo principal + catálogo HD adicional)
const eh=s=>String(s).replace(/[&<>"']/g,m=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[m]));
const CATS=[['','Todas'],['Anime','Anime'],['Gaming','Gaming'],['Fantasy','Fantasía'],['Landscape','Paisajes'],['Relaxing','Relajante'],['Sci-Fi','Sci-Fi'],['Cyberpunk','Cyberpunk'],['Abstract','Abstracto'],['Vehicle','Vehículos'],['Nature','Naturaleza'],['Pixel Art','Pixel Art'],['Music','Música']];
const LIVELY_MAP={anime:'Anime',games:'Gaming','art-fantasy':'Fantasy',nature:'Nature',landscape:'Landscape',relaxing:'Relaxing',scifi:'Sci-Fi','sci-fi':'Sci-Fi',space:'Sci-Fi',cyberpunk:'Cyberpunk',abstract:'Abstract',cars:'Vehicle',vehicles:'Vehicle','pixel-art':'Pixel Art',music:'Music'};
let wsAll=[],wsFilt=[],wsShown=0,wsCat='',wsLoading=false,wsCur=null;
const wsSlug=x=>x._dl?('lv_'+x.slug):(x.path||'').replace(/^\/wallpaper\//,'');
const wsTitle=x=>x.localizedCopy?.es?.title||x.title||wsSlug(x);
const wsThumb=x=>x._thumb||`https://media.wallpaperengine.space/card-thumbs/v1/${encodeURIComponent(wsSlug(x))}.webp`;
function mapLively(arr){
 return (arr||[]).map(x=>({
  slug:x.slug,title:x.title,resolution:(x.width&&x.height)?`${x.width} × ${x.height}`:(x.resolution||'HD'),
  type:x.size?`MP4 · ${x.size}`:'MP4',
  categories:[...new Set((x.categories||[]).map(c=>LIVELY_MAP[c.toLowerCase()]||c))],
  tags:x.tags||[],_thumb:x.cover_url||x.cover_320_url,_prev:x.preview_url,_dl:x.download_url,
  _rank:Math.max(1000,500000-(x.launch_rank||999)*450)
 }));
}
function renderCats(){
 $('#wcats').innerHTML=CATS.map(([k,l])=>`<button class="${wsCat===k?'on':''}" data-c="${eh(k)}">${eh(l)}</button>`).join('');
}
$('#wcats').onclick=e=>{const b=e.target.closest('button');if(!b)return;wsCat=b.dataset.c;renderCats();filterWs()};
function filterWs(){
 const q=$('#wq').value.trim().toLowerCase(),s=$('#wsort').value;
 wsFilt=wsAll.filter(x=>{
  if(wsCat&&!(x.categories||[]).includes(wsCat))return false;
  if(!q)return true;
  return wsTitle(x).toLowerCase().includes(q)||(x.title||'').toLowerCase().includes(q)||(x.tags||[]).some(t=>t.toLowerCase().includes(q));
 });
 if(s==='pop')wsFilt.sort((a,b)=>(b.steamWorkshop?.lifetimeSubscriptions||b._rank||0)-(a.steamWorkshop?.lifetimeSubscriptions||a._rank||0));
 else if(s==='trend')wsFilt.sort((a,b)=>(b.steamWorkshop?.subscriptionsDelta||b._rank||0)-(a.steamWorkshop?.subscriptionsDelta||a._rank||0));
 else wsFilt.sort((a,b)=>(b.lastmod||'').localeCompare(a.lastmod||''));
 wsShown=0;$('#wgrid').innerHTML='';moreWs();
}
function moreWs(){
 const next=wsFilt.slice(wsShown,wsShown+48);
 wsShown+=next.length;
 $('#wgrid').insertAdjacentHTML('beforeend',next.map(x=>{
  const sl=wsSlug(x),t=wsTitle(x),res=(x.resolution||'').replace(' x ','×');
  const owned=list.some(n=>nice(n).toLowerCase()===t.toLowerCase()||nice(n).toLowerCase().includes(sl.toLowerCase()));
  const subTxt=x.steamWorkshop?.lifetimeSubscriptions?`${x.steamWorkshop.lifetimeSubscriptions.toLocaleString()} subs`:'4K / HD';
  return `<div class="glass card" data-slug="${eh(sl)}" tabindex="0">
   <div class="m"><img loading="lazy" referrerpolicy="no-referrer" src="${eh(wsThumb(x))}" alt=""></div>
   <div class="badges">${owned?'<span class="badge owned">✓ En biblioteca</span>':''}${res?`<span class="badge">${eh(res)}</span>`:''}<span class="badge">${eh(x.type||'Video')}</span></div>
   <div class="n" title="${eh(t)}">${eh(t)}</div>
   <div class="sub"><span>${subTxt}</span><span>${eh((x.categories||[])[0]||'')}</span></div>
  </div>`;
 }).join(''));
 if(!wsFilt.length)$('#wgrid').innerHTML=`<div class="empty" style="grid-column:1/-1">No se encontraron fondos en Workshop.</div>`;
 $('#winfo').textContent=`Mostrando ${wsShown.toLocaleString()} de ${wsFilt.length.toLocaleString()} fondos disponibles`;
 $('#wmore').hidden=wsShown>=wsFilt.length;
}
async function loadWs(refresh){
 wsLoading=true;$('#wref').disabled=true;$('#winfo').textContent='Cargando catálogo…';
 try{
  const q=refresh?'?refresh=1':'';
  const [r1,r2]=await Promise.allSettled([
   fetch('/api/workshop/catalog'+q).then(r=>r.json()),
   fetch('/api/workshop/lively'+q).then(r=>r.json())
  ]);
  const a1=(r1.status==='fulfilled'&&Array.isArray(r1.value))?r1.value:[];
  const a2=(r2.status==='fulfilled'&&Array.isArray(r2.value?.wallpapers))?mapLively(r2.value.wallpapers):[];
  if(!a1.length&&!a2.length)throw new Error('No se pudo cargar el catálogo');
  wsAll=[...a2,...a1];filterWs();
 }catch(e){$('#winfo').textContent='No se pudo cargar Workshop: '+e.message}
 finally{wsLoading=false;$('#wref').disabled=false}
}
$('#wq').oninput=filterWs;$('#wsort').onchange=filterWs;$('#wmore').onclick=moreWs;$('#wref').onclick=()=>loadWs(true);
$('#wgrid').addEventListener('click',async e=>{
 const c=e.target.closest('.card');if(!c)return;
 const sl=c.dataset.slug;wsCur=wsAll.find(x=>wsSlug(x)===sl);if(!wsCur)return;
 $('#wmt').textContent=wsTitle(wsCur);
 $('#wmeta').textContent=[wsCur.resolution,wsCur.type,(wsCur.categories||[]).join(', '),wsCur.steamWorkshop?.lifetimeSubscriptions?wsCur.steamWorkshop.lifetimeSubscriptions.toLocaleString()+' suscripciones':null].filter(Boolean).join(' · ');
 $('#wmm').innerHTML=`<img referrerpolicy="no-referrer" src="${eh(wsThumb(wsCur))}" alt="">`;
 $('#wdl').disabled=false;$('#wapply').disabled=false;
 $('#wmodal').classList.add('show');
 if(wsCur._prev){
  $('#wmm').innerHTML=`<video src="${eh(wsCur._prev)}" referrerpolicy="no-referrer" autoplay loop muted playsinline controls></video>`;
  return;
 }
 try{
  const r=await fetch('/api/workshop/video?slug='+encodeURIComponent(sl));
  const d=await r.json();
  if(d.url&&wsCur&&wsSlug(wsCur)===sl&&$('#wmodal').classList.contains('show')){
   $('#wmm').innerHTML=`<video src="${eh(d.url)}" referrerpolicy="no-referrer" autoplay loop muted playsinline controls></video>`;
  }
 }catch{}
});
$('#wgrid').addEventListener('keydown',e=>{if(e.key==='Enter'&&e.target.classList.contains('card'))e.target.click()});
function closeModal(){$('#wmodal').classList.remove('show');$('#wmm').innerHTML='';wsCur=null}
$('#wclose').onclick=closeModal;
$('#wmodal').onclick=e=>{if(e.target===$('#wmodal'))closeModal()};
addEventListener('keydown',e=>{if(e.key==='Escape'&&$('#wmodal').classList.contains('show'))closeModal()});
async function dlWs(apply){
 if(!wsCur)return;
 const sl=wsSlug(wsCur),t=wsTitle(wsCur),dlUrl=wsCur._dl;
 $('#wdl').disabled=true;$('#wapply').disabled=true;
 toast(apply?'Descargando y aplicando…':'Descargando video…');
 try{
  const r=await (dlUrl
   ?fetch('/api/workshop/download_direct?'+new URLSearchParams({url:dlUrl,title:t,apply:apply?'1':'0'}),{method:'POST'})
   :fetch('/api/workshop/download?'+new URLSearchParams({slug:sl,title:t,apply:apply?'1':'0'}),{method:'POST'}));
  const d=await r.json();
  if(!d.ok)throw new Error(d.error||'Error');
  toast((apply?'Aplicado: ':'Guardado: ')+d.name);
  closeModal();load();
 }catch(e){toast('Error: '+e.message);$('#wdl').disabled=false;$('#wapply').disabled=false}
}
$('#wdl').onclick=()=>dlWs(false);$('#wapply').onclick=()=>dlWs(true);
renderCats();
load().then(syncCachedUpdate);setInterval(load,3000);
