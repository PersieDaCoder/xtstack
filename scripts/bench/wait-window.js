const se = Application('System Events');
let t = -1;
for (let i = 0; i < 3000; i++) {
  try {
    const p = se.processes.byName('xtstack-gui');
    if (p.exists() && p.windows().length > 0) {
      t = Date.now();
      break;
    }
  } catch (e) {}
  delay(0.02);
}
String(t);
