const page = await browser.getPage("bench");
const hasScroller = () => page.evaluate(() => Array.from(document.querySelectorAll('*')).some(e => e.scrollHeight - e.clientHeight > 150 && e.clientHeight > 100));
const deadline = Date.now() + 30000;
while (!(await hasScroller())) {
  if (Date.now() > deadline) {
    throw new Error("no scrollable container on the page");
  }
  await new Promise(r => setTimeout(r, 200));
}
await page.evaluate(() => {
  let best = document.scrollingElement;
  let gap = 0;
  for (const e of document.querySelectorAll('*')) {
    const g = e.scrollHeight - e.clientHeight;
    if (e.clientHeight > 100 && g > gap) {
      gap = g;
      best = e;
    }
  }
  window.__el = best;
  window.__ts = [];
  window.__pos = [];
  window.__on = true;
  const tick = (t) => {
    if (window.__on) {
      window.__ts.push(t);
      window.__pos.push(window.__el.scrollTop);
      requestAnimationFrame(tick);
    }
  };
  requestAnimationFrame(tick);
});
const center = await page.evaluate(() => ({ x: Math.round(window.innerWidth / 2), y: Math.round(window.innerHeight / 2) }));
await page.mouse.move(center.x, center.y);
const start = Date.now();
let wheels = 0;
while (Date.now() - start < 6000) {
  const down = Math.floor((Date.now() - start) / 1000) % 2 === 0;
  await page.mouse.wheel({ deltaY: down ? 30 : -30 });
  wheels++;
  await new Promise(r => setTimeout(r, 40));
}
const res = await page.evaluate(() => {
  window.__on = false;
  return { ts: window.__ts, pos: window.__pos, max: window.__el.scrollHeight - window.__el.clientHeight };
});
const gaps = [];
for (let i = 1; i < res.ts.length; i++) gaps.push(res.ts[i] - res.ts[i - 1]);
let travel = 0;
for (let i = 1; i < res.pos.length; i++) travel += Math.abs(res.pos[i] - res.pos[i - 1]);
const sorted = gaps.slice().sort((a, b) => a - b);
const q = (p) => sorted.length ? sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))] : 0;
console.log("wheels " + wheels);
console.log("scrolled_px " + Math.round(travel));
console.log("scroll_range_px " + Math.round(res.max));
console.log("frames " + gaps.length);
console.log("frame_median_ms " + q(0.5).toFixed(2));
console.log("frame_p95_ms " + q(0.95).toFixed(2));
console.log("frame_over_33ms " + gaps.filter(g => g > 33.4).length);
console.log("seconds " + ((Date.now() - start) / 1000).toFixed(2));
