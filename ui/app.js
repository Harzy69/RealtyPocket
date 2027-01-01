"use strict";
const el=id=>document.getElementById(id);
const invoke=(name,args={})=>window.__TAURI__.core.invoke(name,args);
const fields={Title:"title",Link:"link",Complex:"complex",Address:"address",Price:"price",Area:"area",Rooms:"rooms",Status:"status",Notes:"notes",Description:"description"};
const blank=()=>({Id:"",Title:"",Link:"",Complex:"",Address:"",Price:"",Area:"",Rooms:"",Status:"Новый",Notes:"",Description:"",Photo:"",Updated:"",Photos:[],Tags:[],CustomFields:[],Latitude:null,Longitude:null,Availability:"unknown",CheckedAt:"",ReminderAt:""});
let rows=[],selectedId="",checked=new Set(),status="",cards=false,entry=null,draft=null,editing=false,dirty=false,busy=false,galleryIndex=0,request=0,selectionRequest=0,lastCheck=-1,searchTimer;
const thumbnails=new Map(),pendingThumbs=new Set();let thumbEpoch=0;
function tell(msg,error=false){el("msg").textContent=String(msg);el("msg").title=String(msg);el("msg").classList.toggle("error",error);}
function fail(e){tell(e,true);}
function text(tag,value,cls){const t=document.createElement(tag);t.textContent=value??"";if(cls)t.className=cls;return t;}
function formatPrice(s){if(!s)return "Не указана";if(/^\d+$/.test(s))return Number(s).toLocaleString("ru-RU")+" ₽";return s;}
function dateText(s){try{return new Date(s).toLocaleDateString("ru-RU")}catch{return s||""}}
function src(p){if(!p?.Data)return "";const t=p.Data.startsWith("iVBOR")?"png":p.Data.startsWith("R0lGOD")?"gif":p.Data.startsWith("UklGR")?"webp":"jpeg";return "data:image/"+t+";base64,"+p.Data;}
function filters(){return {query:el("search").value,status,collection_id:collectionId,min_price:el("min-price").value,max_price:el("max-price").value,min_area:el("min-area").value,max_area:el("max-area").value,rooms:el("rooms-filter").value,complex:el("complex-filter").value,address:el("address-filter").value,tag:el("tag-filter").value,custom_name:el("custom-name-filter").value,custom_value:el("custom-value-filter").value,...propertyFilters()};}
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
  if(cards){const t=text("div","Нет фото","listing-thumb");const d=document.createElement("div");d.className="listing-detail";d.append(text("strong",a.Title),text("small",(a.Address||a.Complex)+(typeof a.DistanceKm==="number"?" · "+a.DistanceKm.toFixed(2)+" км":"")),text("div",formatPrice(a.Price)+" · "+(a.Area||"—")+" м² · "+(a.Rooms||"—")+" комн."),text("div",a.Status,"stat"));r.append(t,d);if(a.PhotoCount>0)thumbs.push([a.Id,t]);}
  else appendWorkspaceCells(r,a);
  r.onclick=e=>{if(e.ctrlKey||e.shiftKey){toggleCheck(a.Id,i,e.shiftKey);return}select(a.Id).catch(fail);};fragment.append(r);
 }
 el("rows").replaceChildren(fragment);el("empty").hidden=rows.length!==0;for(const [id,n] of thumbs)getThumb(id,n);updateActions();
}
async function reload(resetScroll=true){let token=++request;try{const data=await invoke("catalog",{filters:filters()});if(token!==request)return;
 rows=sortWorkspaceRows(data.rows);el("total").textContent=data.total.toLocaleString("ru-RU");el("favorite").textContent=data.favorite;el("review").textContent=data.review;el("subtitle").textContent=collectionId?"Подборка: "+(collections.find(c=>c.id===collectionId)?.name||"")+" · "+rows.length+" в выдаче":data.total+" сохранённых объектов · ваш личный архив";
 for(const n of document.querySelectorAll(".navbtn[data-status]")){n.querySelector("span").textContent=n.dataset.status?data.status_counts[n.dataset.status]||0:data.total;n.classList.toggle("active",!collectionId&&n.dataset.status===status);}
 el("count").textContent=rows.length+" из "+(collectionId?(collections.find(c=>c.id===collectionId)?.count??rows.length):data.total);const visible=new Set(rows.map(r=>r.Id));checked=new Set([...checked].filter(id=>visible.has(id)));lastCheck=-1;
 if(resetScroll)el("viewport").scrollTop=0;updateChecks();render();updateMapStatus();refreshWorkspaceHeader();return data;
 }catch(e){if(token===request)fail(e);throw e;}}
function fillForm(e){for(const [k,id]of Object.entries(fields))el("f-"+id).value=e[k]??"";fillExtras(e);fillPropertyFields(e);}
function readForm(){for(const [k,id]of Object.entries(fields))draft[k]=el("f-"+id).value;readExtras(draft);readPropertyFields(draft);return draft;}
function activeGallery(){return (editing?draft:entry)?.Photos||[];}
function renderGallery(){const gallery=activeGallery();galleryIndex=Math.min(Math.max(0,galleryIndex),Math.max(0,gallery.length-1));const p=gallery[galleryIndex];el("photo").hidden=!p;el("photo-placeholder").hidden=!!p;if(p){el("photo").src=src(p);}else el("photo").removeAttribute("src");el("gallery-label").textContent=p?(galleryIndex+1)+"/"+gallery.length+" · "+p.Kind:"—";el("photo-count").textContent=gallery.length+" фото";el("prev").disabled=el("next").disabled=gallery.length<2;el("remove-photo").disabled=!p;}
function renderInspector(){el("inspector-label").textContent=editing?(draft?.Id?"Редактирование":"Новый объект"):"Карточка объекта";el("preview").hidden=editing;el("editor").hidden=!editing;el("preview-actions").hidden=editing;el("editor-actions").hidden=!editing;el("edit").disabled=el("delete").disabled=!entry;el("open-link").disabled=!entry?.Link;
 el("preview-title").textContent=entry?.Title||"Выберите объект";el("preview-address").textContent=[entry?.Complex,entry?.Address].filter(Boolean).join(" · ");el("preview-price").textContent=entry?formatPrice(entry.Price):"";el("preview-info").textContent=entry?[entry.Area?entry.Area+" м²":"",entry.Rooms?entry.Rooms+" комн.":""].filter(Boolean).join(" · "):"";el("preview-status").textContent=entry?.Status||"";el("preview-status").hidden=!entry;el("preview-notes").textContent=entry?.Notes||"Нет заметок";el("preview-desc").textContent=entry?.Description||"Нет описания";renderGallery();if(!editing){renderHistory();renderExtras();renderPropertyCheck();}updateActions();updateReliabilityControls();}
function confirmAction(message){const d=el("confirm");el("confirm-text").textContent=message;return new Promise(resolve=>{let done=false;const finish=v=>{if(done)return;done=true;d.close();resolve(v);};el("confirm-no").onclick=()=>finish(false);el("confirm-yes").onclick=()=>finish(true);d.oncancel=e=>{e.preventDefault();finish(false);};d.showModal();});}
async function canDiscard(){if(busy||batchWorking)return false;return !editing||!dirty||await confirmAction("Отменить несохранённые изменения?");}
async function select(id,force=false){if((busy||batchWorking)&&!force)return;if(id===selectedId&&!editing&&!force)return;if(!force&&!await canDiscard())return;
 const token=++selectionRequest;const e=await invoke("detail",{id});if(token!==selectionRequest)return;
 entry=e;selectedId=id;draft=null;editing=dirty=false;galleryIndex=0;renderInspector();render();el("inspector-content").scrollTop=0;}
async function newEntry(force=false){if((busy||batchWorking)&&!force)return;if(!force&&!await canDiscard())return;selectionRequest++;entry=null;selectedId="";draft=blank();editing=true;dirty=false;galleryIndex=0;fillForm(draft);renderInspector();render();el("inspector-content").scrollTop=0;el("f-title").focus();}
function edit(){if(!entry||busy||batchWorking)return;draft=structuredClone(entry);editing=true;dirty=false;galleryIndex=0;fillForm(draft);renderInspector();el("inspector-content").scrollTop=0;}
async function cancel(){if(busy||!await canDiscard())return;draft=null;editing=dirty=false;galleryIndex=0;renderInspector();}
async function guarded(fn){if(busy)return;busy=true;const buttons=["save","fetch","add-photo","add-plan","add","browser","delete","backup","restore","export"];buttons.forEach(id=>el(id).disabled=true);updateReliabilityControls();try{return await fn();}catch(e){fail(e);return null}finally{busy=false;buttons.forEach(id=>el(id).disabled=false);el("delete").disabled=!entry;updateActions();updateReliabilityControls();}}
async function saveEntry(){if(!draft||!editing)return null;return guarded(async()=>{readForm();const changedIdentity=!draft.Id||["Link","Title","Address","Complex","Rooms","Area"].some(k=>draft[k]!==entry?.[k]);if(changedIdentity&&!await probableDuplicate(draft))return null;const isNew=!draft.Id,group=collectionId;const saved=await invoke("save",{entry:draft});let warning="";if(isNew&&group){try{await invoke("add_to_collection",{id:group,entryIds:[saved.Id]});}catch(e){warning="Объект сохранён, но не добавлен в подборку: "+String(e);}}entry=saved;selectedId=saved.Id;draft=null;editing=dirty=false;galleryIndex=0;thumbEpoch++;thumbnails.clear();checked=new Set();await refreshCollections();await refreshTags();await reload();renderInspector();await refreshReminders();tell(warning||"Объект сохранён.",!!warning);return saved;});}
async function deleteEntry(){if(!entry||busy)return false;const id=entry.Id;if(!await confirmAction("Удалить объект «"+entry.Title+"» из каталога?"))return false;return guarded(async()=>{await invoke("delete",{id});entry=null;selectedId="";draft=null;editing=dirty=false;galleryIndex=0;checked.delete(id);thumbEpoch++;thumbnails.clear();await refreshCollections();await refreshTags();await reload();renderInspector();await refreshReminders();tell("Объект удалён.");return true;});}
function applyImport(e){readForm();for(const k of Object.keys(fields))if(e[k]&&k!=="Status")draft[k]=e[k];if(e.Photos?.length&&!draft.Photos.length)draft.Photos=e.Photos.slice(0,12);fillForm(draft);dirty=true;galleryIndex=0;renderGallery();tell("Проверьте извлечённые данные. Объект не сохранён автоматически.");}
async function importBrowser(){if(busy)return;if(!editing||draft?.Id)await newEntry();if(!editing||draft?.Id)return;return guarded(async()=>{const e=await invoke("import_clipboard");applyImport(e);});}
async function fetchUrl(){if(!editing||busy)return;return guarded(async()=>{tell("Загружаю страницу…");const e=await invoke("import_url",{url:el("f-link").value});applyImport(e);});}
async function addPhotos(kind){if(!editing||busy)return;let left=12-draft.Photos.length;if(left<1){tell("Не более 12 изображений.",true);return;}return guarded(async()=>{const r=await invoke("pick_photos",{kind,remaining:left});if(r.photos.length){draft.Photos.push(...r.photos);galleryIndex=draft.Photos.length-1;dirty=true;renderGallery();tell("Добавлено: "+r.photos.length+". Не обработано: "+r.errors+".");}else if(r.errors)tell("Не удалось открыть выбранные изображения.",true);});}
async function applyTheme(theme,persist=true){document.body.classList.toggle("dark",theme==="dark");el("theme").textContent=theme==="dark"?"☀ Светлая тема":"☾ Тёмная тема";if(persist)await invoke("set_theme",{theme});}
function toggleView(persist=true){cards=!cards;applyWorkspaceView();if(persist)saveWorkspacePrefs().catch(fail);}
function reset(){for(const id of ["search","min-price","max-price","min-area","max-area","rooms-filter","complex-filter","address-filter","tag-filter","custom-name-filter","custom-value-filter"])el(id).value="";status="";resetPropertyFilters();reload().catch(()=>{});}
el("viewport").addEventListener("scroll",render,{passive:true});window.addEventListener("resize",render);
for(const id of ["search","min-price","max-price","min-area","max-area","complex-filter","address-filter","tag-filter","custom-name-filter","custom-value-filter"]){el(id).addEventListener("input",()=>{clearTimeout(searchTimer);searchTimer=setTimeout(()=>reload().catch(()=>{}),130);});}
el("rooms-filter").onchange=()=>reload().catch(()=>{});el("availability-filter").onchange=()=>reload().catch(fail);for(const n of document.querySelectorAll(".navbtn[data-status]"))n.onclick=async()=>{if(busy||batchWorking||!await canDiscard())return;if(editing)clearSelected();showCatalog();collectionId="";status=n.dataset.status;renderCollections();reload().catch(()=>{});};
el("select-all").onchange=e=>{checked=e.target.checked?new Set(rows.map(r=>r.Id)):new Set();updateChecks();render();};
el("filters-toggle").onclick=()=>{el("filter-panel").hidden=!el("filter-panel").hidden;render();};el("reset").onclick=reset;el("view").onclick=toggleView;
el("add").onclick=()=>newEntry().catch(fail);el("edit").onclick=edit;el("cancel").onclick=()=>cancel().catch(fail);el("editor").onsubmit=e=>{e.preventDefault();saveEntry();};el("delete").onclick=()=>deleteEntry().catch(fail);
for(const id of Object.values(fields))el("f-"+id).addEventListener("input",()=>{if(editing)dirty=true;});
el("browser").onclick=()=>importBrowser().catch(fail);el("fetch").onclick=fetchUrl;el("add-photo").onclick=()=>addPhotos("Фото");el("add-plan").onclick=()=>addPhotos("Планировка");
el("prev").onclick=()=>{const g=activeGallery();if(g.length){galleryIndex=(galleryIndex+g.length-1)%g.length;renderGallery();}};el("next").onclick=()=>{const g=activeGallery();if(g.length){galleryIndex=(galleryIndex+1)%g.length;renderGallery();}};
el("remove-photo").onclick=()=>{if(editing&&draft.Photos.length){draft.Photos.splice(galleryIndex,1);dirty=true;renderGallery();}};
el("theme").onclick=()=>applyTheme(document.body.classList.contains("dark")?"light":"dark").catch(fail);
el("open-link").onclick=()=>{if(entry?.Link)invoke("open_link",{url:entry.Link}).catch(fail);};el("datafolder").onclick=()=>invoke("open_data_folder").catch(fail);
el("backup").onclick=()=>guarded(async()=>{const r=await invoke("backup");if(r)tell(r);});el("restore").onclick=async()=>{if(!await confirmAction("Добавить отсутствующие записи из резервной копии? Текущие записи не будут заменены."))return;guarded(async()=>{const r=await invoke("restore");if(r){await refreshCollections();await refreshSavedSearches();await refreshTags();await reload();tell(r);}});};
el("export").onclick=()=>guarded(async()=>{const ids=checked.size?[...checked]:rows.map(r=>r.Id);const r=await invoke("excel_export",{ids});if(r)tell(r);});
window.addEventListener("beforeunload",e=>{if(editing&&dirty){e.preventDefault();e.returnValue="";}});
async function init(){try{const theme=await invoke("get_theme");await applyTheme(theme,false);await refreshCollections();await refreshSavedSearches();await refreshTags();await refreshReminders();await loadWorkspacePrefs();await loadReliability();await reload();if(rows.length)await select(rows[0].Id,true);else await newEntry(true);tell("Готово");if(await invoke("test_mode"))await uiTest();else await showDashboard(true);}catch(e){fail(e);try{await invoke("test_report",{report:JSON.stringify({ok:false,error:String(e)})});}catch{}}}

let collections=[],collectionId="",collectionMode="",pendingIds=[],historyRequest=0;
function actionIds(){return checked.size?[...checked]:(!editing&&rows.some(r=>r.Id===selectedId)?[selectedId]:[]);}
function updateActions(){
 const ids=actionIds();
 el("collection-add").disabled=busy||!ids.length;
 el("collection-remove").hidden=!collectionId;el("collection-remove").disabled=busy||editing||batchWorking||!ids.length;
 el("compare").disabled=checked.size<2||checked.size>6;updateClientActions();updateBatchButton();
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
 el("collection-manage").hidden=!collectionId;updateClientActions();
}
function clearSelected(){
 selectionRequest++;entry=null;selectedId="";draft=null;editing=dirty=false;galleryIndex=0;el("history-box").open=false;renderInspector();render();
}
async function enterCollection(id){
 if(busy||batchWorking||!await canDiscard())return;showCatalog();
 collectionId=id;status="";checked.clear();clearSelected();
 renderCollections();const loaded=await reload();if(loaded&&collectionId===id&&!editing&&rows.length)await select(rows[0].Id,true);
}
function showCollectionDialog(mode){
 if(busy||batchWorking||editing)return;collectionMode=mode;pendingIds=mode==="add"||mode==="create-add"?actionIds():[];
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
 if(!collectionId||busy||batchWorking||editing)return;
 const ids=actionIds(),group=collectionId;if(!ids.length)return;
 if(!await confirmAction("Убрать выбранные объекты из подборки? В общем каталоге они останутся."))return;
 return guarded(async()=>{const count=await invoke("remove_from_collection",{id:group,entryIds:ids});checked.clear();await refreshCollections();await reload(false);
 if(!rows.some(r=>r.Id===selectedId)){clearSelected();if(rows.length)await select(rows[0].Id,true);}tell("Убрано из подборки: "+count+".");});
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
 ["Комнат",r=>r.Rooms||"—"],["ЖК",r=>r.Complex||"—"],["Адрес",r=>r.Address||"—"],["Статус",r=>r.Status||"—"],["Актуальность",r=>availabilityText(r.Availability)]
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


let savedSearches=[],savedSearchMode="new",bulkReview=null,bulkSelected=new Set(),bulkPage=0;
const filterFields={"query":"search","min_price":"min-price","max_price":"max-price","min_area":"min-area","max_area":"max-area","rooms":"rooms-filter","complex":"complex-filter","address":"address-filter","tag":"tag-filter","custom_name":"custom-name-filter","custom_value":"custom-value-filter"};
function editCustomField(name="",value=""){
 const row=text("div","","extra-row"),n=document.createElement("input"),v=document.createElement("input"),b=text("button","✕");
 n.placeholder="Поле";n.setAttribute("aria-label","Название поля");n.maxLength=80;n.value=name;
 v.placeholder="Значение";v.setAttribute("aria-label","Значение поля");v.maxLength=1000;v.value=value;
 b.type="button";b.title="Убрать поле";b.setAttribute("aria-label","Убрать поле");b.onclick=()=>{row.remove();dirty=true;};
 n.oninput=v.oninput=()=>dirty=true;row.append(n,v,b);el("custom-editor").append(row);
}
function fillExtras(e){el("f-tags").value=(e.Tags||[]).join(", ");el("custom-editor").replaceChildren();for(const f of e.CustomFields||[])editCustomField(f.Name,f.Value);}
function readExtras(e){e.Tags=el("f-tags").value.split(",").map(x=>x.trim()).filter(Boolean);e.CustomFields=[...el("custom-editor").querySelectorAll(".extra-row")].map(r=>{const [n,v]=r.querySelectorAll("input");return {Name:n.value.trim(),Value:v.value.trim()};}).filter(f=>f.Name||f.Value);}
function renderExtras(){
 const g=el("preview-tags"),c=el("preview-custom"),tags=entry?.Tags||[],custom=entry?.CustomFields||[];
 el("preview-extra").hidden=!entry||(!tags.length&&!custom.length);g.replaceChildren();c.replaceChildren();
 if(!tags.length)g.append(text("small","Нет тегов"));
 for(const tag of tags){const b=text("button",tag);b.type="button";b.title="Фильтр по тегу";b.onclick=()=>{el("tag-filter").value=tag;el("filter-panel").hidden=false;reload().catch(fail);};g.append(b);}
 if(!custom.length)c.append(text("small","Нет дополнительных полей"));
 for(const f of custom){const row=document.createElement("div");row.append(text("dt",f.Name),text("dd",f.Value));c.append(row);}
}
async function refreshTags(){const tags=await invoke("list_tags");el("tag-options").replaceChildren(...tags.map(tag=>{const o=document.createElement("option");o.value=tag;return o;}));}
async function refreshSavedSearches(){
 const prior=el("saved-search-select").value;savedSearches=await invoke("list_saved_searches");
 const select=el("saved-search-select"),none=document.createElement("option");none.value="";none.textContent="Выберите поиск";select.replaceChildren(none);
 for(const x of savedSearches){const o=document.createElement("option");o.value=x.id;o.textContent=x.name;select.append(o);}
 if(savedSearches.some(x=>x.id===prior))select.value=prior;updateSavedSearchButtons();
}
function updateSavedSearchButtons(){const enabled=!!el("saved-search-select").value;el("saved-search-rename").disabled=!enabled;el("saved-search-delete").disabled=!enabled;}
async function loadSavedSearch(id){
 if(busy||batchWorking)return;showCatalog();
 const search=savedSearches.find(s=>s.id===id);if(!search)return;
 const f=search.filters||{};if(f.collection_id&&!collections.some(c=>c.id===f.collection_id)){el("saved-search-select").value="";updateSavedSearchButtons();tell("Подборка сохранённого поиска удалена. Создайте новый поиск.",true);return;}
 if(!await canDiscard()){el("saved-search-select").value="";updateSavedSearchButtons();return;}
 collectionId=f.collection_id||"";status=f.status||"";checked.clear();clearSelected();
 for(const [k,v] of Object.entries(filterFields))el(v).value=f[k]||"";loadPropertyFilters(f);
 el("filter-panel").hidden=false;renderCollections();const loaded=await reload();if(loaded&&!editing&&el("saved-search-select").value===id&&rows.length)await select(rows[0].Id,true);
 tell("Загружен поиск «"+search.name+"».");
}
function openSavedSearchDialog(mode){
 savedSearchMode=mode;const s=savedSearches.find(x=>x.id===el("saved-search-select").value);
 if(mode==="rename"&&!s)return;
 el("saved-search-title").textContent=mode==="rename"?"Переименовать поиск":"Сохранить текущие фильтры";
 el("saved-search-name").value=mode==="rename"?s.name:"";el("saved-search-error").textContent="";
 el("saved-search-dialog").showModal();el("saved-search-name").focus();
}
async function submitSavedSearch(){
 const input=el("saved-search-name").value.trim();const b=el("saved-search-submit");if(!input)return;
 b.disabled=true;try{let id=el("saved-search-select").value;
 if(savedSearchMode==="new"){const made=await invoke("create_saved_search",{name:input,filters:filters()});id=made.id;}
 else{await invoke("rename_saved_search",{id,name:input});}
 el("saved-search-dialog").close();await refreshSavedSearches();el("saved-search-select").value=id;updateSavedSearchButtons();tell("Поиск сохранён.");
 }catch(e){el("saved-search-error").textContent=String(e);}finally{b.disabled=false;}
}
async function removeSavedSearch(){
 const s=savedSearches.find(x=>x.id===el("saved-search-select").value);if(!s)return;
 if(!await confirmAction("Удалить сохранённый поиск «"+s.name+"»? Объекты не изменятся."))return;
 await invoke("delete_saved_search",{id:s.id});await refreshSavedSearches();tell("Поиск удалён.");
}
async function probableDuplicate(e){
 const matches=await invoke("duplicate_matches",{entry:e});
 if(!matches?.length||matches.some(m=>m.exact))return true;
 const sample=matches.slice(0,3).map(m=>"• "+m.title+" ("+m.reason+")").join("\n");
 return await confirmAction("В каталоге есть похожие объекты:\n"+sample+"\nСохранить отдельную карточку?");
}
function bulkMatches(row){return bulkReview?.dupes.get(row.row)||[];}
function bulkExact(row){return bulkMatches(row).some(x=>x.exact);}
function bulkSafe(){return (bulkReview?.preview.rows||[]).filter(r=>r.entry&&!bulkMatches(r).length).map(r=>r.row);}
function toggleBulkCount(){const n=bulkSelected.size;el("bulk-count").textContent="Выбрано: "+n;el("bulk-save").disabled=n===0;}
function renderBulk(){
 const body=el("bulk-rows"),preview=bulkReview.preview,rows=preview.rows,size=60,start=bulkPage*size;
 body.replaceChildren();
 for(const r of rows.slice(start,start+size)){
   const tr=document.createElement("tr"),cb=document.createElement("input");cb.type="checkbox";cb.checked=bulkSelected.has(r.row);cb.disabled=!r.entry||bulkExact(r);cb.setAttribute("aria-label","Строка "+r.row);cb.onchange=()=>{if(cb.checked)bulkSelected.add(r.row);else bulkSelected.delete(r.row);toggleBulkCount();};
   const choice=document.createElement("td");choice.append(cb);tr.append(choice,text("td",String(r.row)));
   const e=r.entry;const info=text("td",e?.Title||"—");if(e?.Complex)info.append(text("small",e.Complex));tr.append(info,text("td",e?formatPrice(e.Price)+" · "+(e.Area||"—")+" м²":"—"));
   const state=document.createElement("td"),matches=bulkMatches(r);
   if(!e){state.append(text("b","Ошибка","invalid"));for(const msg of r.errors||[])state.append(text("small",msg));}
   else if(bulkExact(r)){state.append(text("b","Уже в базе","invalid"));for(const m of matches.filter(m=>m.exact).slice(0,3))state.append(text("small",m.title+" · "+m.reason));}
   else if(matches.length){state.append(text("b","Похожий объект","probable"));for(const m of matches.slice(0,3))state.append(text("small",m.title+" · "+m.reason));}
   else state.append(text("b","Готов к импорту"));
   for(const warning of r.warnings||[])state.append(text("small",warning));
   tr.append(state);body.append(tr);
 }
 el("bulk-page").textContent=(bulkPage+1)+" / "+Math.max(1,Math.ceil(rows.length/size));el("bulk-prev").disabled=bulkPage===0;el("bulk-next").disabled=start+size>=rows.length;
 toggleBulkCount();
}
function showBulk(review){
 bulkReview={preview:review.preview,dupes:new Map(review.duplicates||[])};bulkPage=0;bulkSelected=new Set(bulkSafe());
 const p=review.preview;el("bulk-summary").textContent="Строк: "+p.total+" · корректных: "+p.valid+" · ошибочных: "+p.invalid+". Точные дубли не будут добавлены; похожие по умолчанию исключены.";
 el("bulk-notes").textContent=(p.warnings||[]).join(" · ");el("bulk-error").textContent="";renderBulk();el("bulk-dialog").showModal();
}
async function openBulk(){
 const b=el("bulk-import");b.disabled=true;try{const review=await invoke("bulk_preview");if(review)showBulk(review);}catch(e){fail(e);}finally{b.disabled=false;}
}
async function submitBulk(){
 if(!bulkReview||!bulkSelected.size)return;
 const entries=bulkReview.preview.rows.filter(r=>r.entry&&bulkSelected.has(r.row)&&!bulkExact(r)).map(r=>r.entry);
 if(!entries.length)return;const b=el("bulk-save");b.disabled=true;el("bulk-error").textContent="";
 try{const [added,skipped]=await invoke("bulk_save",{entries});el("bulk-dialog").close();await refreshCollections();await refreshTags();await reload();tell("Добавлено: "+added+". Пропущено: "+skipped+".");return {added,skipped};}
 catch(e){el("bulk-error").textContent=String(e);return null;}finally{toggleBulkCount();}
}
el("custom-add").onclick=()=>{if(el("custom-editor").children.length<30){editCustomField();dirty=true;}else tell("Не более 30 дополнительных полей.",true);};
el("f-tags").oninput=()=>dirty=true;
el("saved-search-new").onclick=()=>openSavedSearchDialog("new");
el("saved-search-rename").onclick=()=>openSavedSearchDialog("rename");
el("saved-search-delete").onclick=()=>removeSavedSearch().catch(fail);
el("saved-search-select").onchange=()=>{updateSavedSearchButtons();if(el("saved-search-select").value)loadSavedSearch(el("saved-search-select").value).catch(fail);};
el("saved-search-form").onsubmit=e=>{e.preventDefault();submitSavedSearch().catch(fail);};
el("saved-search-cancel").onclick=()=>el("saved-search-dialog").close();
el("bulk-import").onclick=()=>openBulk().catch(fail);el("bulk-close").onclick=el("bulk-cancel").onclick=()=>el("bulk-dialog").close();
el("bulk-safe").onclick=()=>{bulkSelected=new Set(bulkSafe());renderBulk();};el("bulk-clear").onclick=()=>{bulkSelected.clear();renderBulk();};
el("bulk-prev").onclick=()=>{bulkPage--;renderBulk();};el("bulk-next").onclick=()=>{bulkPage++;renderBulk();};el("bulk-save").onclick=()=>submitBulk().catch(fail);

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
 const artifacts=await invoke("test_artifacts",{ids:rows.map(r=>r.Id)});check(artifacts[0]===initial+1&&artifacts[1]===initial+1,"backup/export");const promise=deleteEntry();setTimeout(()=>el("confirm-yes").click(),30);check(await promise,"delete failed");check(rows.length===initial,"delete count");await newEntry(true);el("f-title").value="Дубликат";el("f-link").value=legacy.Link;check(await saveEntry()===null,"duplicate accepted");check(el("msg").textContent.includes("уже есть"),"duplicate warning");await cancel();await select(id,true);
 // Stage 1: tags / custom fields / saved searches / duplicate and bulk preview.
 edit();el("f-tags").value="Метро, Сдача 2027";if(![...el("custom-editor").querySelectorAll(".extra-row input:first-child")].some(n=>n.value==="Этаж"))editCustomField("Этаж","12");const extras=await saveEntry();check(extras?.Tags.includes("Метро")&&extras.CustomFields.some(f=>f.Name==="Этаж"&&f.Value==="12"),"metadata save");
 await select(id,true);check(entry.Tags.includes("Метро")&&entry.CustomFields.some(f=>f.Name==="Этаж"),"metadata reload");el("tag-filter").value="метро";await reload();check(rows.length===1&&rows[0].Id===id,"tag filter");
 el("tag-filter").value="";el("custom-name-filter").value="этаж";el("custom-value-filter").value="12";await reload();check(rows.length===1&&rows[0].Id===id,"custom filter");
 openSavedSearchDialog("new");el("saved-search-name").value="QA Поиск";await submitSavedSearch();const search=savedSearches.find(s=>s.name==="QA Поиск");check(search?.filters.custom_name==="этаж","saved search create");
 reset();await reload();check(rows.length===initial,"clear filters");await loadSavedSearch(search.id);check(rows.length===1&&rows[0].Id===id,"saved search apply");el("saved-search-select").value=search.id;openSavedSearchDialog("rename");el("saved-search-name").value="QA Поиск 2";await submitSavedSearch();check(savedSearches.some(s=>s.id===search.id&&s.name==="QA Поиск 2"),"saved search rename");el("saved-search-select").value=search.id;const rs=removeSavedSearch();setTimeout(()=>el("confirm-yes").click(),30);await rs;check(!savedSearches.some(s=>s.id===search.id),"saved search delete");reset();await reload();
 const dup=await invoke("duplicate_matches",{entry:{...blank(),Title:"Tracking test",Link:legacy.Link+"?utm_source=qa"}});check(dup.some(d=>d.exact&&d.id===id),"tracking duplicate");
 const xr=await invoke("test_bulk_preview");showBulk(xr);check(xr.preview.valid>=1&&xr.preview.invalid>=1&&xr.duplicates.some(([_,ds])=>ds.some(d=>d.exact))&&bulkSelected.size===1,"bulk preview valid/error/duplicate");const imported=await submitBulk();check(imported?.added===1&&rows.length===initial+1,"bulk add-only");const importedId=rows.find(r=>r.Title==="QA Импорт")?.Id;check(importedId,"bulk row");await select(importedId,true);const removeImported=deleteEntry();setTimeout(()=>el("confirm-yes").click(),30);check(await removeImported,"cleanup import");await select(id,true);
 // Stage 2: coordinates, radius, manual availability, due reminders and calculators.
 edit();el("f-latitude").value="55,75";el("f-longitude").value="37,62";el("f-reminder").value=localToday();const located=await saveEntry();check(located?.Latitude===55.75&&located.Longitude===37.62&&located.ReminderAt===localToday(),"coordinates/reminder persistence");
 await select(id,true);showCheck();el("check-value").value="available";const checkedProperty=await recordCheck();check(checkedProperty?.Availability==="available"&&checkedProperty.CheckedAt,"manual availability check");
 const events=await invoke("check_history",{id});check(events.some(e=>e.availability==="available"),"availability history");
 await refreshReminders();check(reminderRows.some(r=>r.entry_id===id),"due reminders");const artifacts7=await invoke("test_artifacts",{ids:[id]});check(artifacts7[1]===1&&artifacts7[0]===initial,"v7 export and backup");
 showMap();check(el("map-dialog").open&&el("geo-map").children.length>0,"local coordinate map");el("radius-lat").value="55.75";el("radius-lon").value="37.62";el("radius-km").value="1";check(await applyRadius()&&rows.some(r=>r.Id===id),"radius includes center");el("radius-lat").value="0";el("radius-lon").value="0";check(await applyRadius()&&rows.length===0,"radius excludes distant objects");el("map-dialog").close();reset();await reload();
 openSavedSearchDialog("new");el("saved-search-name").value="QA Геопоиск";radiusFilter={lat:55.75,lon:37.62,km:1};await submitSavedSearch();const geoSearch=savedSearches.find(s=>s.name==="QA Геопоиск");check(geoSearch?.filters.radius_km===1,"saved radius");reset();await reload();await loadSavedSearch(geoSearch.id);check(rows.some(r=>r.Id===id)&&radiusFilter?.km===1,"restore radius");el("saved-search-select").value=geoSearch.id;const gone=removeSavedSearch();setTimeout(()=>el("confirm-yes").click(),30);await gone;reset();await reload();await select(id,true);
 showFinance(true);el("finance-price").value="12000000";el("finance-down").value="2000000";el("finance-months").value="120";el("finance-rate").value="0";const mortgage=await calculateFinance();check(mortgage?.loan_amount===10000000&&mortgage.overpayment===0&&Math.abs(mortgage.monthly_payment-83333.33)<0.02,"mortgage zero rate");el("finance-kind").value="installment";financeKind();el("finance-months").value="10";const installment=await calculateFinance();check(installment?.remaining===10000000&&installment.monthly_payment===1000000,"installment math");el("finance-down").value="13000000";check(await calculateFinance()===null&&el("finance-error").textContent,"invalid finance input");el("finance-dialog").close();
 edit();el("f-reminder").value="";await saveEntry();await refreshReminders();check(!reminderRows.some(r=>r.entry_id===id),"reminder cleared");
 // Stage 3: client requirements, explicit match-add, and real PDF export.
 showCollectionDialog("new");el("collection-name").value="QA Клиент v8";await submitCollection();const g8=collections.find(c=>c.name==="QA Клиент v8");check(g8&&g8.count===0,"v8 client collection");await enterCollection(g8.id);await showProfile();el("profile-client").value="Внутреннее имя QA";el("profile-budget-max").value="15 млн";el("profile-requirements").value="СЕВЕРНЫЙ";el("profile-note").value="Секретное пожелание QA";const pr=await saveProfile();check(pr?.client_label==="Внутреннее имя QA"&&pr.budget_max==="15 млн","client profile save");
 await showProfile();check(el("profile-note").value==="Секретное пожелание QA","profile reload");el("profile-dialog").close();const matched=await showMatches();check(matched?.some(x=>x.Id===id)&&collections.find(c=>c.id===g8.id)?.count===0,"matching without auto add");matchSelected.add(id);renderMatches();check(await addMatches()===1&&collections.find(c=>c.id===g8.id)?.count===1,"explicit match add");await select(id,true);
 showPdf();check(el("pdf-dialog").open&&!el("pdf-notes").checked&&el("pdf-subtitle").value==="","private fields omitted by default");el("pdf-title").value="Подборка недвижимости QA";el("pdf-subtitle").value="Тестовая презентация";el("pdf-design").value="premium";const pdf=await createPdf(true);check(pdf?.properties===1&&pdf.pages>=1&&pdf.photos>=1,"actual PDF generation");showCollectionDialog("rename");const gdel=deleteCollection();setTimeout(()=>el("confirm-yes").click(),30);await gdel;check(!collections.some(c=>c.id===g8.id)&&rows.some(r=>r.Id===id),"v8 delete keeps catalog");
 // Stage 4: persistent view, stable sorting, dashboard and atomic batch patch.
 await showDashboard(true);check(dashboardVisible&&el("dashboard-panel").children.length>0&&el("page-title").textContent==="Обзор каталога","dashboard home");const stats=await invoke("dashboard",{today:localToday()});check(stats.total===initial&&stats.price_known>=1&&stats.recent_updated.length>=1,"dashboard real totals");showCatalog();await reload();
 showColumns();const priceM2=el("columns-list").querySelector('input[value="price_m2"]');priceM2.checked=true;el("sort-field").value="price";el("sort-direction").value="asc";check(await submitColumns(),"view save");const p9=await invoke("ui_preferences");check(p9.columns.includes("price_m2")&&p9.sort==="price"&&p9.direction==="asc","view persisted");check(el("heading").innerText.includes("Цена за м²"),"configured columns");const sorted=rows.filter(r=>typeof r.PriceNum==="number");check(sorted.every((r,i)=>i===0||sorted[i-1].PriceNum<=r.PriceNum),"ascending price sort");
 showColumns();el("columns-reset").click();check(await submitColumns(),"reset view");
 await select(id,true);const beforeBatch=structuredClone(entry);checked=new Set([id]);updateChecks();showBatchEdit();el("batch-add-tags").value="QA пакет";el("batch-reminder-action").value="set";el("batch-reminder-date").value=localToday();const preBatch=await invoke("preview_batch_edit",{ids:[id],patch:makeBatchPatch()});check(preBatch.changed===1&&!(await invoke("detail",{id})).Tags.includes("QA пакет"),"batch preview nonmutating");const batch=await submitBatchEdit(true);check(batch?.changed===1&&entry.Tags.includes("QA пакет")&&entry.ReminderAt===localToday(),"atomic batch applied");check(entry.Price===beforeBatch.Price&&entry.Notes===beforeBatch.Notes&&entry.Link===beforeBatch.Link&&entry.Photos.length===beforeBatch.Photos.length,"batch preserves fields");
 checked=new Set([id]);updateChecks();showBatchEdit();el("batch-remove-tags").value="QA пакет";el("batch-reminder-action").value="clear";check((await submitBatchEdit(true))?.changed===1&&!entry.Tags.includes("QA пакет")&&!entry.ReminderAt,"batch cleanup");
 el("shortcut-help").click();check(el("shortcut-dialog").open&&el("shortcuts-list").children.length===6,"shortcut help");el("shortcut-dialog").close();el("viewport").focus();el("viewport").dispatchEvent(new KeyboardEvent("keydown",{key:"a",code:"KeyA",ctrlKey:true,bubbles:true,cancelable:true}));check(checked.size===rows.length,"shortcut catalog select all");checked.clear();updateChecks();
 // Stage 5: prove essential catalog workflow works without internet and update check is safe/manual.
 check(await setOfflineMode(true)&&await invoke("get_offline_mode")===true,"offline persisted");check(el("fetch").disabled&&el("open-link").disabled&&el("update-check").disabled&&el("map-online").disabled,"offline controls");
 let denied=false;try{await invoke("import_url",{url:"https://example.invalid/offline-probe"});}catch(e){denied=String(e).includes("режим без интернета");}check(denied,"offline backend rejects HTTP");
 let deniedUpdate=false;try{await invoke("check_update");}catch(e){deniedUpdate=String(e).includes("режим без интернета");}check(deniedUpdate,"offline backend rejects update check");
 let deniedLink=false;try{await invoke("open_link",{url:"https://example.invalid/offline-probe"});}catch(e){deniedLink=String(e).includes("режим без интернета");}check(deniedLink,"offline prevents opening URL");
 await reload();check(rows.length===initial,"offline catalog");await select(id,true);check(entry?.Id===id,"offline detail");const offlineArtifacts=await invoke("test_artifacts",{ids:[id]});check(offlineArtifacts[1]===1,"offline backup and export");
 check(await setOfflineMode(false)&&await invoke("get_offline_mode")===false,"return online mode");showUpdates();check(el("update-dialog").open&&!el("update-open").hidden===!!verifiedUpdate,"manual update dialog");const update=await checkUpdates(true);check(update?.state==="available"&&update.latest_version==="10.1.0"&&update.assets[0].sha256.length===64&&update.release_url==="https://github.com/Harzy69/RealtyPocket/releases/tag/v10.1.0","mock update version and digest");el("update-dialog").close();
 await invoke("test_report",{report:JSON.stringify({ok:true,checks:["migration","photo","Russian search","price filter","add","save","gallery","theme","card view","edit","backup","xlsx","restore merge","delete","duplicate","collection create","collection add","collection filter","comparison","collection rename","price change","price formatting not counted","collection remove","collection delete preserves objects","full SQLite backup","tags and custom fields save","metadata reload","tag filter","custom filter","saved search create","saved search apply","saved search rename","saved search delete","tracking duplicate","bulk preview","bulk add-only","bulk row","bulk cleanup","coordinates and reminder persistence","manual availability check","availability history","due reminders","v7 export and backup","local map","radius inclusion","radius exclusion","saved radius","restore radius","mortgage zero rate","installment math","invalid finance input","reminder cleared","client collection","client profile save","profile reload","matching no auto add","explicit match add","PDF privacy defaults","actual PDF generation","client deletion retains catalog","dashboard home","dashboard actual totals","view save","view persisted","configured columns","ascending sort","reset view","batch preview nonmutating","atomic batch","batch preservation","batch cleanup","shortcut help","shortcut select all","offline persisted","offline controls","offline HTTP reject","offline update reject","offline link reject","offline catalog","offline detail","offline backup/export","online restored","manual update dialog","verified update fixture"],count:rows.length})});tell("UI test PASS");
}
setupPropertyTools();
setupClientTools();
setupWorkspaceTools();
setupReliability();
init();
