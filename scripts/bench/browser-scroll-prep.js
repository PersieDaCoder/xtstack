const page = await browser.getPage("bench");
await page.goto("https://dev.azure.com/dnceng/public/_workitems/edit/684/", { timeout: 90000, waitUntil: "domcontentloaded" });
const deadline = Date.now() + 60000;
while (Date.now() < deadline) {
  const ok = await page.evaluate(() => Array.from(document.querySelectorAll('*')).some(e => e.scrollHeight - e.clientHeight > 150 && e.clientHeight > 100));
  if (ok) break;
  await new Promise(r => setTimeout(r, 200));
}
console.log("prepared " + Date.now());
