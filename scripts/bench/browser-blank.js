const page = await browser.getPage("bench");
for (const p of await browser.listPages()) {
  if (p.name !== "bench") {
    await (await browser.getPage(p.id)).close();
  }
}
console.log("ready " + Date.now());
console.log("tabs " + (await browser.listPages()).length);
