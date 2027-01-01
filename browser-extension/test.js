const assert=require("node:assert/strict");const {capturePage}=require("./capture.js");
global.location={protocol:"https:",href:"https://example.com/apartment"};
const node=(text,attrs={},outerHTML="")=>({textContent:text,getAttribute:key=>attrs[key]||null,outerHTML});
const meta=node("",{property:"og:title"},'<meta property="og:title" content="Flat">');
global.document={title:"Flat",querySelectorAll:s=>s==="meta"?[meta]:[],querySelector:s=>({"h1":node("Flat"),'[itemprop="price"]':node("12 000 000 ₽")})[s]||null};
const result=capturePage();assert.equal(result.price,"12 000 000 ₽");assert.equal(result.title,"Flat");assert.equal(result.url,"https://example.com/apartment");assert.match(result.metadata,/og:title/);assert.equal(result.area,"");console.log("PASS browser capture fixture");