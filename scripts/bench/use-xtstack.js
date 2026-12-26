ObjC.import('CoreGraphics');
const se = Application('System Events');
const proc = se.processes.byName('xtstack-gui');
proc.frontmost = true;
delay(0.5);
const win = proc.windows()[0];
const pos = win.position();
const size = win.size();
const cx = pos[0] + size[0] / 2;
const cy = pos[1] + size[1] / 2;
const start = Date.now();
const screen = (k) => {
  se.keystroke(k, { using: 'command down' });
  delay(0.5);
};
const wheel = (ms, dy) => {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const ev = $.CGEventCreateScrollWheelEvent($(), $.kCGScrollEventUnitPixel, 1, dy);
    $.CGEventSetLocation(ev, $.CGPointMake(cx, cy));
    $.CGEventPost($.kCGHIDEventTap, ev);
    delay(0.04);
  }
};
screen('2');
wheel(2000, -120);
screen('3');
wheel(1500, -120);
screen('4');
wheel(1000, -120);
screen('5');
wheel(1000, -120);
screen('1');
String(Date.now() - start);
