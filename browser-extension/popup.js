document.getElementById("capture").addEventListener("click", async () => {
  const status=document.getElementById("status");
  try {
    const [tab]=await chrome.tabs.query({active:true,currentWindow:true});
    const result=await chrome.scripting.executeScript({target:{tabId:tab.id},func:capturePage});
    const entry=result[0].result;
    await navigator.clipboard.writeText("RealtyPocket/2\n"+JSON.stringify(entry));
    status.textContent="Готово! В RealtyPocket нажмите «Из браузера» и проверьте поля.";
  }catch(e){status.textContent="Не получилось прочитать страницу: "+e.message;}
});