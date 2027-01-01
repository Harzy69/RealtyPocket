/* RealtyPocket dashboard. Local backend statistics only; no external charts, requests or telemetry. */
(function (global) {
  "use strict";

  const STATUS = [
    {key:"Новый", label:"Новые", tone:"blue"},
    {key:"Рассматриваю", label:"Рассматриваю", tone:"amber"},
    {key:"Избранное", label:"Избранное", tone:"violet"},
    {key:"Архив", label:"Архив", tone:"gray"}
  ];
  const AVAILABILITY = [
    {key:"available", label:"Доступен", tone:"green"},
    {key:"reserved", label:"Забронирован", tone:"amber"},
    {key:"unavailable", label:"Недоступен", tone:"red"},
    {key:"unknown", label:"Не проверено", tone:"gray"}
  ];
  const SVG_NS = "http://www.w3.org/2000/svg";
  const nf = new Intl.NumberFormat("ru-RU", {maximumFractionDigits:2});
  const ints = new Intl.NumberFormat("ru-RU", {maximumFractionDigits:0});
  const counts = [
    "total","photo_count","with_photos","price_known","area_known","price_m2_known","due_reminders","created_known"
  ];
  const numeric = v => typeof v==="number"&&Number.isFinite(v)&&v>=0?v:null;
  const count = v => typeof v==="number"&&Number.isSafeInteger(v)&&v>=0?v:null;
  const text = v => typeof v==="string"?v:"";
  const shownCount = v => count(v)===null?"—":ints.format(v);
  const titleOf = v => text(v).trim()||"Объект без названия";
  const statusLabel = v => STATUS.find(x=>x.key===v)?.label||text(v)||"Статус неизвестен";
  const statusTone = v => STATUS.find(x=>x.key===v)?.tone||"gray";
  const availabilityLabel = v => AVAILABILITY.find(x=>x.key===v)?.label||text(v)||"Неизвестно";
  const availabilityTone = v => AVAILABILITY.find(x=>x.key===v)?.tone||"gray";

  function share(v,total) {
    return count(v)!==null&&count(total)!==null&&total>0&&v<=total?v/total:null;
  }
  function formatMoney(v, perMetre=false) {
    return numeric(v)===null?"—":nf.format(v)+(perMetre?" ₽/м²":" ₽");
  }
  function formatArea(v) { return numeric(v)===null?"—":nf.format(v)+" м²"; }
  function formatDate(v) {
    if(typeof v!=="string"||!v.trim())return "Дата неизвестна";
    const iso=v.trim();
    const m=/^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
    if(m){
      const year=Number(m[1]), month=Number(m[2]), day=Number(m[3]);
      const leap=year%4===0&&(year%100!==0||year%400===0);
      const monthDays=[31,leap?29:28,31,30,31,30,31,31,30,31,30,31];
      if(year<1||month<1||month>12||day<1||day>monthDays[month-1])return "Дата неизвестна";
      return m[3]+"."+m[2]+"."+m[1];
    }
    // Only parse an actual timestamp carrying its timezone. Do not silently
    // treat a timezone-less string as a local timestamp.
    if(!/^\d{4}-\d{2}-\d{2}T.*(?:Z|[+-]\d{2}:\d{2})$/i.test(iso))return "Дата неизвестна";
    const date=new Date(iso);
    if(!Number.isFinite(date.getTime()))return "Дата неизвестна";
    return new Intl.DateTimeFormat("ru-RU",{year:"numeric",month:"2-digit",day:"2-digit",hour:"2-digit",minute:"2-digit"}).format(date);
  }

  function distribution(value,defs) {
    const obj = value&&typeof value==="object"&&!Array.isArray(value)?value:null;
    const groups=defs.map(d=>({...d,count:obj?(Object.hasOwn(obj,d.key)?count(obj[d.key]):0):null}));
    if(obj){
      for(const [k,v] of Object.entries(obj)){
        if(!defs.some(d=>d.key===k))groups.push({key:k,label:k,tone:"gray",count:count(v)});
      }
    }
    const total = obj&&groups.every(x=>x.count!==null)?groups.reduce((sum,g)=>sum+g.count,0):null;
    return {groups,total:count(total)};
  }

  function recentList(value,added=false) {
    if(!Array.isArray(value))return null;
    return value.filter(v=>v&&typeof v==="object"&&(!added||text(v.created_at).trim()))
      .slice(0,5).map(v=>({
        id:text(v.id),title:titleOf(v.title),status:text(v.status),availability:text(v.availability),
        updated:text(v.updated),createdAt:text(v.created_at)
      }));
  }

  function normalizeStats(data) {
    if(!data||typeof data!=="object"||Array.isArray(data))return null;
    const result={};
    for(const k of counts)result[k]=count(data[k]);
    result.median_price=numeric(data.median_price);
    result.median_price_m2=numeric(data.median_price_m2);
    result.median_area=numeric(data.median_area);
    result.status=distribution(data.status_counts,STATUS);
    result.availability=distribution(data.availability_counts,AVAILABILITY);
    result.recentUpdated=recentList(data.recent_updated);
    result.recentAdded=recentList(data.recent_added,true);
    return result;
  }

  function el(tag,cls,value) {
    const n=document.createElement(tag);
    if(cls)n.className=cls;
    if(value!==undefined)n.textContent=String(value);
    return n;
  }
  function svgEl(tag,attrs) {
    const n=document.createElementNS(SVG_NS,tag);
    for(const [k,v] of Object.entries(attrs))n.setAttribute(k,String(v));
    return n;
  }
  function button(cls,textValue,callback,label) {
    const b=el("button",cls,textValue);
    b.type="button";
    if(label)b.setAttribute("aria-label",label);
    if(typeof callback==="function")b.addEventListener("click",callback);
    else b.disabled=true;
    return b;
  }
  function card(title,subtitle) {
    const root=el("section","rpdash-card");
    const header=el("div","rpdash-card-head");
    header.append(el("h3","rpdash-card-title",title));
    if(subtitle)header.append(el("p","rpdash-card-sub",subtitle));
    root.append(header);
    return root;
  }
  function emptyMessage(value) { return el("div","rpdash-muted-state",value); }

  function stacked(groups,total) {
    const wrap=el("div","rpdash-stacked");
    const svg=svgEl("svg",{viewBox:"0 0 1000 12",preserveAspectRatio:"none","aria-hidden":"true"});
    let x=0;
    for(const group of groups){
      const p=share(group.count,total);
      if(!p)continue;
      const w=1000*p;
      svg.append(svgEl("rect",{x,y:0,width:w,height:12,class:"rpdash-seg rpdash-tone-"+group.tone}));
      x+=w;
    }
    wrap.append(svg);
    return wrap;
  }
  function distributionCard(title,description,dist,onFilterStatus) {
    const box=card(title,description);
    box.append(stacked(dist.groups,dist.total));
    const list=el("div","rpdash-distribution");
    if(dist.total===null) {
      list.append(emptyMessage("Распределение недоступно."));
    } else {
      for(const g of dist.groups){
        const p=share(g.count,dist.total);
        const row=typeof onFilterStatus==="function"?
          button("rpdash-distribution-row rpdash-row-button","",()=>onFilterStatus(g.key),"Открыть статус "+g.label+", "+shownCount(g.count)+" объектов"):
          el("div","rpdash-distribution-row");
        const label=el("span","rpdash-distribution-label");
        const dot=el("i","rpdash-dot rpdash-tone-"+g.tone);
        dot.setAttribute("aria-hidden","true");
        label.append(dot,el("span","",g.label));
        row.append(label,el("strong","rpdash-row-count",shownCount(g.count)),
          el("span","rpdash-percent",p===null?"—":new Intl.NumberFormat("ru-RU",{maximumFractionDigits:1}).format(p*100)+"%"));
        if(typeof onFilterStatus==="function")row.append(el("span","rpdash-go","›"));
        list.append(row);
      }
    }
    box.append(list);
    if(dist.total===0)box.append(el("p","rpdash-empty-hint","Каталог пока пуст."));
    return box;
  }
  function sampleLabel(v) {
    return v===null?"Число точных значений недоступно":v===0?"Нет точных числовых значений":"По "+shownCount(v)+" объектам с числовым значением";
  }
  function metric(label,value,sample) {
    const box=el("section","rpdash-kpi");
    box.append(el("span","rpdash-kpi-label",label),el("strong","rpdash-kpi-value",value),
      el("small","rpdash-kpi-note",sampleLabel(sample)));
    return box;
  }

  function coverageCard(stats) {
    const box=card("Заполненность каталога","Сколько объектов содержат сведения, пригодные для расчётов.");
    const fields=[
      ["С точной ценой",stats.price_known],
      ["С точной площадью",stats.area_known],
      ["С ценой за м²",stats.price_m2_known],
      ["С изображениями",stats.with_photos],
      ["С известной датой добавления",stats.created_known]
    ];
    const list=el("div","rpdash-coverage");
    for(const [label,v] of fields){
      const line=el("div","rpdash-coverage-row");
      const heading=el("div","rpdash-coverage-head");
      const number=stats.total===null?shownCount(v):shownCount(v)+" из "+shownCount(stats.total);
      heading.append(el("span","",label),el("b","",number));
      line.append(heading);
      const p=share(v,stats.total);
      if(p!==null){
        const progress=el("progress","rpdash-progress");
        progress.max=stats.total;progress.value=v;
        progress.setAttribute("aria-label",label+": "+number);
        line.append(progress);
      }else{
        const track=el("div","rpdash-progress-empty");
        track.setAttribute("aria-hidden","true");
        line.append(track);
      }
      list.append(line);
    }
    box.append(list);
    return box;
  }
  function remindersCard(stats,onReminders) {
    const box=card("Напоминания","Просроченные и запланированные на сегодня.");
    const countValue=el("strong","rpdash-reminder-number",shownCount(stats.due_reminders));
    if(stats.due_reminders!==null&&stats.due_reminders>0)countValue.classList.add("rpdash-reminder-active");
    const note=stats.due_reminders===null?"Сведения о напоминаниях недоступны.":
      stats.due_reminders===0?"Нет напоминаний, требующих внимания сегодня.":
      "Откройте список, чтобы проверить объекты и запланированные действия.";
    const body=el("div","rpdash-reminder-body");
    body.append(countValue,el("p","rpdash-card-sub",note));
    box.append(body,button("rpdash-primary-action","Открыть напоминания",onReminders));
    return box;
  }
  function pill(label,tone) { return el("span","rpdash-pill rpdash-tone-"+tone,label); }
  function recentCard(title,entries,added,stats,onOpenEntry) {
    const subtitle=added?"Только объекты с известной датой добавления.":"По дате последнего изменения записи.";
    const box=card(title,subtitle);
    if(entries===null) {
      box.append(emptyMessage("Список недоступен."));
      return box;
    }
    if(!entries.length){
      const hint=added&&stats.total>0&&stats.created_known===0?
        "У старых объектов дата создания не сохранена. Новые записи появятся здесь.":
        stats.total===0?"Добавьте первый объект, чтобы начать работу.":"Нет объектов с известной датой для отображения.";
      box.append(emptyMessage(hint));
      return box;
    }
    const list=el("div","rpdash-recent");
    for(const r of entries){
      const row=button("rpdash-recent-row","",r.id&&typeof onOpenEntry==="function"?()=>onOpenEntry(r.id):undefined,"Открыть "+r.title);
      const main=el("span","rpdash-recent-main");
      const name=el("strong","rpdash-recent-title",r.title);
      name.title=r.title;
      const badges=el("span","rpdash-recent-badges");
      if(r.status)badges.append(pill(statusLabel(r.status),statusTone(r.status)));
      if(r.availability)badges.append(pill(availabilityLabel(r.availability),availabilityTone(r.availability)));
      main.append(name,badges);
      const side=el("span","rpdash-recent-side");
      const date=added?r.createdAt:r.updated;
      const dateText=el("time","rpdash-recent-date",formatDate(date));
      if(date&&formatDate(date)!=="Дата неизвестна")dateText.dateTime=date;
      side.append(dateText,el("span","rpdash-go","›"));
      row.append(main,side);
      list.append(row);
    }
    box.append(list);
    if(added&&stats.created_known!==null&&stats.total!==null&&stats.created_known<stats.total)
      box.append(el("p","rpdash-empty-hint","У части старых записей дата добавления неизвестна."));
    return box;
  }

  function mount(container,callbacks={}) {
    if(!container||typeof container.replaceChildren!=="function")throw new TypeError("Dashboard container required");
    const root=el("section","rpdash");
    root.setAttribute("aria-label","Обзор каталога");
    const top=el("header","rpdash-top");
    const heading=el("div","rpdash-title-block");
    heading.append(el("span","rpdash-eyebrow","РАБОЧЕЕ ПРОСТРАНСТВО"),el("h2","rpdash-title","Обзор каталога"),el("p","rpdash-intro","Сводка по всем сохранённым объектам, независимо от выбранных фильтров."));
    top.append(heading,button("rpdash-top-action","Все объекты",typeof callbacks.onFilterStatus==="function"?()=>callbacks.onFilterStatus(""):undefined,"Перейти ко всем объектам"));
    const live=el("p","rpdash-live","");
    live.setAttribute("role","status");live.setAttribute("aria-live","polite");
    const body=el("div","rpdash-body");
    root.append(top,live,body);
    container.replaceChildren(root);
    let destroyed=false;
    const state=(busy,label)=>{
      root.setAttribute("aria-busy",busy?"true":"false");
      live.textContent=label||"";
    };
    function setLoading(){
      if(destroyed)return;
      state(true,"Загрузка локальной статистики…");
      const skeleton=el("div","rpdash-skeleton");
      skeleton.setAttribute("aria-hidden","true");
      for(let i=0;i<6;i++)skeleton.append(el("span",i===0?"rpdash-sk-large":"rpdash-sk"));
      body.replaceChildren(skeleton);
    }
    function setError(message){
      if(destroyed)return;
      state(false,"");
      const error=el("section","rpdash-error");
      error.setAttribute("role","alert");
      error.append(el("h3","","Не удалось загрузить обзор"),el("p","",text(message).trim()||"Локальная статистика сейчас недоступна."));
      if(typeof callbacks.onRetry==="function")error.append(button("rpdash-primary-action","Повторить",callbacks.onRetry));
      else error.append(el("small","","Откройте обзор повторно после проверки каталога."));
      body.replaceChildren(error);
    }
    function render(data){
      if(destroyed)return;
      const s=normalizeStats(data);
      if(!s){setError("Получен некорректный ответ базы данных.");return;}
      state(false,s.total===null?"Обзор загружен частично.":"Обзор обновлён.");
      const hero=el("section","rpdash-hero");
      const total=el("div","rpdash-hero-total");
      total.append(el("span","rpdash-hero-label","Всего объектов"),el("strong","rpdash-hero-number",shownCount(s.total)));
      const caption=s.total===0?"Добавьте первый объект, чтобы наполнить каталог.":"Общий размер локального каталога";
      total.append(el("small","",caption));
      const extra=el("div","rpdash-hero-extra");
      const media=el("div","rpdash-hero-extra-item");
      media.append(el("span","","Фото и планировки"),el("b","",shownCount(s.photo_count)));
      const images=el("div","rpdash-hero-extra-item");
      images.append(el("span","","Объектов с изображениями"),el("b","",shownCount(s.with_photos)));
      extra.append(media,images);
      hero.append(total,extra);
      const metrics=el("div","rpdash-metrics");
      metrics.append(metric("Медианная цена",formatMoney(s.median_price),s.price_known),
        metric("Медиана цены за м²",formatMoney(s.median_price_m2,true),s.price_m2_known),
        metric("Медианная площадь",formatArea(s.median_area),s.area_known));
      const distributions=el("div","rpdash-grid rpdash-grid-distributions");
      distributions.append(distributionCard("Статусы объектов","Нажмите статус для перехода к списку.",s.status,callbacks.onFilterStatus),
        distributionCard("Доступность","По результатам сохранённых проверок.",s.availability,null));
      const middle=el("div","rpdash-grid rpdash-grid-middle");
      middle.append(coverageCard(s),remindersCard(s,callbacks.onReminders));
      const recent=el("div","rpdash-grid rpdash-grid-recent");
      recent.append(recentCard("Последние обновления",s.recentUpdated,false,s,callbacks.onOpenEntry),
        recentCard("Недавно добавленные",s.recentAdded,true,s,callbacks.onOpenEntry));
      body.replaceChildren(hero,metrics,distributions,middle,recent);
    }
    function destroy(){
      if(destroyed)return;
      destroyed=true;root.remove();
    }
    setLoading();
    return {render,setLoading,setError,destroy};
  }

  const api={mount,normalizeStats,formatMoney,formatArea,formatDate,share,distribution};
  if(typeof module!=="undefined"&&module.exports)module.exports=api;
  if(global && typeof global.document!=="undefined")global.RPDashboard=api;
})(typeof window!=="undefined"?window:globalThis);
