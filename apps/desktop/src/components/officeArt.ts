// Realistic top-down rendering for the virtual office.
//
// Performance model: everything that does not move (floor, walls, windows, light pools, desks,
// furniture, plants) is painted ONCE into an offscreen canvas at 2x resolution and blitted each
// frame. Per frame we only draw monitors, printers, people and one lighting overlay. The look
// follows the local time of day (window light, warm lamps at night) and the static layer is
// rebuilt at most once per hour.

export const RES = 2; // internal pixel ratio for crisp output on HiDPI screens

export interface ZoneLike {
  dept: string;
  titleEn: string;
  titleEs: string;
  x: number;
  y: number;
  w: number;
  h: number;
  accent: string;
}
export interface PointLike {
  x: number;
  y: number;
}
export interface DeskSlot {
  hx: number;
  hy: number;
  zone: ZoneLike;
  code: number;
}

// ------------------------------------------------------------------------------------------------
// Helpers
// ------------------------------------------------------------------------------------------------

function rng(seed: number) {
  let s = seed >>> 0 || 1;
  return () => {
    s ^= s << 13;
    s ^= s >>> 17;
    s ^= s << 5;
    return ((s >>> 0) % 100000) / 100000;
  };
}

function shade(hex: string, amt: number): string {
  const n = parseInt(hex.replace('#', ''), 16);
  const r = Math.max(0, Math.min(255, ((n >> 16) & 255) + amt));
  const g = Math.max(0, Math.min(255, ((n >> 8) & 255) + amt));
  const b = Math.max(0, Math.min(255, (n & 255) + amt));
  return `rgb(${r},${g},${b})`;
}

function withShadow(ctx: CanvasRenderingContext2D, blur: number, oy: number, alpha: number, draw: () => void) {
  ctx.save();
  ctx.shadowColor = `rgba(0,0,0,${alpha})`;
  ctx.shadowBlur = blur * RES;
  ctx.shadowOffsetY = oy * RES;
  ctx.shadowOffsetX = oy * 0.4 * RES;
  draw();
  ctx.restore();
}

/** 0 = deep night, 1 = full day. Smooth dawn/dusk around 6:00 and 18:00 (Costa Rica). */
export function daylight(hour: number): number {
  const h = hour % 24;
  if (h >= 7 && h <= 17) return 1;
  if (h < 5 || h > 19) return 0;
  return h < 12 ? (h - 5) / 2 : (19 - h) / 2;
}

// ------------------------------------------------------------------------------------------------
// Static layer
// ------------------------------------------------------------------------------------------------

function drawFloor(ctx: CanvasRenderingContext2D, W: number, H: number) {
  const x0 = 18,
    y0 = 28,
    x1 = W - 18,
    y1 = H - 66;
  // Warm oak planks with per-plank tone, staggered joints and fine grain.
  const r = rng(7);
  const plankH = 11;
  ctx.save();
  ctx.beginPath();
  ctx.roundRect(x0, y0, x1 - x0, y1 - y0, 14);
  ctx.clip();
  for (let y = y0, row = 0; y < y1; y += plankH, row++) {
    let x = x0 - (row % 3) * 37;
    while (x < x1) {
      const len = 90 + r() * 70;
      const tone = 98 + Math.floor(r() * 26);
      ctx.fillStyle = `rgb(${tone + 34},${tone + 4},${tone - 30})`;
      ctx.fillRect(x, y, len, plankH);
      // grain
      ctx.strokeStyle = `rgba(60,35,15,${0.08 + r() * 0.08})`;
      ctx.lineWidth = 0.5;
      for (let g = 0; g < 3; g++) {
        const gy = y + 2 + r() * (plankH - 4);
        ctx.beginPath();
        ctx.moveTo(x + 2, gy);
        ctx.bezierCurveTo(x + len * 0.3, gy + r() * 2 - 1, x + len * 0.7, gy + r() * 2 - 1, x + len - 2, gy);
        ctx.stroke();
      }
      // seam
      ctx.fillStyle = 'rgba(40,24,10,0.35)';
      ctx.fillRect(x + len - 0.6, y, 0.6, plankH);
      x += len;
    }
    ctx.fillStyle = 'rgba(40,24,10,0.28)';
    ctx.fillRect(x0, y + plankH - 0.5, x1 - x0, 0.5);
  }
  // varnish sheen + darker edges (ambient occlusion along the walls)
  const sheen = ctx.createLinearGradient(x0, y0, x1, y1);
  sheen.addColorStop(0, 'rgba(255,240,220,0.06)');
  sheen.addColorStop(0.5, 'rgba(255,255,255,0)');
  sheen.addColorStop(1, 'rgba(0,0,0,0.12)');
  ctx.fillStyle = sheen;
  ctx.fillRect(x0, y0, x1 - x0, y1 - y0);
  const ao = 26;
  const edges: [number, number, number, number, number, number, number, number][] = [
    [x0, y0, x1 - x0, ao, x0, y0, x0, y0 + ao],
    [x0, y1 - ao, x1 - x0, ao, x0, y1, x0, y1 - ao],
    [x0, y0, ao, y1 - y0, x0, y0, x0 + ao, y0],
    [x1 - ao, y0, ao, y1 - y0, x1, y0, x1 - ao, y0],
  ];
  edges.forEach(([rx, ry, rw, rh, gx0, gy0, gx1, gy1]) => {
    const g = ctx.createLinearGradient(gx0, gy0, gx1, gy1);
    g.addColorStop(0, 'rgba(0,0,0,0.35)');
    g.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = g;
    ctx.fillRect(rx, ry, rw, rh);
  });
  ctx.restore();
}

function drawWallsAndWindows(ctx: CanvasRenderingContext2D, W: number, H: number, day: number) {
  // Outer shell
  ctx.fillStyle = '#0b0f17';
  ctx.fillRect(0, 0, W, H);
  // Wall band with a lit top edge
  ctx.strokeStyle = '#3b3f4a';
  ctx.lineWidth = 8;
  ctx.beginPath();
  ctx.roundRect(14, 24, W - 28, H - 86, 16);
  ctx.stroke();
  ctx.strokeStyle = 'rgba(255,255,255,0.10)';
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.roundRect(10, 20, W - 20, H - 78, 18);
  ctx.stroke();

  // Floor-to-ceiling windows on the north wall: sky colour follows the time of day.
  const skyTop = day > 0.5 ? '#7cc4f2' : day > 0 ? '#f4a261' : '#0f1d3a';
  const skyBot = day > 0.5 ? '#d6efff' : day > 0 ? '#ffd6a0' : '#1c2c55';
  for (let wx = 40; wx < W - 80; wx += 104) {
    const g = ctx.createLinearGradient(0, 14, 0, 30);
    g.addColorStop(0, skyTop);
    g.addColorStop(1, skyBot);
    ctx.fillStyle = g;
    ctx.fillRect(wx, 16, 90, 12);
    ctx.fillStyle = 'rgba(255,255,255,0.35)';
    ctx.fillRect(wx + 4, 17, 20, 1.2);
    ctx.strokeStyle = '#555b66';
    ctx.lineWidth = 1.5;
    ctx.strokeRect(wx, 16, 90, 12);
    ctx.beginPath();
    ctx.moveTo(wx + 45, 16);
    ctx.lineTo(wx + 45, 28);
    ctx.stroke();
    if (day === 0) {
      // city lights at night
      const r = rng(wx);
      for (let i = 0; i < 8; i++) {
        ctx.fillStyle = `rgba(255,220,140,${0.4 + r() * 0.5})`;
        ctx.fillRect(wx + 3 + r() * 84, 22 + r() * 5, 1.2, 1.2);
      }
    }
  }
}

function drawLightPools(ctx: CanvasRenderingContext2D, W: number, H: number, day: number) {
  ctx.save();
  ctx.globalCompositeOperation = 'lighter';
  // Daylight shafts falling from the windows
  if (day > 0) {
    for (let wx = 40; wx < W - 80; wx += 104) {
      const g = ctx.createLinearGradient(0, 28, 0, 230);
      g.addColorStop(0, `rgba(255,244,214,${0.16 * day})`);
      g.addColorStop(1, 'rgba(255,244,214,0)');
      ctx.fillStyle = g;
      ctx.beginPath();
      ctx.moveTo(wx, 28);
      ctx.lineTo(wx + 90, 28);
      ctx.lineTo(wx + 130, 230);
      ctx.lineTo(wx + 30, 230);
      ctx.closePath();
      ctx.fill();
    }
  }
  // Ceiling lamps: warm pools, stronger at night
  const lampAlpha = 0.07 + (1 - day) * 0.12;
  for (let lx = 110; lx < W - 60; lx += 190) {
    for (const ly of [150, 430]) {
      const g = ctx.createRadialGradient(lx, ly, 4, lx, ly, 120);
      g.addColorStop(0, `rgba(255,214,150,${lampAlpha})`);
      g.addColorStop(1, 'rgba(255,214,150,0)');
      ctx.fillStyle = g;
      ctx.fillRect(lx - 120, ly - 120, 240, 240);
    }
  }
  ctx.restore();
}

function drawZone(ctx: CanvasRenderingContext2D, z: ZoneLike, lang: 'es' | 'en') {
  // Area rug with soft shadow and woven texture
  withShadow(ctx, 6, 2, 0.35, () => {
    // Neutral charcoal carpet tiles; the department colour is only a light tint and the border.
    ctx.fillStyle = '#2b2d31';
    ctx.beginPath();
    ctx.roundRect(z.x + 4, z.y + 30, z.w - 8, z.h - 36, 10);
    ctx.fill();
  });
  ctx.save();
  ctx.beginPath();
  ctx.roundRect(z.x + 4, z.y + 30, z.w - 8, z.h - 36, 10);
  ctx.clip();
  ctx.fillStyle = z.accent + '14';
  ctx.fillRect(z.x, z.y + 30, z.w, z.h);
  // carpet tiles: alternating pile direction
  for (let ty = z.y + 30; ty < z.y + z.h; ty += 24) {
    for (let tx = z.x + 4; tx < z.x + z.w; tx += 24) {
      if (((tx - z.x) / 24 + (ty - z.y) / 24) % 2 < 1) {
        ctx.fillStyle = 'rgba(255,255,255,0.025)';
        ctx.fillRect(tx, ty, 24, 24);
      }
    }
  }
  const r = rng(z.x * 31 + z.y);
  for (let i = 0; i < (z.w * z.h) / 14; i++) {
    ctx.fillStyle = r() > 0.5 ? `rgba(255,255,255,${r() * 0.04})` : `rgba(0,0,0,${r() * 0.08})`;
    ctx.fillRect(z.x + r() * z.w, z.y + 30 + r() * z.h, 1.2, 1.2);
  }
  ctx.strokeStyle = z.accent + '66';
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  ctx.roundRect(z.x + 10, z.y + 36, z.w - 20, z.h - 48, 8);
  ctx.stroke();
  ctx.restore();

  // Low glass partition along the top and left side
  ctx.fillStyle = 'rgba(180,220,255,0.10)';
  ctx.fillRect(z.x, z.y + 6, z.w * 0.74, 5);
  ctx.fillRect(z.x, z.y + 6, 5, z.h * 0.45);
  ctx.fillStyle = 'rgba(255,255,255,0.35)';
  ctx.fillRect(z.x, z.y + 6, z.w * 0.74, 1);
  ctx.fillStyle = '#5b6370';
  for (let px = z.x; px < z.x + z.w * 0.74; px += 46) ctx.fillRect(px, z.y + 5, 2, 7);

  // Wall sign: frosted glass plate with department colour
  withShadow(ctx, 4, 1, 0.4, () => {
    ctx.fillStyle = 'rgba(15,20,30,0.82)';
    ctx.beginPath();
    ctx.roundRect(z.x + 10, z.y + 13, 186, 19, 5);
    ctx.fill();
  });
  ctx.fillStyle = z.accent;
  ctx.fillRect(z.x + 10, z.y + 13, 4, 19);
  ctx.fillStyle = '#f3f4f6';
  ctx.font = '600 10.5px Inter, sans-serif';
  ctx.textAlign = 'left';
  ctx.fillText(lang === 'es' ? z.titleEs : z.titleEn, z.x + 20, z.y + 26);

  // Large potted plant in the corner
  drawPlant(ctx, z.x + z.w - 20, z.y + 44, 14, z.x + z.y);
}

export function drawPlant(ctx: CanvasRenderingContext2D, x: number, y: number, size: number, seed: number) {
  withShadow(ctx, 6, 3, 0.45, () => {
    const pot = ctx.createRadialGradient(x - size * 0.2, y - size * 0.2, 1, x, y, size * 0.55);
    pot.addColorStop(0, '#d6d3d1');
    pot.addColorStop(1, '#78716c');
    ctx.fillStyle = pot;
    ctx.beginPath();
    ctx.arc(x, y, size * 0.55, 0, Math.PI * 2);
    ctx.fill();
  });
  // Bushy foliage: several layers of soft, rounded leaves, darker underneath, lit from the top-left.
  const r = rng(seed + 11);
  const greens = ['#1f4d2b', '#2c6a3a', '#3b7f45', '#4f9a56'];
  for (let layer = 0; layer < 3; layer++) {
    const count = 7 - layer;
    const reach = size * (0.95 - layer * 0.22);
    for (let i = 0; i < count; i++) {
      const ang = (i / count) * Math.PI * 2 + layer * 0.5 + r() * 0.6;
      const lx = x + Math.cos(ang) * reach * 0.45;
      const ly = y + Math.sin(ang) * reach * 0.45;
      ctx.fillStyle = greens[Math.min(3, layer + (r() > 0.5 ? 1 : 0))];
      ctx.beginPath();
      ctx.ellipse(lx, ly, reach * 0.42, reach * 0.26, ang, 0, Math.PI * 2);
      ctx.fill();
    }
  }
  ctx.fillStyle = 'rgba(255,255,255,0.12)';
  ctx.beginPath();
  ctx.arc(x - size * 0.15, y - size * 0.2, size * 0.18, 0, Math.PI * 2);
  ctx.fill();
}

function drawChair(ctx: CanvasRenderingContext2D, x: number, y: number) {
  // Five-star base hint, seat and curved backrest (seen from above)
  ctx.strokeStyle = '#2a2d33';
  ctx.lineWidth = 1.6;
  for (let i = 0; i < 5; i++) {
    const a = -Math.PI / 2 + (i * Math.PI * 2) / 5;
    ctx.beginPath();
    ctx.moveTo(x, y + 4);
    ctx.lineTo(x + Math.cos(a) * 11, y + 4 + Math.sin(a) * 11);
    ctx.stroke();
  }
  withShadow(ctx, 4, 2, 0.5, () => {
    const seat = ctx.createRadialGradient(x - 3, y, 1, x, y + 2, 11);
    seat.addColorStop(0, '#4b5563');
    seat.addColorStop(1, '#1f2937');
    ctx.fillStyle = seat;
    ctx.beginPath();
    ctx.roundRect(x - 10, y - 5, 20, 15, 6);
    ctx.fill();
  });
  ctx.fillStyle = '#111827';
  ctx.beginPath();
  ctx.roundRect(x - 11, y + 8, 22, 6, 3);
  ctx.fill();
}

function drawDesk(ctx: CanvasRenderingContext2D, s: DeskSlot) {
  const { hx, hy } = s;
  drawChair(ctx, hx, hy + 2);
  // Desk top: light oak with edge highlight and a real drop shadow
  withShadow(ctx, 7, 3, 0.5, () => {
    const top = ctx.createLinearGradient(hx - 26, hy - 30, hx + 26, hy - 10);
    top.addColorStop(0, '#e7d3b0');
    top.addColorStop(1, '#c9a979');
    ctx.fillStyle = top;
    ctx.beginPath();
    ctx.roundRect(hx - 27, hy - 31, 54, 21, 3);
    ctx.fill();
  });
  ctx.fillStyle = 'rgba(255,255,255,0.35)';
  ctx.fillRect(hx - 26, hy - 30.5, 52, 1);
  ctx.fillStyle = 'rgba(80,50,20,0.35)';
  ctx.fillRect(hx - 27, hy - 11, 54, 1.4);
  // Monitor stand + bezel (screen pixels are drawn per frame)
  ctx.fillStyle = '#9ca3af';
  ctx.fillRect(hx - 3, hy - 22, 6, 3);
  withShadow(ctx, 3, 1, 0.4, () => {
    ctx.fillStyle = '#111318';
    ctx.beginPath();
    ctx.roundRect(hx - 14, hy - 30, 28, 8, 1.5);
    ctx.fill();
  });
  // Keyboard with key rows, mouse, mug, papers
  ctx.fillStyle = '#e5e7eb';
  ctx.beginPath();
  ctx.roundRect(hx - 11, hy - 18, 18, 5, 1);
  ctx.fill();
  ctx.fillStyle = '#9ca3af';
  for (let k = 0; k < 7; k++) ctx.fillRect(hx - 10 + k * 2.4, hy - 17, 1.6, 1);
  for (let k = 0; k < 7; k++) ctx.fillRect(hx - 10 + k * 2.4, hy - 15.3, 1.6, 1);
  ctx.fillStyle = '#f3f4f6';
  ctx.beginPath();
  ctx.ellipse(hx + 12, hy - 15.5, 1.8, 2.4, 0, 0, Math.PI * 2);
  ctx.fill();
  const r = rng(s.code * 97 + 3);
  if (r() > 0.35) {
    ctx.fillStyle = '#f9fafb';
    ctx.beginPath();
    ctx.arc(hx - 21, hy - 19, 2.8, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = '#5b3a1e';
    ctx.beginPath();
    ctx.arc(hx - 21, hy - 19, 1.8, 0, Math.PI * 2);
    ctx.fill();
  }
  if (r() > 0.5) {
    ctx.save();
    ctx.translate(hx + 20, hy - 22);
    ctx.rotate(0.2 + r() * 0.3);
    ctx.fillStyle = '#fafafa';
    ctx.fillRect(-4, -3, 8, 10);
    ctx.fillStyle = '#cbd5e1';
    for (let l = 0; l < 4; l++) ctx.fillRect(-3, -1.5 + l * 2, 6, 0.6);
    ctx.restore();
  }
  if (r() > 0.75) drawPlant(ctx, hx + 21, hy - 26, 5, s.code);
}

function drawLounge(ctx: CanvasRenderingContext2D, W: number, lang: 'es' | 'en') {
  // Central promenade runner
  ctx.fillStyle = 'rgba(30,27,24,0.55)';
  ctx.fillRect(30, 258, W - 60, 48);
  ctx.strokeStyle = 'rgba(255,255,255,0.05)';
  ctx.lineWidth = 1;
  ctx.strokeRect(34, 262, W - 68, 40);

  // Meeting table with chairs
  withShadow(ctx, 8, 3, 0.5, () => {
    const g = ctx.createLinearGradient(140, 266, 270, 298);
    g.addColorStop(0, '#3f3a34');
    g.addColorStop(1, '#26221e');
    ctx.fillStyle = g;
    ctx.beginPath();
    ctx.roundRect(140, 266, 130, 30, 14);
    ctx.fill();
  });
  ctx.fillStyle = 'rgba(255,255,255,0.08)';
  ctx.fillRect(150, 268, 110, 1);
  for (let i = 0; i < 4; i++) {
    for (const cy of [262, 300]) {
      ctx.fillStyle = '#374151';
      ctx.beginPath();
      ctx.roundRect(152 + i * 28, cy - 3, 14, 7, 3);
      ctx.fill();
    }
  }
  ctx.fillStyle = 'rgba(253,230,138,0.85)';
  ctx.font = '600 8.5px Inter, sans-serif';
  ctx.textAlign = 'center';
  ctx.fillText(lang === 'es' ? 'SALA DE REUNIÓN' : 'MEETING TABLE', 205, 284);

  // Coffee bar: counter, espresso machine, cups + sofa
  withShadow(ctx, 6, 2, 0.5, () => {
    ctx.fillStyle = '#d6d3d1';
    ctx.beginPath();
    ctx.roundRect(850, 266, 118, 30, 6);
    ctx.fill();
  });
  ctx.fillStyle = '#1c1917';
  ctx.beginPath();
  ctx.roundRect(858, 270, 22, 16, 3);
  ctx.fill();
  ctx.fillStyle = '#ef4444';
  ctx.fillRect(861, 273, 3, 2);
  for (let c = 0; c < 4; c++) {
    ctx.fillStyle = '#fafaf9';
    ctx.beginPath();
    ctx.arc(892 + c * 9, 281, 3, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = '#6b3f1d';
    ctx.beginPath();
    ctx.arc(892 + c * 9, 281, 1.8, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.fillStyle = '#44403c';
  ctx.font = '600 8.5px Inter, sans-serif';
  ctx.fillText(lang === 'es' ? 'CAFÉ' : 'COFFEE', 948, 293);
  // Sofa
  withShadow(ctx, 7, 3, 0.5, () => {
    ctx.fillStyle = '#334155';
    ctx.beginPath();
    ctx.roundRect(990, 262, 80, 38, 8);
    ctx.fill();
  });
  ctx.fillStyle = '#475569';
  for (let k = 0; k < 3; k++) {
    ctx.beginPath();
    ctx.roundRect(996 + k * 24, 272, 21, 22, 5);
    ctx.fill();
  }
  ctx.fillStyle = '#1e293b';
  ctx.fillRect(990, 262, 80, 7);
  drawPlant(ctx, 1082, 282, 12, 99);
  drawPlant(ctx, 120, 282, 12, 7);
  ctx.textAlign = 'left';
}

function drawPrinterShell(ctx: CanvasRenderingContext2D, p: PointLike & { id: string }, lang: 'es' | 'en') {
  withShadow(ctx, 6, 3, 0.55, () => {
    const g = ctx.createLinearGradient(p.x - 22, p.y - 16, p.x + 22, p.y + 14);
    g.addColorStop(0, '#f3f4f6');
    g.addColorStop(1, '#9ca3af');
    ctx.fillStyle = g;
    ctx.beginPath();
    ctx.roundRect(p.x - 22, p.y - 16, 44, 30, 4);
    ctx.fill();
  });
  ctx.fillStyle = '#4b5563';
  ctx.beginPath();
  ctx.roundRect(p.x - 17, p.y - 12, 34, 12, 2);
  ctx.fill();
  ctx.fillStyle = 'rgba(255,255,255,0.25)';
  ctx.fillRect(p.x - 16, p.y - 11, 32, 1);
  ctx.fillStyle = '#1f2937';
  ctx.fillRect(p.x - 13, p.y + 4, 26, 7);
  ctx.fillStyle = '#0ea5e9';
  ctx.fillRect(p.x + 6, p.y - 9, 7, 4);
  ctx.fillStyle = '#d1d5db';
  ctx.font = '600 8px Inter, sans-serif';
  ctx.textAlign = 'center';
  ctx.fillText(
    p.id === 'printer-north' ? (lang === 'es' ? 'IMPRESORA N.' : 'NORTH PRINTER') : lang === 'es' ? 'IMPRESORA S.' : 'SOUTH PRINTER',
    p.x,
    p.y + 25
  );
  ctx.textAlign = 'left';
}

function drawBin(ctx: CanvasRenderingContext2D, b: PointLike, lang: 'es' | 'en') {
  withShadow(ctx, 4, 2, 0.5, () => {
    const g = ctx.createRadialGradient(b.x - 3, b.y - 3, 1, b.x, b.y, 9);
    g.addColorStop(0, '#9ca3af');
    g.addColorStop(1, '#374151');
    ctx.fillStyle = g;
    ctx.beginPath();
    ctx.arc(b.x, b.y, 9, 0, Math.PI * 2);
    ctx.fill();
  });
  ctx.fillStyle = '#111827';
  ctx.beginPath();
  ctx.arc(b.x, b.y, 6.5, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = '#f3f4f6';
  ctx.beginPath();
  ctx.ellipse(b.x - 1, b.y, 2.6, 2, 0.6, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = 'rgba(203,213,225,0.8)';
  ctx.font = '8px Inter, sans-serif';
  ctx.textAlign = 'center';
  ctx.fillText(lang === 'es' ? 'Papelera' : 'Bin', b.x, b.y + 18);
  ctx.textAlign = 'left';
}

/** Builds the full static office at RES x resolution. */
export function buildOfficeBackground(
  W: number,
  H: number,
  zones: ZoneLike[],
  desks: DeskSlot[],
  printers: (PointLike & { id: string })[],
  bins: PointLike[],
  lang: 'es' | 'en',
  hour: number
): HTMLCanvasElement {
  const off = document.createElement('canvas');
  off.width = W * RES;
  off.height = H * RES;
  const ctx = off.getContext('2d')!;
  ctx.scale(RES, RES);
  const day = daylight(hour);
  drawWallsAndWindows(ctx, W, H, day);
  drawFloor(ctx, W, H);
  zones.forEach((z) => drawZone(ctx, z, lang));
  drawLounge(ctx, W, lang);
  desks.forEach((d) => drawDesk(ctx, d));
  printers.forEach((p) => drawPrinterShell(ctx, p, lang));
  bins.forEach((b) => drawBin(ctx, b, lang));
  drawLightPools(ctx, W, H, day);
  return off;
}

// ------------------------------------------------------------------------------------------------
// Per-frame layers
// ------------------------------------------------------------------------------------------------

/** Monitor screen pixels + a soft glow on the desk. */
export function drawMonitor(ctx: CanvasRenderingContext2D, x: number, y: number, on: boolean, busy: boolean, tick: number, code: number) {
  if (!on) {
    ctx.fillStyle = '#1f2937';
    ctx.fillRect(x - 12.5, y - 29, 25, 5.5);
    return;
  }
  const g = ctx.createLinearGradient(x - 12, y - 29, x + 12, y - 23);
  g.addColorStop(0, busy ? '#0e7490' : '#1d4ed8');
  g.addColorStop(1, busy ? '#155e75' : '#312e81');
  ctx.fillStyle = g;
  ctx.fillRect(x - 12.5, y - 29, 25, 5.5);
  // UI hints: a moving timeline / code lines
  ctx.fillStyle = 'rgba(255,255,255,0.75)';
  const w = 4 + ((tick + code) % 6) * 1.6;
  ctx.fillRect(x - 11, y - 28, w, 1);
  ctx.fillStyle = 'rgba(167,139,250,0.9)';
  ctx.fillRect(x - 11, y - 26, 8, 1);
  ctx.fillStyle = 'rgba(52,211,153,0.9)';
  ctx.fillRect(x - 1, y - 26, 6 + ((tick >> 1) + code) % 5, 1);
  // glow spilling on the desk
  ctx.save();
  ctx.globalCompositeOperation = 'lighter';
  const glow = ctx.createRadialGradient(x, y - 22, 1, x, y - 20, 16);
  glow.addColorStop(0, busy ? 'rgba(34,211,238,0.22)' : 'rgba(99,102,241,0.18)');
  glow.addColorStop(1, 'rgba(0,0,0,0)');
  ctx.fillStyle = glow;
  ctx.fillRect(x - 16, y - 36, 32, 30);
  ctx.restore();
}

const SKIN = ['#f6d2b5', '#eec19b', '#d9a176', '#b97a50', '#8a5634', '#6b4128'];
const HAIR = ['#1b1b1f', '#3b2418', '#6d4527', '#a0703f', '#c9a36b', '#4a4a50', '#7a2e1f'];

export interface PersonStyle {
  shirt: string;
  code: number;
  dept: string;
  enabled: boolean;
}

/**
 * A person seen from above at three-quarter angle. `facingAway` (sitting at the desk) shows
 * the back of the head; walking shows the face.
 */
export function drawPerson(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  st: PersonStyle,
  opts: { walking: boolean; facingAway: boolean; stride: number; typing: number }
) {
  const skin = SKIN[st.code % SKIN.length];
  const hair = HAIR[(st.code * 3) % HAIR.length];
  const shirt = st.enabled ? st.shirt : '#6b7280';

  // Soft contact shadow
  const sh = ctx.createRadialGradient(x, y + 11, 1, x, y + 11, 12);
  sh.addColorStop(0, 'rgba(0,0,0,0.45)');
  sh.addColorStop(1, 'rgba(0,0,0,0)');
  ctx.fillStyle = sh;
  ctx.fillRect(x - 12, y + 4, 24, 14);

  // Legs / shoes when walking
  if (opts.walking) {
    ctx.fillStyle = '#1f2937';
    ctx.beginPath();
    ctx.roundRect(x - 5, y + 6 + opts.stride * 0.5, 4, 7, 2);
    ctx.roundRect(x + 1, y + 6 - opts.stride * 0.5, 4, 7, 2);
    ctx.fill();
    ctx.fillStyle = '#0b0b0e';
    ctx.fillRect(x - 5, y + 12 + opts.stride * 0.5, 4, 2);
    ctx.fillRect(x + 1, y + 12 - opts.stride * 0.5, 4, 2);
  }

  // Shoulders / torso with volume
  const torso = ctx.createLinearGradient(x - 10, y - 6, x + 10, y + 10);
  torso.addColorStop(0, shade(shirt.startsWith('#') ? shirt : '#6b7280', 40));
  torso.addColorStop(1, shade(shirt.startsWith('#') ? shirt : '#6b7280', -40));
  ctx.fillStyle = torso;
  ctx.beginPath();
  ctx.roundRect(x - 10, y - 5, 20, 14, 7);
  ctx.fill();

  // Arms
  ctx.fillStyle = shade(shirt.startsWith('#') ? shirt : '#6b7280', -15);
  if (opts.facingAway) {
    // reaching to the keyboard
    ctx.beginPath();
    ctx.roundRect(x - 11, y - 9 + opts.typing, 4, 9, 2);
    ctx.roundRect(x + 7, y - 9 - opts.typing, 4, 9, 2);
    ctx.fill();
    ctx.fillStyle = skin;
    ctx.beginPath();
    ctx.arc(x - 9, y - 9 + opts.typing, 2, 0, Math.PI * 2);
    ctx.arc(x + 9, y - 9 - opts.typing, 2, 0, Math.PI * 2);
    ctx.fill();
  } else {
    const sw = opts.walking ? opts.stride * 0.6 : 0;
    ctx.beginPath();
    ctx.roundRect(x - 12, y - 3 - sw, 4, 10, 2);
    ctx.roundRect(x + 8, y - 3 + sw, 4, 10, 2);
    ctx.fill();
  }

  // Department detail
  if (st.dept === 'Executive' && !opts.facingAway) {
    ctx.fillStyle = '#f9fafb';
    ctx.beginPath();
    ctx.moveTo(x - 3, y - 5);
    ctx.lineTo(x + 3, y - 5);
    ctx.lineTo(x, y);
    ctx.fill();
    ctx.fillStyle = '#b91c1c';
    ctx.fillRect(x - 0.8, y - 2, 1.6, 6);
  }

  // Head with shading
  const head = ctx.createRadialGradient(x - 2, y - 13, 1, x, y - 10, 7.5);
  head.addColorStop(0, shade(skin, 18));
  head.addColorStop(1, shade(skin, -28));
  ctx.fillStyle = head;
  ctx.beginPath();
  ctx.arc(x, y - 10, 6.5, 0, Math.PI * 2);
  ctx.fill();

  // Hair: full cap from behind, fringe when facing us
  const hg = ctx.createLinearGradient(x - 6, y - 17, x + 6, y - 6);
  hg.addColorStop(0, shade(hair, 35));
  hg.addColorStop(1, shade(hair, -10));
  ctx.fillStyle = hg;
  ctx.beginPath();
  if (opts.facingAway) {
    ctx.arc(x, y - 10.5, 6.6, 0, Math.PI * 2);
  } else {
    ctx.arc(x, y - 11.5, 6.6, Math.PI * 1.02, Math.PI * 1.98);
    ctx.lineTo(x + 6, y - 10);
    ctx.quadraticCurveTo(x, y - 13, x - 6, y - 10);
  }
  ctx.fill();
  ctx.fillStyle = 'rgba(255,255,255,0.18)';
  ctx.beginPath();
  ctx.ellipse(x - 2, y - 14.5, 2.4, 1.2, -0.4, 0, Math.PI * 2);
  ctx.fill();

  if (!opts.facingAway) {
    ctx.fillStyle = '#111827';
    ctx.fillRect(x - 2.6, y - 9.5, 1.5, 1.7);
    ctx.fillRect(x + 1.1, y - 9.5, 1.5, 1.7);
    if (st.dept === 'Intelligence & Quality') {
      ctx.strokeStyle = 'rgba(229,231,235,0.85)';
      ctx.lineWidth = 0.7;
      ctx.strokeRect(x - 3.4, y - 10.3, 3, 2.6);
      ctx.strokeRect(x + 0.4, y - 10.3, 3, 2.6);
    }
  }
  if (st.dept === 'Audiovisual') {
    ctx.strokeStyle = '#e5e7eb';
    ctx.lineWidth = 1.4;
    ctx.beginPath();
    ctx.arc(x, y - 10.5, 7.3, Math.PI * 1.05, Math.PI * 1.95);
    ctx.stroke();
    ctx.fillStyle = '#111827';
    ctx.fillRect(x - 8, y - 12, 2.5, 4);
    ctx.fillRect(x + 5.5, y - 12, 2.5, 4);
  }
}

/** Day/night colour grade over the whole scene (one fill per frame). */
export function drawAmbientOverlay(ctx: CanvasRenderingContext2D, W: number, H: number, hour: number) {
  const day = daylight(hour);
  if (day >= 1) return;
  ctx.fillStyle = day > 0 ? `rgba(255,140,60,${0.06 * (1 - day)})` : 'rgba(10,20,60,0.22)';
  ctx.fillRect(0, 0, W, H);
}
