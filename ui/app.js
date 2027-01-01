"use strict";
const el=id=>document.getElementById(id);
const invoke=(name,args={})=>window.__TAURI__.core.invoke(name,args);
const fields={Title:"title",Link:"link",Complex:"complex",Address:"address",Price:"price",Area:"area",Rooms:"rooms",Status:"status",Notes:"notes",Description:"description"};
const blank=()=>({Id:"",Title:"",Link:"",Complex:"",Address:"",Price:"",Area:"",Rooms:"",Status:"Новый",Notes:"",Description:"",Photo:"",Updated:"",Photos:[]});
let rows=[],selectedId="",checked=new Set(),status="",cards=false,entry=null,draft=null,editing=false,dirty=false,busy=false,galleryIndex=0,request=0,selectionRequest=0,lastCheck=-1,searchTimer;
const thumbnails=new Map(),pendingThumbs=new Set();let thumbEpoch=0;
function tell(msg,error=false){el("msg").textContent=String(msg);el("msg").title=String(msg);el("msg").classList.toggle("error",error);}
function fail(e){tell(e,true);}
function text(tag,value,cls){const t=document.createElement(tag);t.textContent=value??"";if(cls)t.className=cls;return t;}
function formatPrice(s){if(!s)return "Не указана";if(/^\d+$/.test(s))return Number(s).toLocaleString("ru-RU")+" ₽";return s;}
function dateText(s){try{return new Date(s).toLocaleDateString("ru-RU")}catch{return s||""}}
function src(p){if(!p?.Data)return "";const t=p.Data.startsWith("iVBOR")?"png":p.Data.startsWith("R0lGOD")?"gif":p.Data.startsWith("UklGR")?"webp":"jpeg";return "data:image/"+t+";base64,"+p.Data;}
function filters(){return {query:el("search").value,status,min_price:el("min-price").value,max_price:el("max-price").value,min_area:el("min-area").value,max_area:el("max-area").value,rooms:el("rooms-filter").value,complex:el("complex-filter").value,address:el("address-filter").value};}
function updateChecks(){el("selection").textContent=checked.size+" выбрано";el("select-all").checked=rows.length>0&&rows.every(r=>checked.has(r.Id));el("select-all").indeterminate=checked.size>0&&!el("select-all").checked;}
function checkbox(a,i){const c=document.createElement("input");c.type="checkbox";c.checked=checked.has(a.Id);c.setAttribute("aria-label","Выбрать "+a.Title);c.onclick=e=>{e.stopPropagation();toggleCheck(a.Id,i,e.shiftKey);};return c;}
function toggleCheck(id,i,shift=false){if(shift&&lastCheck>=0){const value=!checked.has(id);for(let n=Math.min(lastCheck,i);n<=Math.max(lastCheck,i);n++){if(value)checked.add(rows[n].Id);else checked.delete(rows[n].Id);}}else if(checked.has(id))checked.delete(id);else checked.add(id);lastCheck=i;updateChecks();render();}
function getThumb(id,node){const hit=thumbnails.get(id);if(hit!==undefined){if(hit){const img=document.createElement("img");img.alt="Фото";img.src=src(hit);node.replaceChildren(img);}return;}
 if(pendingThumbs.has(id))return;pendingThumbs.add(id);const epoch=thumbEpoch;invoke("thumbnail",{id}).then(p=>{if(epoch!==thumbEpoch)return;thumbnails.set(id,p);while(thumbnails.size>60)thumbnails.delete(thumbnails.keys().next().value);if(p&&cards){const current=Array.from(el("rows").querySelectorAll(".listing")).find(x=>x.dataset.id===id);if(current){const img=document.createElement("img");img.alt="Фото";img.src=src(p);current.querySelector(".listing-thumb").replaceChildren(img);}}}).catch(()=>{}).finally(()=>pendingThumbs.delete(id));}
function render(){
 const view=el("viewport"),h=cards?113:66,first=Math.max(0,Math.floor(view.scrollTop/h)-3),last=Math.min(rows.length,Math.ceil((view.scrollTop+view.clientHeight)/h)+4);
 el("spacer").style.height=(rows.length*h)+"px";el("rows").style.transform="translateY("+(first*h)+"px)";
 const fragment=document.createDocumentFragment(),thumbs=[];
 for(let i=first;i<last;i++){const a=rows[i],r=document.createElement("div");r.className=(cards?"listing":"row")+(selectedId===a.Id?" selected":"");r.dataset.id=a.Id;r.setAttribute("role","row");r.title=a.Title;
  r.append(checkbox(a,i));
  if(cards){const t=text("div","Нет фото","listing-thumb");const d=document.createElement("div");d.className="listing-detail";d.append(text("strong",a.Title),text("small",a.Address||a.Complex),text("div",formatPrice(a.Price)+" · "+(a.Area||"—")+" м² · "+(a.Rooms||"—")+" комн."),text("div",a.Status,"stat"));r.append(t,d);if(a.PhotoCount>0)thumbs.push([a.Id,t]);}
  else {const t=document.createElement("div");t.append(text("strong",a.Title),text("small",a.Address||a.Complex));r.append(t,text("span",formatPrice(a.Price)),text("span",a.Area?a.Area+" м²":"—"),text("span",a.Rooms||"—"),text("span",a.Status,"stat"));}
  r.onclick=e=>{if(e.ctrlKey||e.shiftKey){toggleCheck(a.Id,i,e.shiftKey);return}select(a.Id).catch(fail);};fragment.append(r);
 }
 el("rows").replaceChildren(fragment);el("empty").hidden=rows.length!==0;for(const [id,n] of thumbs)getThumb(id,n);
}
async function reload(resetScroll=true){let token=++request;try{const data=await invoke("catalog",{filters:filters()});if(token!==request)return;
 rows=data.rows;el("total").textContent=data.total.toLocaleString("ru-RU");el("favorite").textContent=data.favorite;el("review").textContent=data.review;el("subtitle").textContent=data.total+" сохранённых объектов · ваш личный архив";
 for(const n of document.querySelectorAll(".navbtn")){n.querySelector("span").textContent=n.dataset.status?data.status_counts[n.dataset.status]||0:data.total;n.classList.toggle("active",n.dataset.status===status);}
 el("count").textContent=rows.length+" из "+data.total;const visible=new Set(rows.map(r=>r.Id));checked=new Set([...checked].filter(id=>visible.has(id)));lastCheck=-1;
 if(resetScroll)el("viewport").scrollTop=0;updateChecks();render();return data;
 }catch(e){if(token===request)fail(e);throw e;}}
function fillForm(e){for(const [k,id]of Object.entries(fields))el("f-"+id).value=e[k]??"";}
function readForm(){for(const [k,id]of Object.entries(fields))draft[k]=el("f-"+id).value;return draft;}
function activeGallery(){return (editing?draft:entry)?.Photos||[];}
function renderGallery(){const gallery=activeGallery();galleryIndex=Math.min(Math.max(0,galleryIndex),Math.max(0,gallery.length-1));const p=gallery[galleryIndex];el("photo").hidden=!p;el("photo-placeholder").hidden=!!p;if(p){el("photo").src=src(p);}else el("photo").removeAttribute("src");el("gallery-label").textContent=p?(galleryIndex+1)+"/"+gallery.length+" · "+p.Kind:"—";el("photo-count").textContent=gallery.length+" фото";el("prev").disabled=el("next").disabled=gallery.length<2;el("remove-photo").disabled=!p;}
function renderInspector(){el("inspector-label").textContent=editing?(draft?.Id?"Редактирование":"Новый объект"):"Карточка объекта";el("preview").hidden=editing;el("editor").hidden=!editing;el("preview-actions").hidden=editing;el("editor-actions").hidden=!editing;el("edit").disabled=el("delete").disabled=!entry;el("open-link").disabled=!entry?.Link;
 el("preview-title").textContent=entry?.Title||"Выберите объект";el("preview-address").textContent=[entry?.Complex,entry?.Address].filter(Boolean).join(" · ");el("preview-price").textContent=entry?formatPrice(entry.Price):"";el("preview-info").textContent=entry?[entry.Area?entry.Area+" м²":"",entry.Rooms?entry.Rooms+" комн.":""].filter(Boolean).join(" · "):"";el("preview-status").textContent=entry?.Status||"";el("preview-status").hidden=!entry;el("preview-notes").textContent=entry?.Notes||"Нет заметок";el("preview-desc").textContent=entry?.Description||"Нет описания";renderGallery();}
function confirmAction(message){const d=el("confirm");el("confirm-text").textContent=message;return new Promise(resolve=>{let done=false;const finish=v=>{if(done)return;done=true;d.close();resolve(v);};el("confirm-no").onclick=()=>finish(false);el("confirm-yes").onclick=()=>finish(true);d.oncancel=e=>{e.preventDefault();finish(false);};d.showModal();});}
async function canDiscard(){return !editing||!dirty||await confirmAction("Отменить несохранённые изменения?");}
async function select(id,force=false){if(busy&&!force)return;if(id===selectedId&&!editing&&!force)return;if(!force&&!await canDiscard())return;
 const token=++selectionRequest;const e=await invoke("detail",{id});if(token!==selectionRequest)return;
 entry=e;selectedId=id;draft=null;editing=dirty=false;galleryIndex=0;renderInspector();render();el("inspector-content").scrollTop=0;}
async function newEntry(force=false){if(busy&&!force)return;if(!force&&!await canDiscard())return;selectionRequest++;entry=null;selectedId="";draft=blank();editing=true;dirty=false;galleryIndex=0;fillForm(draft);renderInspector();render();el("inspector-content").scrollTop=0;el("f-title").focus();}
function edit(){if(!entry||busy)return;draft=structuredClone(entry);editing=true;dirty=false;galleryIndex=0;fillForm(draft);renderInspector();el("inspector-content").scrollTop=0;}
async function cancel(){if(busy||!await canDiscard())return;draft=null;editing=dirty=false;galleryIndex=0;renderInspector();}
async function guarded(fn){if(busy)return;busy=true;const buttons=["save","fetch","add-photo","add-plan","add","browser","delete","backup","restore","export"];buttons.forEach(id=>el(id).disabled=true);try{return await fn();}catch(e){fail(e);return null}finally{busy=false;buttons.forEach(id=>el(id).disabled=false);el("delete").disabled=!entry;}}
async function saveEntry(){if(!draft||!editing)return null;return guarded(async()=>{readForm();const saved=await invoke("save",{entry:draft});entry=saved;selectedId=saved.Id;draft=null;editing=dirty=false;galleryIndex=0;thumbEpoch++;thumbnails.clear();checked=new Set();await reload();renderInspector();tell("Объект сохранён.");return saved;});}
async function deleteEntry(){if(!entry||busy)return false;const id=entry.Id;if(!await confirmAction("Удалить объект «"+entry.Title+"» из каталога?"))return false;return guarded(async()=>{await invoke("delete",{id});entry=null;selectedId="";draft=null;editing=dirty=false;galleryIndex=0;checked.delete(id);thumbEpoch++;thumbnails.clear();await reload();renderInspector();tell("Объект удалён.");return true;});}
function applyImport(e){readForm();for(const k of Object.keys(fields))if(e[k]&&k!=="Status")draft[k]=e[k];if(e.Photos?.length&&!draft.Photos.length)draft.Photos=e.Photos.slice(0,12);fillForm(draft);dirty=true;galleryIndex=0;renderGallery();tell("Проверьте извлечённые данные. Объект не сохранён автоматически.");}
async function importBrowser(){if(busy)return;if(!editing||draft?.Id)await newEntry();if(!editing||draft?.Id)return;return guarded(async()=>{const e=await invoke("import_clipboard");applyImport(e);});}
async function fetchUrl(){if(!editing||busy)return;return guarded(async()=>{tell("Загружаю страницу…");const e=await invoke("import_url",{url:el("f-link").value});applyImport(e);});}
async function addPhotos(kind){if(!editing||busy)return;let left=12-draft.Photos.length;if(left<1){tell("Не более 12 изображений.",true);return;}return guarded(async()=>{const r=await invoke("pick_photos",{kind,remaining:left});if(r.photos.length){draft.Photos.push(...r.photos);galleryIndex=draft.Photos.length-1;dirty=true;renderGallery();tell("Добавлено: "+r.photos.length+". Не обработано: "+r.errors+".");}else if(r.errors)tell("Не удалось открыть выбранные изображения.",true);});}
async function applyTheme(theme,persist=true){document.body.classList.toggle("dark",theme==="dark");el("theme").textContent=theme==="dark"?"☀ Светлая тема":"☾ Тёмная тема";if(persist)await invoke("set_theme",{theme});}
function toggleView(){cards=!cards;el("view").textContent=cards?"Таблица":"Карточки";el("tabletitle").textContent=cards?"Карточки объектов":"Таблица объектов";el("heading").hidden=cards;el("viewport").scrollTop=0;render();}
function reset(){for(const id of ["search","min-price","max-price","min-area","max-area","rooms-filter","complex-filter","address-filter"])el(id).value="";status="";reload().catch(()=>{});}
el("viewport").addEventListener("scroll",render,{passive:true});window.addEventListener("resize",render);
for(const id of ["search","min-price","max-price","min-area","max-area","complex-filter","address-filter"]){el(id).addEventListener("input",()=>{clearTimeout(searchTimer);searchTimer=setTimeout(()=>reload().catch(()=>{}),130);});}
el("rooms-filter").onchange=()=>reload().catch(()=>{});for(const n of document.querySelectorAll(".navbtn"))n.onclick=()=>{status=n.dataset.status;reload().catch(()=>{});};
el("select-all").onchange=e=>{checked=e.target.checked?new Set(rows.map(r=>r.Id)):new Set();updateChecks();render();};
el("filters-toggle").onclick=()=>{el("filter-panel").hidden=!el("filter-panel").hidden;render();};el("reset").onclick=reset;el("view").onclick=toggleView;
el("add").onclick=()=>newEntry().catch(fail);el("edit").onclick=edit;el("cancel").onclick=()=>cancel().catch(fail);el("editor").onsubmit=e=>{e.preventDefault();saveEntry();};el("delete").onclick=()=>deleteEntry().catch(fail);
for(const id of Object.values(fields))el("f-"+id).addEventListener("input",()=>{if(editing)dirty=true;});
el("browser").onclick=()=>importBrowser().catch(fail);el("fetch").onclick=fetchUrl;el("add-photo").onclick=()=>addPhotos("Фото");el("add-plan").onclick=()=>addPhotos("Планировка");
el("prev").onclick=()=>{const g=activeGallery();if(g.length){galleryIndex=(galleryIndex+g.length-1)%g.length;renderGallery();}};el("next").onclick=()=>{const g=activeGallery();if(g.length){galleryIndex=(galleryIndex+1)%g.length;renderGallery();}};
el("remove-photo").onclick=()=>{if(editing&&draft.Photos.length){draft.Photos.splice(galleryIndex,1);dirty=true;renderGallery();}};
el("theme").onclick=()=>applyTheme(document.body.classList.contains("dark")?"light":"dark").catch(fail);
el("open-link").onclick=()=>{if(entry?.Link)invoke("open_link",{url:entry.Link}).catch(fail);};el("datafolder").onclick=()=>invoke("open_data_folder").catch(fail);
el("backup").onclick=()=>guarded(async()=>{const r=await invoke("backup");if(r)tell(r);});el("restore").onclick=async()=>{if(!await confirmAction("Добавить отсутствующие записи из резервной копии? Текущие записи не будут заменены."))return;guarded(async()=>{const r=await invoke("restore");if(r){await reload();tell(r);}});};
el("export").onclick=()=>guarded(async()=>{const ids=checked.size?[...checked]:rows.map(r=>r.Id);const r=await invoke("excel_export",{ids});if(r)tell(r);});
window.addEventListener("beforeunload",e=>{if(editing&&dirty){e.preventDefault();e.returnValue="";}});
async function init(){try{const theme=await invoke("get_theme");await applyTheme(theme,false);await reload();if(rows.length)await select(rows[0].Id,true);else await newEntry(true);tell("Готово");if(await invoke("test_mode"))await uiTest();}catch(e){fail(e);try{await invoke("test_report",{report:JSON.stringify({ok:false,error:String(e)})});}catch{}}}
function check(x,msg){if(!x)throw new Error(msg);}
async function uiTest(){
 const initial=rows.length;check(initial>=1,"migration missing");const id=rows[0].Id;await select(id,true);const legacy=entry;check(legacy.Photos.length>=1,"gallery migration");await el("photo").decode();check(el("photo").naturalWidth>0,"photo decode");
 el("search").value="СЕВЕРНЫЙ";await reload();check(rows.length===1,"Russian search");el("min-price").value="90 млн";await reload();check(rows.length===0,"price filter");el("min-price").value="";el("search").value="";await reload();check(rows.length===initial,"reset");
 await newEntry(true);el("f-title").value="Тестовая квартира";el("f-link").value="https://example.invalid/new";el("f-price").value="12,5 млн";el("f-status").value="Избранное";el("f-notes").value="GUI-проверка";
 draft.Photos=[structuredClone(legacy.Photos[0]),{Kind:"Планировка",Data:legacy.Photos[0].Data}];renderGallery();const saved=await saveEntry();check(saved?.Id,"save failed");check(rows.length===initial+1,"new row");await select(saved.Id,true);el("next").click();check(galleryIndex===1,"gallery navigation");await applyTheme("dark");check(await invoke("get_theme")==="dark","dark theme");await applyTheme("light");toggleView();check(cards&&el("heading").hidden,"card view");toggleView();edit();el("f-notes").value="Изменено";const updated=await saveEntry();check(updated?.Notes==="Изменено","edit failed");await select(saved.Id,true);check(entry.Notes==="Изменено"&&entry.Photos.length===2,"persistence");
 const artifacts=await invoke("test_artifacts",{ids:rows.map(r=>r.Id)});check(artifacts[0]===initial+1&&artifacts[1]===initial+1,"backup/export");const promise=deleteEntry();setTimeout(()=>el("confirm-yes").click(),30);check(await promise,"delete failed");check(rows.length===initial,"delete count");await newEntry(true);el("f-title").value="Дубликат";el("f-link").value=legacy.Link;check(await saveEntry()===null,"duplicate accepted");check(el("msg").textContent.includes("уже есть"),"duplicate warning");await cancel();await select(id,true);await invoke("test_report",{report:JSON.stringify({ok:true,checks:["migration","photo","Russian search","price filter","add","save","gallery","theme","card view","edit","backup","xlsx","restore merge","delete","duplicate"],count:rows.length})});tell("UI test PASS");
}
init();
