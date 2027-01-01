// Read only listing-related data on the active tab when the user clicks.
function capturePage() {
  const clean = value => String(value || "").replace(/\s+/g, " ").trim().slice(0, 1000);
  const from = (selectors) => {
    for (const selector of selectors) {
      const element = document.querySelector(selector);
      if (!element) continue;
      const value = clean(element.getAttribute("content") || element.textContent);
      if (value) return value;
    }
    return "";
  };
  if (!/^https?:$/.test(location.protocol)) throw new Error("Откройте страницу объявления.");
  const meta = Array.from(document.querySelectorAll("meta")).filter(el => {
    const key = (el.getAttribute("property") || el.getAttribute("name") || el.getAttribute("itemprop") || "").toLowerCase();
    return key.startsWith("og:") || key.startsWith("twitter:") || key.startsWith("product:") || ["description","price","name"].includes(key);
  }).map(el => el.outerHTML).join("").slice(0, 90000);
  const structured = Array.from(document.querySelectorAll('script[type="application/ld+json"]'))
    .map(el => el.outerHTML).filter(s => s.length < 200000).join("").slice(0, 350000);
  const title = clean(document.title);
  const price = from(['meta[itemprop="price"]','[itemprop="price"]','[data-marker="item-view/item-price"]','[data-name="PriceInfo"] [data-testid="price"]']);
  const address = from(['[itemprop="streetAddress"]','[data-marker="item-view/item-address"]']);
  const area = from(['[itemprop="floorSize"] [itemprop="value"]','[itemprop="floorSize"][content]']);
  const rooms = from(['[itemprop="numberOfRooms"]','[itemprop="numberOfBedrooms"]']);
  return {url:location.href.slice(0, 4000),title,heading:from(["h1"]),metadata:meta+structured,price,address,area,rooms,complex:""};
}
if(typeof module!=="undefined") module.exports={capturePage};
