"use strict";
const assert=require("node:assert/strict");
const d=require("./dashboard.js");
const result=d.normalizeStats({
 total:6,status_counts:{"Новый":2,"Рассматриваю":1,"Избранное":2,"Архив":1},
 availability_counts:{available:2,reserved:1,unavailable:1,unknown:2},
 photo_count:9,with_photos:4,price_known:5,area_known:6,price_m2_known:5,
 median_price:12500000,median_price_m2:251000.75,median_area:48.6,due_reminders:2,
 recent_updated:[{id:"a",title:"ЖК Береговой",status:"Новый",availability:"available",updated:"2027-01-01T10:00:00Z",created_at:""}],
 recent_added:[{id:"old",title:"Старая запись",created_at:""},{id:"new",title:"Новый объект",created_at:"2027-01-01T10:00:00Z"}],created_known:1
});
assert.equal(result.total,6);
assert.equal(result.status.total,6);
assert.equal(result.availability.total,6);
assert.equal(result.recentUpdated[0].id,"a");
assert.equal(result.recentAdded.length,1);
assert.equal(result.recentAdded[0].id,"new");
assert.equal(result.median_price_m2,251000.75);
assert.match(d.formatMoney(result.median_price_m2,true),/251[\s\u00a0]000,75 ₽\/м²/);
assert.equal(d.formatMoney(null),"—");
assert.equal(d.formatArea(null),"—");
assert.equal(d.share(4,6),4/6);
assert.equal(d.share(0,0),null);
assert.equal(d.share(7,6),null);
assert.equal(d.formatDate("2027-01-02"),"02.01.2027");
assert.equal(d.formatDate("2027-02-29"),"Дата неизвестна");
assert.equal(d.formatDate("2027-01-01T12:00:00"),"Дата неизвестна");
const empty=d.normalizeStats({total:0,status_counts:{},availability_counts:{},price_known:0,median_price:null,recent_added:[]});
assert.equal(empty.total,0);
assert.equal(empty.status.total,0);
assert.equal(empty.median_price,null);
assert.equal(empty.recentAdded.length,0);
const missing=d.normalizeStats({total:6,median_price:null});
assert.equal(missing.due_reminders,null);
assert.equal(missing.status.total,null);
assert.equal(missing.recentUpdated,null);
assert.equal(d.normalizeStats(null),null);
assert.equal(d.normalizeStats({total:"100",photo_count:-1,median_area:NaN}).total,null);
console.log("PASS dashboard stats contract, exact medians, recent creation filtering, percentages, date validation, empty/missing states");
