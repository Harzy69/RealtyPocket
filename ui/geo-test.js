"use strict";
const assert=require("node:assert/strict");
const g=require("./geo.js");
const near=(a,b,tol=1e-6)=>assert.ok(Math.abs(a-b)<tol, a+" != "+b);
assert.equal(g.coordinate({lat:"",lon:0}),null);
assert.equal(g.coordinate({lat:91,lon:0}),null);
assert.equal(g.coordinate({lat:0,lon:181}),null);
assert.deepEqual(g.coordinate({lat:"55,75",lon:"37,61"}),{lat:55.75,lon:37.610000000000014});
near(g.haversineKm({lat:0,lon:0},{lat:0,lon:1}),111.19508,1e-4);
near(g.haversineKm({lat:0,lon:179.5},{lat:0,lon:-179.5}),111.19508,1e-4);
const cases=[
  [{lat:55.7558,lon:37.6173},{lat:55.76,lon:37.71}],
  [{lat:0,lon:179.95},{lat:0.1,lon:-179.9}],
  [{lat:82,lon:120},{lat:82.5,lon:121.7}],
  [{lat:-70,lon:-170},{lat:-75,lon:170}],
  [{lat:89.9,lon:10},{lat:89.95,lon:-35}],
  [{lat:0,lon:0},{lat:0,lon:0}]
];
for(const [origin,point]of cases){
  const p=g.project(point,origin);
  near(Math.hypot(p.x,p.y),g.haversineKm(point,origin),1e-5);
  const inverse=g.unproject(p,origin);
  near(g.haversineKm(point,inverse),0,1e-5);
  for(const bearing of [0,.9,1.8,Math.PI,4,5.9]){
    const target=g.destination(origin,12.5,bearing);
    near(g.haversineKm(origin,target),12.5,1e-5);
    const q=g.project(target,origin);
    near(Math.hypot(q.x,q.y),12.5,1e-5);
  }
}
assert.equal(g.project({lat:0,lon:180},{lat:0,lon:0}),null);
assert.equal(g.unproject({x:1e9,y:0},{lat:0,lon:0}),null);
const origin={lat:55.7558,lon:37.6173};
const view=g.fitView([origin],origin,origin,10);
for(const p of [{x:10,y:0},{x:-10,y:0},{x:0,y:10},{x:0,y:-10}]){
 const xy=g.screenPoint(p,view);
 assert.ok(xy.x>=0&&xy.x<=800&&xy.y>=0&&xy.y<=460);
 const q=g.mapPoint(xy,view);
 near(q.x,p.x);near(q.y,p.y);
}
const anchor={x:170,y:100};
const before=g.mapPoint(anchor,view);
const zoomed=g.zoomView(view,3,anchor);
const after=g.mapPoint(anchor,zoomed);
near(before.x,after.x);near(before.y,after.y);
assert.equal(g.gridStep(.7),1);
assert.equal(g.gridStep(4),5);
const dense=Array.from({length:1200},(_,i)=>({id:String(i),projected:{x:0,y:0},inside:true}));
const visible=g.visibleMarkers(dense,{x:0,y:0,scale:100},"1199");
assert.equal(visible.total,1200);
assert.equal(visible.markers.length,1000);
assert.equal(visible.markers[999].id,"1199");
assert.equal(visible.markers[999].isSelected,true);
const empty=g.visibleMarkers(dense,{x:500,y:500,scale:100},null);
assert.equal(empty.total,0);
console.log("PASS geo projection, antimeridian, high-latitudes, radius, viewport, zoom anchor, coordinate validation and dense marker limit");
