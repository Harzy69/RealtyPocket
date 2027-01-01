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
function filters(){return {query:el("search").value,status,collection_id:collectionId,min_price:el("min-price").value,max_price:el("max-price").value,min_area:el("min-area").value,max_area:el("max-area").value,rooms:el("rooms-filter").value,complex:el("complex-filter").value,address:el("address-filter").value};}
function updateChecks(){el("selection").textContent=checked.size+" выбрано";el("select-all").checked=rows.length>0&&rows.every(r=>checked.has(r.Id));el("select-all").indeterminate=checked.size>0&&!el("select-all").checked;updateActions();}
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
 el("rows").replaceChildren(fragment);el("empty").hidden=rows.length!==0;for(const [id,n] of thumbs)getThumb(id,n);updateActions();
}
async function reload(resetScroll=true){let token=++request;try{const data=await invoke("catalog",{filters:filters()});if(token!==request)return;
 rows=data.rows;el("total").textContent=data.total.toLocaleString("ru-RU");el("favorite").textContent=data.favorite;el("review").textContent=data.review;el("subtitle").textContent=collectionId?"Подборка: "+(collections.find(c=>c.id===collectionId)?.name||"")+" · "+rows.length+" в выдаче":data.total+" сохранённых объектов · ваш личный архив";
 for(const n of document.querySelectorAll(".navbtn")){n.querySelector("span").textContent=n.dataset.status?data.status_counts[n.dataset.status]||0:data.total;n.classList.toggle("active",!collectionId&&n.dataset.status===status);}
 el("count").textContent=rows.length+" из "+(collectionId?(collections.find(c=>c.id===collectionId)?.count??rows.length):data.total);const visible=new Set(rows.map(r=>r.Id));checked=new Set([...checked].filter(id=>visible.has(id)));lastCheck=-1;
 if(resetScroll)el("viewport").scrollTop=0;updateChecks();render();return data;
 }catch(e){if(token===request)fail(e);throw e;}}
function fillForm(e){for(const [k,id]of Object.entries(fields))el("f-"+id).value=e[k]??"";}
function readForm(){for(const [k,id]of Object.entries(fields))draft[k]=el("f-"+id).value;return draft;}
function activeGallery(){return (editing?draft:entry)?.Photos||[];}
function renderGallery(){const gallery=activeGallery();galleryIndex=Math.min(Math.max(0,galleryIndex),Math.max(0,gallery.length-1));const p=gallery[galleryIndex];el("photo").hidden=!p;el("photo-placeholder").hidden=!!p;if(p){el("photo").src=src(p);}else el("photo").removeAttribute("src");el("gallery-label").textContent=p?(galleryIndex+1)+"/"+gallery.length+" · "+p.Kind:"—";el("photo-count").textContent=gallery.length+" фото";el("prev").disabled=el("next").disabled=gallery.length<2;el("remove-photo").disabled=!p;}
function renderInspector(){el("inspector-label").textContent=editing?(draft?.Id?"Редактирование":"Новый объект"):"Карточка объекта";el("preview").hidden=editing;el("editor").hidden=!editing;el("preview-actions").hidden=editing;el("editor-actions").hidden=!editing;el("edit").disabled=el("delete").disabled=!entry;el("open-link").disabled=!entry?.Link;
 el("preview-title").textContent=entry?.Title||"Выберите объект";el("preview-address").textContent=[entry?.Complex,entry?.Address].filter(Boolean).join(" · ");el("preview-price").textContent=entry?formatPrice(entry.Price):"";el("preview-info").textContent=entry?[entry.Area?entry.Area+" м²":"",entry.Rooms?entry.Rooms+" комн.":""].filter(Boolean).join(" · "):"";el("preview-status").textContent=entry?.Status||"";el("preview-status").hidden=!entry;el("preview-notes").textContent=entry?.Notes||"Нет заметок";el("preview-desc").textContent=entry?.Description||"Нет описания";renderGallery();if(!editing)renderHistory();}
function confirmAction(message){const d=el("confirm");el("confirm-text").textContent=message;return new Promise(resolve=>{let done=false;const finish=v=>{if(done)return;done=true;d.close();resolve(v);};el("confirm-no").onclick=()=>finish(false);el("confirm-yes").onclick=()=>finish(true);d.oncancel=e=>{e.preventDefault();finish(false);};d.showModal();});}
async function canDiscard(){return !editing||!dirty||await confirmAction("Отменить несохранённые изменения?");}
async function select(id,force=false){if(busy&&!force)return;if(id===selectedId&&!editing&&!force)return;if(!force&&!await canDiscard())return;
 const token=++selectionRequest;const e=await invoke("detail",{id});if(token!==selectionRequest)return;
 entry=e;selectedId=id;draft=null;editing=dirty=false;galleryIndex=0;renderInspector();render();el("inspector-content").scrollTop=0;}
async function newEntry(force=false){if(busy&&!force)return;if(!force&&!await canDiscard())return;selectionRequest++;entry=null;selectedId="";draft=blank();editing=true;dirty=false;galleryIndex=0;fillForm(draft);renderInspector();render();el("inspector-content").scrollTop=0;el("f-title").focus();}
function edit(){if(!entry||busy)return;draft=structuredClone(entry);editing=true;dirty=false;galleryIndex=0;fillForm(draft);renderInspector();el("inspector-content").scrollTop=0;}
async function cancel(){if(busy||!await canDiscard())return;draft=null;editing=dirty=false;galleryIndex=0;renderInspector();}
async function guarded(fn){if(busy)return;busy=true;const buttons=["save","fetch","add-photo","add-plan","add","browser","delete","backup","restore","export"];buttons.forEach(id=>el(id).disabled=true);try{return await fn();}catch(e){fail(e);return null}finally{busy=false;buttons.forEach(id=>el(id).disabled=false);el("delete").disabled=!entry;updateActions();}}
async function saveEntry(){if(!draft||!editing)return null;return guarded(async()=>{readForm();const isNew=!draft.Id,group=collectionId;const saved=await invoke("save",{entry:draft});let warning="";if(isNew&&group){try{await invoke("add_to_collection",{id:group,entryIds:[saved.Id]});}catch(e){warning="Объект сохранён, но не добавлен в подборку: "+String(e);}}entry=saved;selectedId=saved.Id;draft=null;editing=dirty=false;galleryIndex=0;thumbEpoch++;thumbnails.clear();checked=new Set();await refreshCollections();await reload();renderInspector();tell(warning||"Объект сохранён.",!!warning);return saved;});}
async function deleteEntry(){if(!entry||busy)return false;const id=entry.Id;if(!await confirmAction("Удалить объект «"+entry.Title+"» из каталога?"))return false;return guarded(async()=>{await invoke("delete",{id});entry=null;selectedId="";draft=null;editing=dirty=false;galleryIndex=0;checked.delete(id);thumbEpoch++;thumbnails.clear();await refreshCollections();await reload();renderInspector();tell("Объект удалён.");return true;});}
function applyImport(e){readForm();for(const k of Object.keys(fields))if(e[k]&&k!=="Status")draft[k]=e[k];if(e.Photos?.length&&!draft.Photos.length)draft.Photos=e.Photos.slice(0,12);fillForm(draft);dirty=true;galleryIndex=0;renderGallery();tell("Проверьте извлечённые данные. Объект не сохранён автоматически.");}
async function importBrowser(){if(busy)return;if(!editing||draft?.Id)await newEntry();if(!editing||draft?.Id)return;return guarded(async()=>{const e=await invoke("import_clipboard");applyImport(e);});}
async function fetchUrl(){if(!editing||busy)return;return guarded(async()=>{tell("Загружаю страницу…");const e=await invoke("import_url",{url:el("f-link").value});applyImport(e);});}
async function addPhotos(kind){if(!editing||busy)return;let left=12-draft.Photos.length;if(left<1){tell("Не более 12 изображений.",true);return;}return guarded(async()=>{const r=await invoke("pick_photos",{kind,remaining:left});if(r.photos.length){draft.Photos.push(...r.photos);galleryIndex=draft.Photos.length-1;dirty=true;renderGallery();tell("Добавлено: "+r.photos.length+". Не обработано: "+r.errors+".");}else if(r.errors)tell("Не удалось открыть выбранные изображения.",true);});}
async function applyTheme(theme,persist=true){document.body.classList.toggle("dark",theme==="dark");el("theme").textContent=theme==="dark"?"☀ Светлая тема":"☾ Тёмная тема";if(persist)await invoke("set_theme",{theme});}
function toggleView(){cards=!cards;el("view").textContent=cards?"Таблица":"Карточки";el("tabletitle").textContent=cards?"Карточки объектов":"Таблица объектов";el("heading").hidden=cards;el("viewport").scrollTop=0;render();}
function reset(){for(const id of ["search","min-price","max-price","min-area","max-area","rooms-filter","complex-filter","address-filter"])el(id).value="";status="";reload().catch(()=>{});}
el("viewport").addEventListener("scroll",render,{passive:true});window.addEventListener("resize",render);
for(const id of ["search","min-price","max-price","min-area","max-area","complex-filter","address-filter"]){el(id).addEventListener("input",()=>{clearTimeout(searchTimer);searchTimer=setTimeout(()=>reload().catch(()=>{}),130);});}
el("rooms-filter").onchange=()=>reload().catch(()=>{});for(const n of document.querySelectorAll(".navbtn"))n.onclick=()=>{collectionId="";status=n.dataset.status;renderCollections();reload().catch(()=>{});};
el("select-all").onchange=e=>{checked=e.target.checked?new Set(rows.map(r=>r.Id)):new Set();updateChecks();render();};
el("filters-toggle").onclick=()=>{el("filter-panel").hidden=!el("filter-panel").hidden;render();};el("reset").onclick=reset;el("view").onclick=toggleView;
el("add").onclick=()=>newEntry().catch(fail);el("edit").onclick=edit;el("cancel").onclick=()=>cancel().catch(fail);el("editor").onsubmit=e=>{e.preventDefault();saveEntry();};el("delete").onclick=()=>deleteEntry().catch(fail);
for(const id of Object.values(fields))el("f-"+id).addEventListener("input",()=>{if(editing)dirty=true;});
el("browser").onclick=()=>importBrowser().catch(fail);el("fetch").onclick=fetchUrl;el("add-photo").onclick=()=>addPhotos("Фото");el("add-plan").onclick=()=>addPhotos("Планировка");
el("prev").onclick=()=>{const g=activeGallery();if(g.length){galleryIndex=(galleryIndex+g.length-1)%g.length;renderGallery();}};el("next").onclick=()=>{const g=activeGallery();if(g.length){galleryIndex=(galleryIndex+1)%g.length;renderGallery();}};
el("remove-photo").onclick=()=>{if(editing&&draft.Photos.length){draft.Photos.splice(galleryIndex,1);dirty=true;renderGallery();}};
el("theme").onclick=()=>applyTheme(document.body.classList.contains("dark")?"light":"dark").catch(fail);
el("open-link").onclick=()=>{if(entry?.Link)invoke("open_link",{url:entry.Link}).catch(fail);};el("datafolder").onclick=()=>invoke("open_data_folder").catch(fail);
el("backup").onclick=()=>guarded(async()=>{const r=await invoke("backup");if(r)tell(r);});el("restore").onclick=async()=>{if(!await confirmAction("Добавить отсутствующие записи из резервной копии? Текущие записи не будут заменены."))return;guarded(async()=>{const r=await invoke("restore");if(r){await refreshCollections();await reload();tell(r);}});};
el("export").onclick=()=>guarded(async()=>{const ids=checked.size?[...checked]:rows.map(r=>r.Id);const r=await invoke("excel_export",{ids});if(r)tell(r);});
window.addEventListener("beforeunload",e=>{if(editing&&dirty){e.preventDefault();e.returnValue="";}});
async function init(){try{const theme=await invoke("get_theme");await applyTheme(theme,false);await refreshCollections();await reload();if(rows.length)await select(rows[0].Id,true);else await newEntry(true);tell("Готово");if(await invoke("test_mode"))await uiTest();}catch(e){fail(e);try{await invoke("test_report",{report:JSON.stringify({ok:false,error:String(e)})});}catch{}}}

let collections=[],collectionId="",collectionMode="",pendingIds=[],historyRequest=0;
function actionIds(){return checked.size?[...checked]:(!editing&&rows.some(r=>r.Id===selectedId)?[selectedId]:[]);}
function updateActions(){
 const ids=actionIds();
 el("collection-add").disabled=busy||!ids.length;
 el("collection-remove").hidden=!collectionId;el("collection-remove").disabled=busy||!ids.length;
 el("compare").disabled=checked.size<2||checked.size>6;
 el("action-hint").textContent=checked.size>6?"Для сравнения выберите не более 6 объектов":checked.size?checked.size+" отмечено":"Выберите объекты флажками";
}
async function refreshCollections(){
 collections=await invoke("list_collections");
 if(collectionId&&!collections.some(c=>c.id===collectionId))collectionId="";
 renderCollections();
}
function renderCollections(){
 const host=el("collections-list");host.replaceChildren();
 if(!collections.length){host.append(text("small","Создайте первую подборку","collection-empty"));} 
 for(const c of collections){const b=document.createElement("button");b.type="button";b.className=c.id===collectionId?"active":"";b.title=c.name;b.setAttribute("aria-label",c.name+", объектов: "+c.count);b.append(text("span",c.name,"collection-title"),text("span",String(c.count)));b.onclick=()=>enterCollection(c.id).catch(fail);host.append(b);}
 el("collection-manage").hidden=!collectionId;
}
function clearSelected(){
 selectionRequest++;entry=null;selectedId="";draft=null;editing=dirty=false;galleryIndex=0;el("history-box").open=false;renderInspector();render();
}
async function enterCollection(id){
 if(!await canDiscard())return;
 collectionId=id;status="";checked.clear();clearSelected();
 renderCollections();await reload();if(rows.length)await select(rows[0].Id,true);
}
function showCollectionDialog(mode){
 collectionMode=mode;pendingIds=mode==="add"||mode==="create-add"?actionIds():[];
 if((mode==="add"||mode==="create-add")&&!pendingIds.length)return;
 if(mode==="add"&&!collections.length)collectionMode="create-add";
 const current=collections.find(c=>c.id===collectionId);
 const adding=collectionMode==="add",manage=collectionMode==="rename";
 el("collection-dialog-title").textContent=adding?"Добавить в подборку":manage?"Настроить подборку":"Новая подборка";
 el("collection-dialog-text").textContent=adding?"Добавить выбранные объекты: "+pendingIds.length:manage?"Удаление подборки не удаляет объекты из каталога.":collectionMode==="create-add"?"Создайте подборку для выбранных объектов: "+pendingIds.length:"Назовите подборку, чтобы быстро находить объекты для клиента.";
 el("collection-name-label").hidden=adding;el("collection-name").required=!adding;el("collection-name").value=manage?(current?.name||""):"";
 el("collection-select-label").hidden=!adding;el("collection-select").replaceChildren(...collections.map(c=>{const o=document.createElement("option");o.value=c.id;o.textContent=c.name;return o;}));
 if(adding&&collectionId)el("collection-select").value=collectionId;
 el("collection-delete").hidden=!manage;el("collection-submit").textContent=adding?"Добавить":manage?"Сохранить":"Создать";
 el("collection-error").textContent="";el("collection-dialog").showModal();(adding?el("collection-select"):el("collection-name")).focus();
}
async function submitCollection(){
 const mode=collectionMode;
 const name=el("collection-name").value.trim();
 if(mode!=="add"&&!name){el("collection-error").textContent="Укажите название.";return;}
 el("collection-submit").disabled=true;
 try{
  let message="";
  if(mode==="add"){const id=el("collection-select").value;if(!id)throw Error("Выберите подборку.");const count=await invoke("add_to_collection",{id,entryIds:pendingIds});message="Добавлено в подборку: "+count+".";}
  else if(mode==="rename"){await invoke("rename_collection",{id:collectionId,name});message="Подборка переименована.";}
  else {const c=await invoke("create_collection",{name});if(mode==="create-add"){const count=await invoke("add_to_collection",{id:c.id,entryIds:pendingIds});message="Подборка создана, добавлено: "+count+".";}else{message="Подборка создана.";} }
  el("collection-dialog").close();await refreshCollections();await reload(false);tell(message);
 }catch(e){el("collection-error").textContent=String(e);}
 finally{el("collection-submit").disabled=false;}
}
async function removeCollection(){
 if(!collectionId)return;
 const ids=actionIds();if(!ids.length)return;
 if(!await confirmAction("Убрать выбранные объекты из подборки? В общем каталоге они останутся."))return;
 const count=await invoke("remove_from_collection",{id:collectionId,entryIds:ids});checked.clear();await refreshCollections();await reload(false);
 if(!rows.some(r=>r.Id===selectedId)){clearSelected();if(rows.length)await select(rows[0].Id,true);}tell("Убрано из подборки: "+count+".");
}
async function deleteCollection(){
 const c=collections.find(x=>x.id===collectionId);if(!c)return;
 if(!await confirmAction("Удалить подборку «"+c.name+"»? Все объекты останутся в каталоге."))return;
 try{await invoke("delete_collection",{id:c.id});el("collection-dialog").close();collectionId="";status="";checked.clear();await refreshCollections();await reload();tell("Подборка удалена. Объекты сохранены.");}catch(e){el("collection-error").textContent=String(e);}
}
function num(v){return typeof v==="number"&&Number.isFinite(v)&&v>0?v:null;}
function rub(v,fraction=0){return new Intl.NumberFormat("ru-RU",{maximumFractionDigits:fraction}).format(v)+" ₽";}
function unitPrice(r){const p=num(r.PriceNum),a=num(r.AreaNum);if(p===null||a===null)return null;const value=p/a;return Number.isFinite(value)?value:null;}
function showCompare(){
 const chosen=rows.filter(r=>checked.has(r.Id));
 if(chosen.length<2||chosen.length>6){tell("Для сравнения отметьте от 2 до 6 объектов.",true);return;}
 const table=el("compare-table"),thead=document.createElement("thead"),tr=document.createElement("tr");tr.append(text("th","Характеристика"));for(const r of chosen)tr.append(text("th",r.Title));thead.append(tr);
 const tbody=document.createElement("tbody");
 const metrics=[
 ["Цена",r=>r.Price?formatPrice(r.Price):"—",r=>num(r.PriceNum)],
 ["Цена за м²",r=>unitPrice(r)===null?"—":rub(unitPrice(r)),unitPrice],
 ["Площадь",r=>r.Area?r.Area+" м²":"—"],
 ["Комнат",r=>r.Rooms||"—"],["ЖК",r=>r.Complex||"—"],["Адрес",r=>r.Address||"—"],["Статус",r=>r.Status||"—"]
 ];
 for(const [label,get,score] of metrics){const line=document.createElement("tr");const th=text("th",label);th.scope="row";line.append(th);const vals=score?chosen.map(score).filter(v=>v!==null):[];const best=vals.length>=2?Math.min(...vals):null;
  for(const r of chosen){const td=text("td",get(r));if(best!==null&&score(r)===best){td.classList.add("best");td.title="Минимальное значение среди сравниваемых объектов";}line.append(td);}tbody.append(line);}
 table.replaceChildren(thead,tbody);el("compare-dialog").showModal();
}
async function renderHistory(){
 const id=entry?.Id,token=++historyRequest;
 const host=el("price-history");
 el("history-box").hidden=!id;el("refresh-entry").hidden=!id||!entry?.Link;
 el("history-count").textContent="";host.replaceChildren();
 if(!id)return;
 host.append(text("p","Загрузка…"));
 try{const changes=await invoke("price_history",{id});if(token!==historyRequest||entry?.Id!==id||editing)return;
  host.replaceChildren();el("history-count").textContent=changes.length?"("+changes.length+")":"";
  if(!changes.length){host.append(text("p","Пока нет сохранённых числовых цен."));return;}
  for(const c of changes){const line=text("div","","history-entry"),date=new Date(c.changed_at),label=Number.isNaN(date.getTime())?c.changed_at:date.toLocaleDateString("ru-RU",{year:"numeric",month:"short",day:"numeric"})+" · "+date.toLocaleTimeString("ru-RU",{hour:"2-digit",minute:"2-digit"});
   line.append(text("small",label));const old=c.old_price===null||c.old_price===undefined?null:c.old_price;
   if(old===null)line.append(text("div",rub(c.new_price,2)+" · исходная цена"));
   else{line.append(text("div",rub(old,2)+" → "+rub(c.new_price,2)));const delta=c.new_price-old;line.append(text("strong",(delta>0?"+":"−")+rub(Math.abs(delta),2),delta>0?"history-up":"history-down"));}
   host.append(line);
  }
 }catch(e){if(token===historyRequest&&entry?.Id===id){host.replaceChildren(text("p","Не удалось загрузить историю: "+String(e)));}}
}
async function showBackup(){
 el("backup-dialog").showModal();await refreshBackup();
}
async function refreshBackup(){
 const node=el("backup-status");node.textContent="Проверка резервных копий…";
 try{const state=await invoke("backup_status");node.textContent=state.latest?"Последняя полная копия: "+state.latest.split(/[\\/]/).pop():"Полных резервных копий пока нет.";
 if(state.warning)node.append(text("p","Не удалось создать автоматическую копию: "+state.warning,"dialog-error"));
 }catch(e){node.textContent=String(e);}
}
async function makeBackup(){
 const b=el("backup-now");b.disabled=true;el("backup-status").textContent="Создаётся полная копия…";
 try{await invoke("backup_now");await refreshBackup();tell("Полная копия сохранена.");}catch(e){el("backup-status").textContent=String(e);}finally{b.disabled=false;}
}
el("collection-new").onclick=()=>showCollectionDialog("new");
el("collection-manage").onclick=()=>showCollectionDialog("rename");
el("collection-add").onclick=()=>showCollectionDialog("add");
el("collection-remove").onclick=()=>removeCollection().catch(fail);
el("collection-form").onsubmit=e=>{e.preventDefault();submitCollection().catch(fail);};el("collection-cancel").onclick=()=>el("collection-dialog").close();el("collection-delete").onclick=()=>deleteCollection().catch(fail);
el("compare").onclick=showCompare;el("compare-close").onclick=()=>el("compare-dialog").close();
el("refresh-entry").onclick=()=>{edit();fetchUrl().catch(fail);};
el("backup-panel").onclick=()=>showBackup().catch(fail);el("backup-close").onclick=()=>el("backup-dialog").close();el("backup-now").onclick=()=>makeBackup().catch(fail);
el("backup-folder").onclick=()=>invoke("backup_folder").catch(fail);
el("recover-copy").onclick=async()=>{if(!await confirmAction("Открыть выбранную копию как отдельный каталог? Текущая база не будет перезаписана."))return;const b=el("recover-copy");b.disabled=true;try{const r=await invoke("recover_copy");if(r){tell(r);el("backup-status").textContent=r;}}catch(e){el("backup-status").textContent=String(e);}finally{b.disabled=false;}};

function check(x,msg){if(!x)throw new Error(msg);}
async function uiTest(){
 const initial=rows.length;check(initial>=1,"migration missing");const id=rows[0].Id;await select(id,true);const legacy=entry;check(legacy.Photos.length>=1,"gallery migration");await el("photo").decode();check(el("photo").naturalWidth>0,"photo decode");
 el("search").value="СЕВЕРНЫЙ";await reload();check(rows.length===1,"Russian search");el("min-price").value="90 млн";await reload();check(rows.length===0,"price filter");el("min-price").value="";el("search").value="";await reload();check(rows.length===initial,"reset");
 await newEntry(true);el("f-title").value="Тестовая квартира";el("f-link").value="https://example.invalid/new";el("f-price").value="12,5 млн";el("f-area").value="50";el("f-rooms").value="2";el("f-status").value="Избранное";el("f-notes").value="GUI-проверка";
 draft.Photos=[structuredClone(legacy.Photos[0]),{Kind:"Планировка",Data:legacy.Photos[0].Data}];renderGallery();const saved=await saveEntry();check(saved?.Id,"save failed");check(rows.length===initial+1,"new row");await select(saved.Id,true);el("next").click();check(galleryIndex===1,"gallery navigation");await applyTheme("dark");check(await invoke("get_theme")==="dark","dark theme");await applyTheme("light");toggleView();check(cards&&el("heading").hidden,"card view");toggleView();edit();el("f-notes").value="Изменено";const updated=await saveEntry();check(updated?.Notes==="Изменено","edit failed");await select(saved.Id,true);check(entry.Notes==="Изменено"&&entry.Photos.length===2,"persistence");
 // New v5 end-to-end checks use the same staged catalog as the legacy regression checks.
 await refreshCollections();showCollectionDialog("new");el("collection-name").value="Клиент: QA";await submitCollection();const group=collections.find(c=>c.name==="Клиент: QA");check(group&&group.count===0,"collection create");
 checked=new Set([id,saved.Id]);updateChecks();showCollectionDialog("add");el("collection-select").value=group.id;await submitCollection();check(collections.find(c=>c.id===group.id)?.count===2,"collection add");
 await enterCollection(group.id);check(rows.length===2&&collectionId===group.id,"collection filter");checked=new Set(rows.map(r=>r.Id));updateChecks();showCompare();check(el("compare-dialog").open&&el("compare-table").innerText.includes("Цена за м²")&&el("compare-table").querySelectorAll("thead th").length===3&&el("compare-table").innerText.includes(rub(250000))&&[...el("compare-table").querySelectorAll("td.best")].some(n=>n.textContent===rub(250000)),"compare");el("compare-dialog").close();
 showCollectionDialog("rename");el("collection-name").value="Клиент: QA — 2";await submitCollection();check(collections.find(c=>c.id===group.id)?.name==="Клиент: QA — 2","collection rename");
 await select(saved.Id,true);edit();el("f-price").value="13 млн";const newPrice=await saveEntry();check(newPrice?.Price==="13 млн","price update");const history=await invoke("price_history",{id:saved.Id});check(history.length===2&&history[0].old_price===12500000&&history[0].new_price===13000000,"price history numeric");
 edit();el("f-price").value="13 000 000 ₽";await saveEntry();check((await invoke("price_history",{id:saved.Id})).length===2,"price history same price");
 checked=new Set([id]);updateChecks();const rem=removeCollection();setTimeout(()=>el("confirm-yes").click(),30);await rem;check(rows.length===1&&collections.find(c=>c.id===group.id)?.count===1,"collection remove");
 showCollectionDialog("rename");const del=deleteCollection();setTimeout(()=>el("confirm-yes").click(),30);await del;check(!collections.some(c=>c.id===group.id)&&rows.length===initial+1,"collection delete non destructive");
 await showBackup();check(el("backup-dialog").open,"backup panel");await makeBackup();check(el("backup-status").textContent.includes("Последняя полная копия"),"automatic/manual SQLite backup");el("backup-dialog").close();await select(saved.Id,true);
 const artifacts=await invoke("test_artifacts",{ids:rows.map(r=>r.Id)});check(artifacts[0]===initial+1&&artifacts[1]===initial+1,"backup/export");const promise=deleteEntry();setTimeout(()=>el("confirm-yes").click(),30);check(await promise,"delete failed");check(rows.length===initial,"delete count");await newEntry(true);el("f-title").value="Дубликат";el("f-link").value=legacy.Link;check(await saveEntry()===null,"duplicate accepted");check(el("msg").textContent.includes("уже есть"),"duplicate warning");await cancel();await select(id,true);await invoke("test_report",{report:JSON.stringify({ok:true,checks:["migration","photo","Russian search","price filter","add","save","gallery","theme","card view","edit","backup","xlsx","restore merge","delete","duplicate","collection create","collection add","collection filter","comparison","collection rename","price change","price formatting not counted","collection remove","collection delete preserves objects","full SQLite backup"],count:rows.length})});tell("UI test PASS");
}
init();
