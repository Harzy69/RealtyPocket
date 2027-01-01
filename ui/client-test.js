/* Regression tests for client dialog request scoping and PDF privacy defaults. */
"use strict";
const vm=require("node:vm"),fs=require("node:fs"),path=require("node:path"),assert=require("node:assert/strict");
const nodes=new Map();
const el=id=>{if(!nodes.has(id))nodes.set(id,{value:"",textContent:"",checked:false,disabled:false,hidden:false,open:false,showModal(){this.open=true;},close(){this.open=false;}});return nodes.get(id);};
const pending=[];
const invoke=(name,args)=>name==="collection_profile"?new Promise(resolve=>pending.push({id:args.id,resolve})):Promise.reject(Error("Unexpected command "+name));
const context=vm.createContext({el,invoke,collectionId:"a",collections:[{id:"a",name:"A",count:2},{id:"b",name:"B",count:30}],checked:new Set(["p1"]),busy:false,tell(){},fail(e){throw e;},console});
vm.runInContext(fs.readFileSync(path.join(__dirname,"client-tools.js"),"utf8"),context);
(async()=>{
 const a=vm.runInContext("showProfile()",context);
 context.collectionId="b";
 const b=vm.runInContext("showProfile()",context);
 assert.equal(pending.length,2);
 pending[1].resolve({client_label:"B",rooms:"5",requirements:"метро\nпарк",note:"private B"});await b;
 pending[0].resolve({client_label:"A",rooms:"2",requirements:"wrong",note:"private A"});await a;
 assert.equal(el("profile-client").value,"B");assert.equal(el("profile-note").value,"private B");assert.equal(el("profile-rooms").value,"5");assert.equal(el("profile-requirements").value,"метро\nпарк");
 vm.runInContext("showPdf()",context);
 assert.equal(el("pdf-save").disabled,false,"selected single property despite large collection");
 assert.equal(el("pdf-notes").checked,false);assert.equal(el("pdf-subtitle").value,"");assert.equal(el("pdf-logo-name").textContent,"Без логотипа");
 const options=vm.runInContext("pdfOptions()",context);
 assert.equal(options.includeNotes,false);assert.equal(options.logoPath,null);assert.equal(options.subtitle,"");assert.equal(options.design,"light");
 context.checked.clear();vm.runInContext("showPdf()",context);
 assert.equal(el("pdf-save").disabled,true,"over 20 properties cannot generate all");
 console.log("PASS client profile request race, exact room/multiline values, PDF privacy defaults and count cap");
})().catch(e=>{console.error(e);process.exitCode=1;});
