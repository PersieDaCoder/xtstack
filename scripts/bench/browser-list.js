const page = await browser.getPage("bench");
await page.goto("https://dev.azure.com/dnceng/public/_workitems/recentlyupdated/", { timeout: 90000, waitUntil: "domcontentloaded" });
const deadline = Date.now() + 90000;
let rows = 0;
while (Date.now() < deadline) {
  rows = await page.evaluate(() => document.querySelectorAll('a[href*="_workitems/edit/"]').length);
  if (rows > 0) break;
  await new Promise(r => setTimeout(r, 100));
}
console.log("usable " + Date.now());
console.log("rows " + rows);
await page.waitForLoad({ timeout: 3000 });
console.log("url " + page.url());
