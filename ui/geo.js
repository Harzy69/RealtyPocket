/* RealtyPocket: local coordinate map. No map tiles, geocoding or network requests. */
(function (global) {
  "use strict";
  const R = 6371.0088; // Mean Earth radius, kilometres.
  const RAD = Math.PI / 180;
  const DEG = 180 / Math.PI;
  const W = 800, H = 460, PAD = 64;
  const MIN_SCALE = 0.008, MAX_SCALE = 1800, MAX_MARKERS = 1000;
  const SVG_NS = "http://www.w3.org/2000/svg";
  const clamp = (x, a, b) => Math.min(b, Math.max(a, x));
  const lonWrap = x => ((x + 180) % 360 + 360) % 360 - 180;
  const deltaLon = (a, b) => lonWrap(b - a) * RAD;

  function numeric(value) {
    if (typeof value !== "number" && typeof value !== "string") return NaN;
    if (typeof value === "string" && !value.trim()) return NaN;
    const n = typeof value === "number" ? value : Number(value.trim().replace(",", "."));
    return Number.isFinite(n) ? n : NaN;
  }

  function coordinate(value) {
    if (!value) return null;
    const lat = numeric(value.lat), lon = numeric(value.lon);
    return Number.isFinite(lat) && Number.isFinite(lon) &&
      lat >= -90 && lat <= 90 && lon >= -180 && lon <= 180 ?
      {lat, lon: lonWrap(lon)} : null;
  }

  function haversineKm(a, b) {
    const p = coordinate(a), q = coordinate(b);
    if (!p || !q) return NaN;
    const dLat = (q.lat - p.lat) * RAD, dLon = deltaLon(p.lon, q.lon);
    const sin = Math.sin;
    const h = clamp(sin(dLat / 2) ** 2 + Math.cos(p.lat * RAD) * Math.cos(q.lat * RAD) *
      sin(dLon / 2) ** 2, 0, 1);
    return 2 * R * Math.atan2(Math.sqrt(h), Math.sqrt(1 - h));
  }

  // Local azimuthal equidistant projection: distance from origin is exact
  // on the spherical model, including antimeridian and high latitudes.
  function project(point, origin) {
    const p = coordinate(point), o = coordinate(origin);
    if (!p || !o) return null;
    const phi = p.lat * RAD, phi0 = o.lat * RAD, dl = deltaLon(o.lon, p.lon);
    const distance = haversineKm(o, p);
    if (distance < 1e-8) return {x: 0, y: 0};
    const east = Math.sin(dl) * Math.cos(phi);
    const north = Math.cos(phi0) * Math.sin(phi) -
      Math.sin(phi0) * Math.cos(phi) * Math.cos(dl);
    if (Math.abs(Math.PI * R - distance) < 1e-6) {
      // The exact antipode has no unique bearing in this projection.
      return null;
    }
    const bearing = Math.atan2(east, north);
    return {x: distance * Math.sin(bearing), y: distance * Math.cos(bearing)};
  }

  function destination(origin, distanceKm, bearingRad) {
    const o = coordinate(origin);
    if (!o || !Number.isFinite(distanceKm) || !Number.isFinite(bearingRad) ||
        distanceKm < 0 || distanceKm >= Math.PI * R) return null;
    if (distanceKm < 1e-9) return o;
    const phi = o.lat * RAD, angle = distanceKm / R;
    const newLat = Math.asin(clamp(Math.sin(phi) * Math.cos(angle) +
      Math.cos(phi) * Math.sin(angle) * Math.cos(bearingRad), -1, 1));
    const dl = Math.atan2(Math.sin(bearingRad) * Math.sin(angle) * Math.cos(phi),
      Math.cos(angle) - Math.sin(phi) * Math.sin(newLat));
    return {lat: clamp(newLat * DEG, -90, 90), lon: lonWrap(o.lon + dl * DEG)};
  }

  function unproject(point, origin) {
    if (!point || !Number.isFinite(point.x) || !Number.isFinite(point.y)) return null;
    return destination(origin, Math.hypot(point.x, point.y), Math.atan2(point.x, point.y));
  }

  function fitView(points, origin, center, radiusKm) {
    let list = [];
    const c = coordinate(center);
    // When a radius exists, fit the chosen search area. Other points are still
    // rendered if visible; the user can zoom out to inspect a wider area.
    if (c && radiusKm > 0) {
      const spot = project(c, origin);
      if (spot) {
        const r = Math.min(radiusKm, Math.PI * R - 1);
        list = [{x: spot.x - r, y: spot.y - r}, {x: spot.x + r, y: spot.y + r}];
      }
    } else {
      list = points.map(p => project(p, origin)).filter(Boolean);
      if (c) {
        const spot = project(c, origin);
        if (spot) list.push(spot);
      }
    }
    if (!list.length) return {x: 0, y: 0, scale: 80};
    // Avoid spread over unbounded arrays and keep a useful extent for one point.
    let x1 = Infinity, y1 = Infinity, x2 = -Infinity, y2 = -Infinity;
    for (const p of list) {
      x1 = Math.min(x1, p.x); x2 = Math.max(x2, p.x);
      y1 = Math.min(y1, p.y); y2 = Math.max(y2, p.y);
    }
    return {
      x: (x1 + x2) / 2, y: (y1 + y2) / 2,
      scale: clamp(Math.min((W - PAD * 2) / Math.max(x2 - x1, 0.3),
        (H - PAD * 2) / Math.max(y2 - y1, 0.3)), MIN_SCALE, MAX_SCALE)
    };
  }

  function screenPoint(p, view) {
    return {x: W / 2 + (p.x - view.x) * view.scale,
      y: H / 2 - (p.y - view.y) * view.scale};
  }

  function mapPoint(p, view) {
    return {x: view.x + (p.x - W / 2) / view.scale,
      y: view.y - (p.y - H / 2) / view.scale};
  }

  // Scan all projected points for accurate visible counts, but instantiate at
  // most MAX_MARKERS DOM elements. The selected object always has priority.
  function visibleMarkers(projected, view, selectedId, limit = MAX_MARKERS) {
    const markers = [];
    let selected = null, total = 0;
    for (const point of projected) {
      const xy = screenPoint(point.projected,view);
      if (xy.x < -12 || xy.x > W+12 || xy.y < -12 || xy.y > H+12) continue;
      total++;
      const isSelected = selectedId!==null && point.id===selectedId;
      if (isSelected) selected={...point,xy,isSelected};
      else if(markers.length<limit)markers.push({...point,xy,isSelected});
    }
    if (selected&&limit>0) {
      if(markers.length>=limit)markers.pop();
      markers.push(selected);
    }
    return {markers,total};
  }

  function zoomView(view, factor, anchor = {x: W / 2, y: H / 2}) {
    const p = mapPoint(anchor, view);
    const scale = clamp(view.scale * factor, MIN_SCALE, MAX_SCALE);
    return {
      scale,
      x: p.x - (anchor.x - W / 2) / scale,
      y: p.y + (anchor.y - H / 2) / scale
    };
  }

  function gridStep(kmPerTargetPixel) {
    if (!Number.isFinite(kmPerTargetPixel) || kmPerTargetPixel <= 0) return 1;
    const base = 10 ** Math.floor(Math.log10(kmPerTargetPixel));
    return [1, 2, 5, 10].map(n => n * base).find(x => x >= kmPerTargetPixel) || base;
  }

  const distanceText = n => Number(n).toLocaleString("ru-RU",
    {maximumFractionDigits: n < 1 ? 3 : n < 10 ? 2 : 1});
  const coordText = c => [c.lat, c.lon].map(n => n.toFixed(5)).join(", ");
  function titleShort(v) {
    const chars = Array.from(String(v || "Объект"));
    return chars.length > 33 ? chars.slice(0, 32).join("") + "…" : chars.join("");
  }

  function html(tag, className, value) {
    const e = document.createElement(tag);
    if (className) e.className = className;
    if (value !== undefined) e.textContent = value;
    return e;
  }
  function svgEl(tag, attrs, value) {
    const e = document.createElementNS(SVG_NS, tag);
    for (const [k,v] of Object.entries(attrs || {})) e.setAttribute(k, String(v));
    if (value !== undefined) e.textContent = value;
    return e;
  }
  function button(label, title) {
    const b = html("button", "rpgeo-control", label);
    b.type = "button";
    b.title = title;
    b.setAttribute("aria-label", title);
    return b;
  }

  function overlaps(a, b) {
    return a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
  }

  function mount(container, callbacks = {}) {
    if (!container || typeof container.replaceChildren !== "function")
      throw new TypeError("Geo map container required");
    const abort = new AbortController();
    const listen = (node, type, fn, options = {}) =>
      node.addEventListener(type, fn, {...options, signal: abort.signal});
    const root = html("section", "rpgeo");
    root.setAttribute("aria-label", "Локальная карта координат");
    const toolbar = html("div", "rpgeo-toolbar");
    const heading = html("div", "rpgeo-heading");
    heading.append(html("b", "", "Схема координат"), html("small", "", "Без картографической подложки и подключения к сети"));
    const ctrls = html("div", "rpgeo-controls");
    const zoomMinus = button("−", "Уменьшить масштаб");
    const zoomPlus = button("+", "Увеличить масштаб");
    const fitButton = button("Вписать", "Показать область поиска или все точки");
    ctrls.append(zoomMinus, zoomPlus, fitButton);
    toolbar.append(heading, ctrls);
    const stage = html("div","rpgeo-stage");
    const svg = svgEl("svg", {viewBox: "0 0 800 460", role:"group", tabindex:0,
      "aria-label":"Схема в километрах. Стрелки перемещают, плюс и минус меняют масштаб, Enter выбирает центр в середине."});
    svg.classList.add("rpgeo-svg");
    const empty = html("div", "rpgeo-empty", "");
    empty.hidden = true;
    stage.append(svg, empty);
    const legend = html("div", "rpgeo-legend");
    function legendItem(cls, text) {
      const one = html("span", "rpgeo-legend-item");
      one.append(html("i", cls), document.createTextNode(text));
      return one;
    }
    legend.append(legendItem("rpgeo-key-point", "Объект"),
      legendItem("rpgeo-key-center", "Центр поиска"), legendItem("rpgeo-key-radius", "Радиус"));
    const countNote = html("p", "rpgeo-count", "");
    countNote.hidden = true;
    const summary = html("p", "rpgeo-summary", "");
    summary.setAttribute("aria-live","polite");
    const help = html("p", "rpgeo-help", "Щелчок по фону — выбрать центр · щелчок по точке — открыть объект · перетаскивание и колесо — переместить и приблизить.");
    root.append(toolbar,stage,legend,countNote,summary,help);
    container.replaceChildren(root);

    let origin = null, center = null, radiusKm = 0, points = [], projected = [], selectedId = null;
    let view = {x: 0, y: 0, scale: 80};
    let frame = null, drag = null, destroyed = false, lastKey = "";

    function updateSummary() {
      const state = [points.length + " объектов с координатами"];
      if (center) {
        state.push("Центр: " + coordText(center));
        if (radiusKm > 0) state.push("Радиус: " + distanceText(radiusKm) + " км");
      } else {
        state.push("Центр поиска не выбран");
      }
      summary.textContent = state.join(" · ");
      empty.hidden = Boolean(origin);
      empty.textContent = "Нет объектов с координатами. Введите широту и долготу центра или добавьте координаты в карточку объекта.";
      zoomMinus.disabled = zoomPlus.disabled = fitButton.disabled = !origin;
      svg.setAttribute("aria-disabled", origin ? "false" : "true");
      if (origin && !points.length) {
        summary.textContent += " · В каталоге пока нет точек для отображения.";
      }
    }

    function drawGrid(layer) {
      const step = gridStep(73 / view.scale);
      const tl = mapPoint({x:0,y:0}, view), br = mapPoint({x:W,y:H},view);
      const firstX = Math.ceil(tl.x / step) * step;
      const firstY = Math.ceil(br.y / step) * step;
      // Guard tiny/large floating-point extremes to keep rendering bounded.
      for (let i=0; i<32; i++) {
        const v=firstX+i*step;
        if (v>br.x+1e-8) break;
        const x=screenPoint({x:v,y:0},view).x;
        layer.append(svgEl("line",{x1:x,y1:0,x2:x,y2:H,class:Math.abs(v)<step/10?"rpgeo-axis":"rpgeo-grid"}));
        if (x>30 && x<W-30)
          layer.append(svgEl("text",{x,y:17,"text-anchor":"middle",class:"rpgeo-gridtext"},distanceText(v)+" км"));
      }
      for (let i=0; i<32; i++) {
        const v=firstY+i*step;
        if (v>tl.y+1e-8) break;
        const y=screenPoint({x:0,y:v},view).y;
        layer.append(svgEl("line",{x1:0,y1:y,x2:W,y2:y,class:Math.abs(v)<step/10?"rpgeo-axis":"rpgeo-grid"}));
        if (y>24 && y<H-36)
          layer.append(svgEl("text",{x:8,y:y-5,class:"rpgeo-gridtext"},distanceText(v)+" км"));
      }
      const barKm = gridStep(55/view.scale);
      const barPx = barKm * view.scale;
      // Scale bar is a projected-coordinate distance; the projection is radial
      // equidistant, so arbitrary points away from origin are not survey distances.
      const foot = svgEl("g",{class:"rpgeo-decoration","aria-hidden":"true"});
      foot.append(svgEl("rect",{x:14,y:H-42,width:barPx+24,height:30,rx:5,class:"rpgeo-scale-bg"}));
      foot.append(svgEl("line",{x1:25,y1:H-20,x2:25+barPx,y2:H-20,class:"rpgeo-scale-line"}));
      foot.append(svgEl("line",{x1:25,y1:H-24,x2:25,y2:H-16,class:"rpgeo-scale-line"}));
      foot.append(svgEl("line",{x1:25+barPx,y1:H-24,x2:25+barPx,y2:H-16,class:"rpgeo-scale-line"}));
      foot.append(svgEl("text",{x:25+barPx/2,y:H-28,"text-anchor":"middle",class:"rpgeo-gridtext"},distanceText(barKm)+" км"));
      const orientation=svgEl("g",{class:"rpgeo-decoration","aria-hidden":"true"});
      orientation.append(svgEl("rect",{x:W-53,y:12,width:40,height:66,rx:7,class:"rpgeo-scale-bg"}));
      orientation.append(svgEl("text",{x:W-33,y:27,"text-anchor":"middle",class:"rpgeo-gridtext"},"С"));
      orientation.append(svgEl("path",{d:"M "+(W-33)+" 34 L "+(W-42)+" 52 L "+(W-33)+" 48 L "+(W-24)+" 52 Z",class:"rpgeo-compass"}));
      orientation.append(svgEl("text",{x:W-33,y:68,"text-anchor":"middle",class:"rpgeo-gridtext"},"Ю"));
      layer.append(foot,orientation);
    }

    function draw() {
      frame = null;
      if (destroyed) return;
      const grid = svgEl("g",{"aria-hidden":"true"});
      const rings = svgEl("g",{"aria-hidden":"true"});
      const markers = svgEl("g",{class:"rpgeo-markers"});
      const labels = svgEl("g",{"aria-hidden":"true"});
      const centerLayer = svgEl("g",{"aria-hidden":"true"});
      svg.replaceChildren(svgEl("title",{},"Локальная схема координат"),
        svgEl("desc",{},"Азимутальная равноудалённая проекция; без дорог и картографической подложки. Сетка в километрах от начала проекции."),
        svgEl("rect",{width:W,height:H,class:"rpgeo-map-bg"}),grid,rings,markers,labels,centerLayer);
      countNote.hidden=true;
      if (!origin) return;
      drawGrid(grid);
      if (center) {
        const pos = project(center, origin);
        if (pos) {
          const s = screenPoint(pos,view);
          if (radiusKm>0) {
            rings.append(svgEl("circle",{cx:s.x,cy:s.y,r:radiusKm*view.scale,class:"rpgeo-radius"}));
          }
          if (s.x>=-30&&s.x<=W+30&&s.y>=-30&&s.y<=H+30) {
            centerLayer.append(svgEl("circle",{cx:s.x,cy:s.y,r:11,class:"rpgeo-center-outer"}));
            centerLayer.append(svgEl("path",{d:"M "+(s.x-16)+" "+s.y+" h 9 m 14 0 h 9 M "+s.x+" "+(s.y-16)+" v 9 m 14 0 v 9",class:"rpgeo-center-cross"}));
            centerLayer.append(svgEl("text",{x:clamp(s.x+15,20,W-95),y:clamp(s.y-15,28,H-20),class:"rpgeo-center-label"},"Центр"));
          }
        }
      }
      const display=visibleMarkers(projected,view,selectedId);
      const visible=display.markers;
      if(display.total>visible.length) {
        countNote.textContent="Показано "+visible.length.toLocaleString("ru-RU")+" из "+display.total.toLocaleString("ru-RU")+" точек в области просмотра. Приблизьте схему или сузьте фильтры.";
        countNote.hidden=false;
      } else if(display.total<points.length) {
        countNote.textContent="В области просмотра "+display.total.toLocaleString("ru-RU")+" из "+points.length.toLocaleString("ru-RU")+" точек.";
        countNote.hidden=false;
      }
      // Selected point is appended last so coincident markers cannot cover it.
      for (const p of visible) {
        const cls = ["rpgeo-marker",p.inside?"":"rpgeo-marker-outside",p.isSelected?"rpgeo-marker-selected":""].filter(Boolean).join(" ");
        const g=svgEl("g",{class:cls,transform:"translate("+p.xy.x+" "+p.xy.y+")",
          role:"button",tabindex:0,"data-geo-point":p.id,
          "aria-label":p.title+", "+coordText(p)+(p.isSelected?", выбранный объект":""),
          "aria-pressed":p.isSelected?"true":"false"});
        g.append(svgEl("title",{},p.title+" · "+coordText(p)),
          svgEl("circle",{r:14,class:"rpgeo-marker-hit"}),
          svgEl("circle",{r:p.isSelected?7:5.5,class:"rpgeo-marker-dot"}));
        markers.append(g);
      }
      // Compact labels: always prioritize the selected object, otherwise place
      // non-overlapping labels. All markers retain tooltip and keyboard name.
      const occupied = [];
      const preferred = visible.slice().sort((a,b)=>Number(b.isSelected)-Number(a.isSelected));
      for (const p of preferred) {
        if (occupied.length >= 70 && !p.isSelected) break;
        const caption = titleShort(p.title);
        const width=Math.min(245,Array.from(caption).length*6.6+10);
        let x=p.xy.x+10;
        if (x+width>W-7) x=p.xy.x-width-8;
        x=clamp(x,7,W-width-7);
        const y=clamp(p.xy.y-8,28,H-8);
        const box={x,y:y-13,w:width,h:17};
        if (!p.isSelected && occupied.some(b=>overlaps(box,b))) continue;
        if (!p.isSelected && (p.xy.y>H-42 && p.xy.x<170)) continue;
        occupied.push(box);
        labels.append(svgEl("text",{x,y,class:p.isSelected?"rpgeo-point-label rpgeo-point-label-selected":"rpgeo-point-label"},caption));
      }
    }

    function scheduleDraw() {
      if (destroyed || frame!==null) return;
      frame=global.requestAnimationFrame ? global.requestAnimationFrame(draw) : global.setTimeout(draw,16);
    }

    function fit() {
      if (!origin) return;
      view=fitView(points,origin,center,radiusKm);
      scheduleDraw();
    }

    function render(state = {}) {
      if (destroyed) return;
      const nextCenter=coordinate(state.center);
      const nextRadius=clamp(numeric(state.radiusKm)||0,0,Math.PI*R-1);
      const nextPoints=[];
      const ids=new Set();
      for (const p of Array.isArray(state.points)?state.points:[]) {
        const c=coordinate(p);
        if (!c || p.id===undefined || p.id===null) continue;
        const id=String(p.id);
        if (!id || ids.has(id)) continue;
        ids.add(id);
        nextPoints.push({...c,id,title:String(p.title||"Объект").slice(0,300)});
      }
      const nextKey=nextCenter?nextCenter.lat+"|"+nextCenter.lon+"|"+nextRadius:"none";
      const pointsChanged=nextPoints.length!==points.length || nextPoints.some((p,i)=>
        p.id!==points[i].id||p.lat!==points[i].lat||p.lon!==points[i].lon||p.title!==points[i].title);
      const refit=!origin || nextKey!==lastKey || (!nextCenter && pointsChanged);
      center=nextCenter; radiusKm=nextRadius; points=nextPoints;
      selectedId=state.selectedId==null?null:String(state.selectedId);
      lastKey=nextKey;
      if (!center && !points.length) origin=null;
      else if (refit) origin=center || points[0];
      if (refit&&origin) view=fitView(points,origin,center,radiusKm);
      if (!origin) projected=[];
      else if(refit||pointsChanged) {
        // Cache geographic projection and radius membership, so panning/zoom never
        // recalculates spherical trigonometry for the entire catalog.
        projected=[];
        for(const point of points) {
          const p=project(point,origin);
          if(p)projected.push({...point,projected:p,
            inside:!center||radiusKm<=0||Math.hypot(p.x,p.y)<=radiusKm+1e-8});
        }
      }
      updateSummary();
      scheduleDraw();
    }

    function eventPoint(e) {
      try {
        const p=svg.createSVGPoint();
        p.x=e.clientX;p.y=e.clientY;
        const matrix=svg.getScreenCTM();
        if (matrix) {
          const q=p.matrixTransform(matrix.inverse());
          return {x:q.x,y:q.y};
        }
      } catch (_) {}
      const rect=svg.getBoundingClientRect();
      if (rect.width<=0||rect.height<=0) return {x:W/2,y:H/2};
      const scale=Math.min(rect.width/W,rect.height/H);
      return {x:(e.clientX-rect.left-(rect.width-W*scale)/2)/scale,
        y:(e.clientY-rect.top-(rect.height-H*scale)/2)/scale};
    }
    function chooseCenter(xy) {
      if (!origin || typeof callbacks.onCenterChange!=="function") return;
      const c=unproject(mapPoint(xy,view),origin);
      if (!c) {
        summary.textContent="Эта область находится за пределами локальной проекции. Приблизьте карту.";
        return;
      }
      callbacks.onCenterChange({lat:Number(c.lat.toFixed(6)),lon:Number(c.lon.toFixed(6))});
    }
    function pointId(target) {
      const el=target?.closest?.("[data-geo-point]");
      return el ? el.getAttribute("data-geo-point") : null;
    }
    listen(zoomPlus,"click",()=>{if(origin){view=zoomView(view,1.5);scheduleDraw();}});
    listen(zoomMinus,"click",()=>{if(origin){view=zoomView(view,1/1.5);scheduleDraw();}});
    listen(fitButton,"click",fit);
    listen(svg,"wheel",e=>{
      if(!origin)return;
      e.preventDefault();
      view=zoomView(view,Math.exp(clamp(-e.deltaY/(e.deltaMode===1?10:330),-1.1,1.1)),eventPoint(e));
      scheduleDraw();
    },{passive:false});
    listen(svg,"pointerdown",e=>{
      if(!origin || (e.pointerType==="mouse"&&e.button!==0) || drag)return;
      const pos=eventPoint(e);
      drag={id:e.pointerId,start:pos,base:{...view},point:pointId(e.target),moved:false};
      try{svg.setPointerCapture(e.pointerId);}catch(_){}
      svg.classList.add("rpgeo-dragging");
    });
    listen(svg,"pointermove",e=>{
      if(!drag||drag.id!==e.pointerId)return;
      const p=eventPoint(e),dx=p.x-drag.start.x,dy=p.y-drag.start.y;
      if(Math.hypot(dx,dy)>5)drag.moved=true;
      if(drag.moved) {
        view={scale:drag.base.scale,x:drag.base.x-dx/drag.base.scale,y:drag.base.y+dy/drag.base.scale};
        scheduleDraw();
      }
    });
    listen(svg,"pointerup",e=>{
      if(!drag||drag.id!==e.pointerId)return;
      const old=drag;
      drag=null;
      svg.classList.remove("rpgeo-dragging");
      if(old.moved)return;
      if(old.point!==null) {
        callbacks.onPointSelect?.(old.point);
      } else {
        chooseCenter(eventPoint(e));
      }
    });
    function cancelDrag(e) {
      if(drag&&drag.id===e.pointerId) {
        drag=null;svg.classList.remove("rpgeo-dragging");
      }
    }
    listen(svg,"pointercancel",cancelDrag);
    listen(svg,"lostpointercapture",cancelDrag);
    listen(svg,"keydown",e=>{
      if(!origin)return;
      const point=pointId(e.target);
      let handled=true;
      const step=42/view.scale;
      if(e.key==="ArrowLeft")view.x-=step;
      else if(e.key==="ArrowRight")view.x+=step;
      else if(e.key==="ArrowUp")view.y+=step;
      else if(e.key==="ArrowDown")view.y-=step;
      else if(e.key==="+"||e.key==="="||e.key==="Add")view=zoomView(view,1.5);
      else if(e.key==="-"||e.key==="Subtract")view=zoomView(view,1/1.5);
      else if(e.key==="Home"){fit();e.preventDefault();return;}
      else if(e.key==="Enter"||e.key===" ") {
        if(point!==null)callbacks.onPointSelect?.(point);
        else chooseCenter({x:W/2,y:H/2});
      } else handled=false;
      if(handled){e.preventDefault();scheduleDraw();}
    });

    function destroy() {
      if(destroyed)return;
      destroyed=true;abort.abort();
      if(frame!==null) {
        if(global.cancelAnimationFrame)global.cancelAnimationFrame(frame);
        else global.clearTimeout(frame);
      }
      root.remove();
    }
    render({});
    return {render,fit,destroy};
  }

  const api = {mount,coordinate,haversineKm,project,unproject,destination,fitView,screenPoint,mapPoint,zoomView,gridStep,visibleMarkers};
  if(typeof module!=="undefined"&&module.exports)module.exports=api;
  if(global && typeof global.document!=="undefined")global.RPGeo=api;
})(typeof window !== "undefined" ? window : globalThis);
