// Read only listing-related data on the active tab when the user clicks.
function capturePage() {
  const clean = value => String(value ?? "").replace(/\s+/g, " ").trim().slice(0, 1000);
  const all = (root, selector) => Array.from(root.querySelectorAll(selector));
  const distinct = values => [...new Set(values.map(clean).filter(Boolean))];
  const visible = el => {
    if (el.tagName === "META" || el.tagName === "LINK") return true;
    if (el.closest?.('[hidden],[aria-hidden="true"]')) return false;
    return !el.getClientRects || el.getClientRects().length > 0;
  };
  const elementValue = el => clean(el.getAttribute("content") || el.getAttribute("value") || el.textContent);
  // An ambiguous selector never yields the first arbitrary matching value.
  const from = (root, selectors) => {
    if (!root) return "";
    for (const selector of selectors) {
      const values = distinct(all(root, selector).filter(visible).map(elementValue));
      if (values.length > 1) return "";
      if (values.length === 1) return values[0];
    }
    return "";
  };
  const one = (root, selector) => {
    const nodes = all(root, selector).filter(visible);
    return nodes.length === 1 ? nodes[0] : null;
  };
  const scopes = all(document, "[itemscope][itemtype]").filter(el => visible(el) &&
    /(?:^|\/)(RealEstateListing|Apartment|House|SingleFamilyResidence|Accommodation|Residence|ApartmentComplex|Room)(?:\s|$)/.test(el.getAttribute("itemtype") || ""));
  const declared = scopes.filter(el => (el.getAttribute("itemprop") || "").split(/\s+/).includes("mainEntity"));
  const primary = declared.length === 1 ? declared[0] : scopes.length === 1 ? scopes[0] : null;
  const main = one(document, "main") || one(document, "article");
  const scope = primary || (scopes.length === 0 ? main : null);
  const budgeted = (chunks, limit) => {
    const encoder = new TextEncoder();
    let result = "", used = 0;
    for (const part of chunks) {
      const bytes = encoder.encode(part).length;
      if (used + bytes > limit) continue;
      result += part;
      used += bytes;
    }
    return result;
  };
  // Only whole metadata elements are copied: a size limit must not truncate JSON-LD.
  if (!/^https?:$/.test(location.protocol)) throw new Error("Откройте страницу объявления.");
  const meta = budgeted(all(document.head || document, "meta").filter(el => {
    const key = (el.getAttribute("property") || el.getAttribute("name") || el.getAttribute("itemprop") || "").toLowerCase();
    return key.startsWith("og:") || key.startsWith("twitter:") || key.startsWith("product:") ||
      ["description", "price", "pricecurrency", "name"].includes(key);
  }).map(el => el.outerHTML), 80000);
  const structured = budgeted(all(document, 'script[type="application/ld+json"]').map(el => {
    try {
      // Ignore scripts that lack any property schema. Retain the graph so referenced nodes remain available.
      const input = (el.textContent || "").trim();
      JSON.parse(input);
      if (!/"(?:@type|itemOffered|mainEntity)"\s*:\s*[\[{"']/.test(input) ||
          !/(?:RealEstateListing|Apartment|House|SingleFamilyResidence|Accommodation|Residence|ApartmentComplex|Room|floorSize|numberOfRooms)/.test(input)) return "";
      return el.outerHTML;
    } catch { return ""; }
  }), 300000);
  const labeled = (root, labels) => {
    if (!root) return "";
    const normalize = s => clean(s).toLowerCase().replace(/[:：]\s*$/, "");
    const allowed = labels.map(normalize);
    const values = [];
    for (const label of all(root, "dt")) {
      const value = label.nextElementSibling;
      if (visible(label) && allowed.includes(normalize(label.textContent)) &&
          value?.tagName === "DD" && visible(value)) values.push(elementValue(value));
    }
    for (const el of all(root, "[data-label]")) {
      if (visible(el) && allowed.includes(normalize(el.getAttribute("data-label"))))
        values.push(elementValue(el));
    }
    const found = distinct(values);
    return found.length === 1 ? found[0] : "";
  };
  const direct = (selectors) => from(document, selectors); // Specific listing-view selectors only.
  const field = (selectors) => from(scope, selectors);
  const area = field(['[itemprop~="floorSize"] [itemprop~="value"]','[itemprop~="floorSize"][content]','[itemprop~="floorSize"]']) ||
    direct(['[data-testid="total-area"]','[data-marker="item-view/item-area"]']) ||
    labeled(scope, ["Общая площадь","Площадь квартиры","Total area","Floor area"]);
  const price = direct(['[data-marker="item-view/item-price"]','[data-name="PriceInfo"] [data-testid="price"]']) ||
    field(['[itemprop~="price"]']) ||
    labeled(primary, ["Цена","Стоимость объекта","Стоимость квартиры","Listing price"]);
  const locality = field(['[itemprop~="addressLocality"]']);
  const street = field(['[itemprop~="streetAddress"]']);
  const address = direct(['[data-marker="item-view/item-address"]']) ||
    (street ? [locality, street].filter(Boolean).join(", ") : "") ||
    labeled(scope, ["Адрес","Адрес объекта","Property address"]) || locality;
  const rooms = field(['[itemprop~="numberOfRooms"]']) ||
    direct(['[data-testid="number-of-rooms"]','[data-testid="rooms-count"]']) ||
    labeled(scope, ["Количество комнат","Кол-во комнат","Комнат","Комнаты","Room count","Number of rooms"]);
  const complex = direct(['[data-testid="residential-complex"]','[data-testid="complex-name"]']) ||
    labeled(scope, ["Жилой комплекс","ЖК","Residential complex","Apartment complex"]);
  // A currency outside the ruble catalog's numeric format is retained explicitly for display,
  // and a value expressed in square feet is never submitted as square metres.
  const unit = field(['[itemprop~="floorSize"] [itemprop~="unitCode"]','[itemprop~="floorSize"] [itemprop~="unitText"]']);
  const metric = !unit || /^(MTK|m2|m²|m\^2|sqm|sq m|square metres?|square meters?|м²|м2|кв\.?\s?м)$/i.test(unit);
  const metricArea = metric && !/(sq\.?\s?ft|ft²|ft2|square feet|кв\.?\s?фут)/i.test(area) ? area : "";
  const title = clean(document.title);
  return {
    url: location.href.slice(0, 4000),
    title,
    heading: from(scope, ["h1"]) || direct(["h1"]),
    metadata: meta + structured,
    price,
    priceCurrency: field(['[itemprop~="priceCurrency"]']),
    address: clean(address),
    area: metricArea,
    rooms,
    complex
  };
}
if (typeof module !== "undefined") module.exports = {capturePage};
