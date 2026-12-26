const page = await browser.getPage("bench");
const urls = [
  "https://dev.azure.com/dnceng/public/_workitems/edit/228/",
  "https://dev.azure.com/dnceng/public/_workitems/edit/684/",
  "https://dev.azure.com/dnceng/public/_workitems/recentlyupdated/"
];
for (const u of urls) {
  await page.goto(u, { timeout: 90000, waitUntil: "domcontentloaded" });
  const deadline = Date.now() + 60000;
  while (Date.now() < deadline) {
    const n = await page.evaluate(() => document.body ? document.body.innerText.length : 0);
    if (n > 800) break;
    await new Promise(r => setTimeout(r, 100));
  }
  console.log("page " + u.split("dnceng/public/")[1] + " " + Date.now());
}
