"use strict";
const vm=require("node:vm"),fs=require("node:fs"),path=require("node:path"),assert=require("node:assert/strict");
const context=vm.createContext({num:v=>typeof v==="number"&&v>0?v:null,unitPrice:r=>r.PriceNum&&r.AreaNum?r.PriceNum/r.AreaNum:null,availabilityText:v=>v||"unknown",console});
vm.runInContext(fs.readFileSync(path.join(__dirname,"workspace-tools.js"),"utf8"),context);
context.fixture=[{Id:"a",Title:"Квартира 10",PriceNum:10,AreaNum:2,Rooms:"2"},{Id:"none",Title:"Без цены",Rooms:""},{Id:"b",Title:"Квартира 2",PriceNum:2,AreaNum:1,Rooms:"Студия"},{Id:"equal",Title:"Одинаковая",PriceNum:2,AreaNum:1,Rooms:"1"}];
const sorted=(key,direction)=>{context.key=key;context.direction=direction;return Array.from(vm.runInContext("workspacePrefs.sort=key;workspacePrefs.direction=direction;sortWorkspaceRows(fixture).map(r=>r.Id)",context));};
assert.deepEqual(sorted("price","asc"),["b","equal","a","none"]);assert.deepEqual(sorted("price","desc"),["a","b","equal","none"]);assert.deepEqual(sorted("price_m2","asc"),["b","equal","a","none"]);assert.deepEqual(sorted("rooms","asc"),["b","equal","a","none"]);assert.deepEqual(sorted("title","asc"),["none","b","a","equal"]);assert.equal(context.fixture[0].Id,"a");console.log("PASS sort ascending/descending, unknown values last, stable ties, numeric unit price and Russian titles");
