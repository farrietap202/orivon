// node tap.mjs "text" [x y]: finds the text on the phone's screen and touches it, scrolling if needed.
// Some WebViews keep giving the test the previous screen: then x y (pixels of that emulator) is touched.
import { execSync } from 'node:child_process';
const [, , want, fx, fy] = process.argv;
const adb = (c) => execSync(`adb ${c}`, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const size = adb('shell wm size').match(/(\d+)x(\d+)/);
const [w, h] = [+size[1], +size[2]];
for (let n = 0; n < 12; n++) {
  let xml = '';
  try {
    adb('shell uiautomator dump /sdcard/ui.xml');
    xml = adb('exec-out cat /sdcard/ui.xml');
  } catch {
    // the screen was still moving
  }
  for (const node of xml.match(/<node [^>]+>/g) ?? []) {
    const label = (node.match(/ text="([^"]*)"/)?.[1] ?? '') + ' ' + (node.match(/content-desc="([^"]*)"/)?.[1] ?? '');
    const b = node.match(/bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/);
    if (!b || !label.includes(want)) continue;
    const [x, y] = [(+b[1] + +b[3]) >> 1, (+b[2] + +b[4]) >> 1];
    // below this line is the app's own bar
    if (+b[4] - +b[2] < 8 || y > h * 0.86 || y < h * 0.1) continue;
    adb(`shell input tap ${x} ${y}`);
    console.log(`tapped «${want}» at ${x},${y}`);
    process.exit(0);
  }
  if (fx && n >= 3) {
    adb(`shell input tap ${fx} ${fy}`);
    console.log(`tapped where «${want}» is drawn: ${fx},${fy}`);
    process.exit(0);
  }
  if (n > 1 && !fx) adb(`shell input swipe ${w >> 1} ${Math.round(h * 0.7)} ${w >> 1} ${Math.round(h * 0.45)} 400`);
  await wait(1200);
}
console.error(`«${want}» is not on the screen`);
process.exit(1);
