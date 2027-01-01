const assert = require("node:assert/strict");
const {capturePage} = require("./capture.js");

global.location = {protocol: "https:", href: "https://example.com/apartment"};
const node = (text, attrs = {}, tagName = "DIV", outerHTML = "", selectors = {}) => ({
  textContent: text,
  tagName, outerHTML,
  getAttribute: key => attrs[key] ?? null,
  querySelectorAll: selector => selectors[selector] || [],
  getClientRects: () => [1],
  closest: () => null
});
const meta = node("",{property:"og:title",content:"Flat"},"META",'<meta property="og:title" content="Flat">');
const dtype = node("Общая площадь:", {}, "DT");
dtype.nextElementSibling = node("54,2 м²", {}, "DD");
const complex = node("ЖК", {}, "DT");
complex.nextElementSibling = node("Лунный сад", {}, "DD");
const otherLabel = node("Площадь кухни", {}, "DT");
otherLabel.nextElementSibling = node("10 м²", {}, "DD");
const title = node("Flat", {}, "H1");
const structured = node('{"@type":"Apartment","name":"Flat"}', {}, "SCRIPT", '<script type="application/ld+json">{"@type":"Apartment","name":"Flat"}</script>');
const broken = node('{"@type":"Apartment"', {}, "SCRIPT", '<script type="application/ld+json">{"@type":"Apartment"</script>');
const page = (selectors, scopes = []) => {
  global.document = {
    title: "Flat",
    head: node("", {}, "HEAD", "", {"meta": [meta]}),
    querySelectorAll: s => ({
      "[itemscope][itemtype]": scopes,
      'script[type="application/ld+json"]': [structured, broken],
      ...selectors
    })[s] || []
  };
};
const scope = node("", {itemscope: "", itemtype: "https://schema.org/Apartment"}, "MAIN", "", {
  "h1": [title],
  "[itemprop~=\"price\"]": [node("12 000 000 ₽")],
  "[itemprop~=\"numberOfRooms\"]": [node("2")],
  "[itemprop~=\"addressLocality\"]": [node("Москва")],
  "[itemprop~=\"streetAddress\"]": [node("Тестовая ул., 1")],
  "dt": [dtype, complex, otherLabel]
});
page({"main": [scope], "h1":[title]}, [scope]);
let result = capturePage();
assert.equal(result.price, "12 000 000 ₽");
assert.equal(result.title, "Flat");
assert.equal(result.url, "https://example.com/apartment");
assert.equal(result.area, "54,2 м²");
assert.equal(result.rooms, "2");
assert.equal(result.complex, "Лунный сад");
assert.equal(result.address, "Москва, Тестовая ул., 1");
assert.match(result.metadata, /og:title/);
assert.match(result.metadata, /<\/script>$/);
assert.equal((result.metadata.match(/application\/ld\+json/g) || []).length, 1);

const conflicting = node("", {}, "MAIN", "", {
  "[itemprop~=\"price\"]": [node("1 000 ₽"), node("10 000 000 ₽")],
  "[itemprop~=\"numberOfBedrooms\"]": [node("2")],
  "[itemprop~=\"floorSize\"] [itemprop~=\"value\"]": [node("600")],
  "[itemprop~=\"floorSize\"] [itemprop~=\"unitCode\"]": [node("FTK")],
  "dt": [otherLabel]
});
page({"main": [conflicting], "h1": [title]});
result = capturePage();
assert.equal(result.price, "");
assert.equal(result.area, "");
assert.equal(result.rooms, "");
assert.equal(result.complex, "");
const unrelated = node("", {}, "MAIN", "", {"dt":[otherLabel]});
page({"main":[unrelated], "h1":[title], "[itemprop~=\"price\"]":[node("99 ₽")]});
assert.equal(capturePage().price, "");
global.location.protocol = "file:";
assert.throws(capturePage, /Откройте/);
console.log("PASS browser capture fixtures: listing scope, labels, structured data, conflicting price, non-metric area, unrelated price, protocol");
