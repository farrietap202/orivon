// Isometric multi-floor office for Orivon.
//
// One framework-free module used by the desktop app (Windows/macOS, via React) and the Android
// app (WebView), so the office looks the same everywhere. It owns a <canvas> plus its own DOM
// panels (floor chips, live activity, knowledge graph) and only needs data pushed in with
// `setData(snapshot)` — the shape returned by GET /api/v1/office.
//
// Performance: each floor (walls, tiles, furniture) is painted once into an offscreen canvas at
// 2x and blitted every frame; per frame we only draw the sky (cached per size/hour), people,
// monitor glows and labels. The loop runs at 20 fps and stops when the view is hidden.

export type Lang = 'es' | 'en';

export interface OfficeAgent {
  id: string;
  code: number;
  name: string;
  department: string;
  responsibility: string;
  enabled: boolean;
  status: string;
}
export interface OfficeSnapshot {
  agents: OfficeAgent[];
  events: { topic: string; agent: string; at: string; summary: unknown }[];
  brain: { agent: string; task: string; provider: string; ok: boolean; at: string }[];
  knowledge: { rules: { id: string; area: string; text: string }[]; examples: { id: string; title: string; pillar: string; score: number | null }[] };
  projects: { id: string; title: string; status: string; created_at: string }[];
  publishing: { awaiting: number; queued: number; published: number };
  emergency: boolean;
  gpu: string;
  brand: string;
}

export interface OfficeOptions {
  lang?: Lang;
  compact?: boolean; // phone layout: panels collapse into toggles
  onSelectAgent?: (id: string | null) => void;
  onProp?: (id: string) => void;
  onDrawn?: (info: string) => void; // first frame painted with a real size
}

// ------------------------------------------------------------------------------------------------
// World definition
// ------------------------------------------------------------------------------------------------

const TW = 26; // tile width (px)
const TH = 13; // tile height (px)
const GW = 16; // floor grid width (tiles, x)
const GD = 12; // floor grid depth (tiles, y)
const WALL = 44; // wall height (px)
const SLAB = 7; // floor slab thickness (px)
const CACHE_SCALE = 2;

const DEPT_COLORS: Record<string, string> = {
  Executive: '#0ea5b7',
  'Strategy & Research': '#8b5cf6',
  Creative: '#ec4899',
  Audiovisual: '#f59e0b',
  Distribution: '#10b981',
  'Intelligence & Quality': '#3b82f6',
};

interface Box {
  x: number;
  y: number;
  w: number;
  d: number;
  h: number;
  z?: number;
  top: string;
  left: string;
  right: string;
}
interface Desk {
  x: number;
  y: number;
  dept: string;
}
interface Label {
  x: number;
  y: number;
  z: number;
  es: string;
  en: string;
  tone?: 'room' | 'tech';
}
interface Prop {
  id: string;
  x: number;
  y: number;
}
interface FloorDef {
  id: string;
  short: string;
  titleEs: string;
  titleEn: string;
  wood: [string, string];
  wallLeft: string;
  wallRight: string;
  carpets: { x: number; y: number; w: number; d: number; color: string }[];
  boxes: Box[];
  desks: Desk[];
  plants: { x: number; y: number; big?: boolean }[];
  labels: Label[];
  props: Prop[];
  coffee: { x: number; y: number };
  glass?: { x: number; y: number; w: number; d: number }[];
}

function deskGrid(dept: string, x0: number, y0: number, cols: number, rows: number, dx: number, dy: number, n: number): Desk[] {
  const out: Desk[] = [];
  for (let r = 0; r < rows && out.length < n; r++) for (let c = 0; c < cols && out.length < n; c++) out.push({ x: x0 + c * dx, y: y0 + r * dy, dept });
  return out;
}

const C = {
  table: { top: '#a16207', left: '#713f12', right: '#854d0e' },
  white: { top: '#f1f5f9', left: '#94a3b8', right: '#cbd5e1' },
  dark: { top: '#334155', left: '#0f172a', right: '#1e293b' },
  rack: { top: '#1f2937', left: '#030712', right: '#111827' },
  book: { top: '#7c2d12', left: '#431407', right: '#5b2410' },
  sofa: { top: '#475569', left: '#1e293b', right: '#334155' },
  green: { top: '#15803d', left: '#052e16', right: '#14532d' },
};
const box = (x: number, y: number, w: number, d: number, h: number, c: { top: string; left: string; right: string }, z = 0): Box => ({ x, y, w, d, h, z, ...c });

function buildFloors(): FloorDef[] {
  const p1: FloorDef = {
    id: 'p1',
    short: 'P1',
    titleEs: 'P1 · RECEPCIÓN Y DIRECCIÓN',
    titleEn: 'F1 · RECEPTION & EXECUTIVE',
    wood: ['#b7834c', '#a87541'],
    wallLeft: '#e8dcc8',
    wallRight: '#d6c7ad',
    carpets: [
      { x: 0.6, y: 0.6, w: 6, d: 3.4, color: '#334155' },
      { x: 0.6, y: 4.4, w: 7, d: 7, color: '#1e3a4a' },
      { x: 8.6, y: 4.4, w: 7, d: 7, color: '#143d30' },
    ],
    boxes: [
      box(2, 1.4, 3.2, 1.4, 6, C.table), // meeting table
      box(11, 0.4, 4.4, 1, 9, C.white), // coffee counter
      box(11.4, 0.5, 0.8, 0.6, 7, C.dark, 9), // espresso machine
      box(6.6, 9.8, 2.6, 1, 9, C.white), // reception desk
      box(7.6, 4.2, 1, 0.8, 8, C.white), // printer
      box(13.6, 9.6, 2, 1.3, 6, C.sofa), // waiting sofa
    ],
    desks: [...deskGrid('Executive', 1.2, 5, 2, 2, 3.2, 3.2, 4), ...deskGrid('Distribution', 9.2, 5, 2, 2, 3.2, 3.2, 4)],
    plants: [{ x: 0.6, y: 11.2, big: true }, { x: 15.3, y: 4.2 }, { x: 7.2, y: 0.7 }],
    labels: [
      { x: 3.5, y: 2, z: WALL - 6, es: 'SALA DE REUNIONES', en: 'MEETING ROOM', tone: 'room' },
      { x: 13, y: 0.8, z: WALL - 6, es: 'CAFÉ', en: 'COFFEE', tone: 'room' },
    ],
    props: [{ id: 'printer-north', x: 8.1, y: 4.6 }],
    coffee: { x: 12.5, y: 2.2 },
    glass: [{ x: 0.4, y: 0.4, w: 6.4, d: 3.8 }],
  };
  const p2: FloorDef = {
    id: 'p2',
    short: 'P2',
    titleEs: 'P2 · ESTUDIO AUDIOVISUAL Y GPU',
    titleEn: 'F2 · AV STUDIO & GPU',
    wood: ['#8b5a2b', '#7c4f25'],
    wallLeft: '#d9d4ea',
    wallRight: '#c5bfdc',
    carpets: [
      { x: 0.6, y: 2, w: 9.4, d: 9.6, color: '#3b2a1a' },
      { x: 10.2, y: 4, w: 5.4, d: 7.6, color: '#3a1d33' },
      { x: 0.6, y: 0.3, w: 4, d: 1.5, color: '#16a34a' },
    ],
    boxes: [
      box(0.7, 0.3, 3.8, 0.3, 30, C.green), // green screen
      box(5.2, 0.8, 0.5, 0.5, 14, C.dark), // camera tripod
      box(11.2, 0.4, 0.9, 1.4, 34, C.rack), // GPU racks
      box(12.4, 0.4, 0.9, 1.4, 34, C.rack),
      box(13.6, 0.4, 0.9, 1.4, 34, C.rack),
      box(14.8, 0.4, 0.9, 1.4, 34, C.rack),
      box(7.4, 0.5, 1, 0.8, 8, C.white), // printer
      box(13.4, 9.9, 2.2, 1.3, 6, C.sofa),
    ],
    desks: [...deskGrid('Audiovisual', 0.8, 2.6, 3, 3, 3, 2.9, 9), ...deskGrid('Creative', 10.4, 4.4, 2, 3, 2.7, 2.3, 6)],
    plants: [{ x: 15.4, y: 3.3, big: true }, { x: 9.6, y: 11.3 }],
    labels: [
      { x: 13.2, y: 1, z: WALL - 2, es: 'GPU', en: 'GPU', tone: 'tech' },
      { x: 2.5, y: 0.5, z: WALL - 6, es: 'CROMA', en: 'GREEN SCREEN', tone: 'room' },
    ],
    props: [{ id: 'printer-south', x: 7.9, y: 0.9 }],
    coffee: { x: 9.5, y: 3 },
    glass: [{ x: 10.9, y: 0.2, w: 5, d: 2.3 }],
  };
  const p3: FloorDef = {
    id: 'p3',
    short: 'P3',
    titleEs: 'P3 · ESTRATEGIA, INTELIGENCIA Y BIBLIOTECA',
    titleEn: 'F3 · STRATEGY, INTELLIGENCE & LIBRARY',
    wood: ['#c79a62', '#b98b55'],
    wallLeft: '#dfe7d8',
    wallRight: '#cdd8c4',
    carpets: [
      { x: 0.4, y: 0.6, w: 3.6, d: 10.8, color: '#3f2d20' },
      { x: 4.4, y: 0.6, w: 11, d: 5.6, color: '#2e2550' },
      { x: 4.4, y: 6.6, w: 11, d: 5, color: '#16314f' },
    ],
    boxes: [
      box(0.3, 0.8, 0.8, 2, 30, C.book), // library shelves along the left wall
      box(0.3, 3, 0.8, 2, 30, C.book),
      box(0.3, 5.2, 0.8, 2, 30, C.book),
      box(0.3, 7.4, 0.8, 2, 30, C.book),
      box(1.8, 9.6, 1.8, 1.2, 7, C.table), // reading table
      box(14.6, 0.5, 1, 0.8, 8, C.white), // printer
    ],
    desks: [...deskGrid('Strategy & Research', 4.8, 1.2, 3, 2, 3.4, 2.6, 6), ...deskGrid('Intelligence & Quality', 4.8, 7, 4, 2, 2.7, 2.4, 8)],
    plants: [{ x: 15.4, y: 11.3, big: true }, { x: 3.9, y: 0.6 }],
    labels: [{ x: 0.8, y: 5, z: WALL - 4, es: 'BIBLIOTECA DE CONOCIMIENTO', en: 'KNOWLEDGE LIBRARY', tone: 'room' }],
    props: [{ id: 'library', x: 2.6, y: 10 }],
    coffee: { x: 2.6, y: 8.6 },
  };
  return [p1, p2, p3];
}

// ------------------------------------------------------------------------------------------------
// Drawing helpers
// ------------------------------------------------------------------------------------------------

interface V2 {
  x: number;
  y: number;
}

function shade(hex: string, amt: number): string {
  const n = parseInt(hex.replace('#', ''), 16);
  const c = (v: number) => Math.max(0, Math.min(255, v + amt));
  return `rgb(${c((n >> 16) & 255)},${c((n >> 8) & 255)},${c(n & 255)})`;
}

function rng(seed: number) {
  let s = seed >>> 0 || 7;
  return () => {
    s ^= s << 13;
    s ^= s >>> 17;
    s ^= s << 5;
    return ((s >>> 0) % 10000) / 10000;
  };
}

function poly(ctx: CanvasRenderingContext2D, pts: V2[], fill: string, stroke?: string) {
  ctx.beginPath();
  ctx.moveTo(pts[0].x, pts[0].y);
  for (let i = 1; i < pts.length; i++) ctx.lineTo(pts[i].x, pts[i].y);
  ctx.closePath();
  ctx.fillStyle = fill;
  ctx.fill();
  if (stroke) {
    ctx.strokeStyle = stroke;
    ctx.lineWidth = 1;
    ctx.stroke();
  }
}

/** Floor-local iso projection (origin = back corner of the floor, z up). */
function iso(x: number, y: number, z = 0): V2 {
  return { x: (x - y) * (TW / 2), y: (x + y) * (TH / 2) - z };
}

function drawBox(ctx: CanvasRenderingContext2D, b: Box) {
  const z0 = b.z ?? 0;
  const z1 = z0 + b.h;
  const p = (x: number, y: number, z: number) => iso(x, y, z);
  // right face (x = x+w side)
  poly(ctx, [p(b.x + b.w, b.y, z0), p(b.x + b.w, b.y + b.d, z0), p(b.x + b.w, b.y + b.d, z1), p(b.x + b.w, b.y, z1)], b.right);
  // left face (y = y+d side)
  poly(ctx, [p(b.x, b.y + b.d, z0), p(b.x + b.w, b.y + b.d, z0), p(b.x + b.w, b.y + b.d, z1), p(b.x, b.y + b.d, z1)], b.left);
  // top
  poly(ctx, [p(b.x, b.y, z1), p(b.x + b.w, b.y, z1), p(b.x + b.w, b.y + b.d, z1), p(b.x, b.y + b.d, z1)], b.top);
  // crisp edge highlight
  ctx.strokeStyle = 'rgba(255,255,255,0.18)';
  ctx.lineWidth = 0.6;
  ctx.beginPath();
  const a = p(b.x, b.y + b.d, z1);
  const m = p(b.x + b.w, b.y + b.d, z1);
  const e = p(b.x + b.w, b.y, z1);
  ctx.moveTo(a.x, a.y);
  ctx.lineTo(m.x, m.y);
  ctx.lineTo(e.x, e.y);
  ctx.stroke();
}

function drawPlant(ctx: CanvasRenderingContext2D, x: number, y: number, big: boolean, seed: number) {
  const s = big ? 1.4 : 1;
  drawBox(ctx, box(x - 0.25 * s, y - 0.25 * s, 0.5 * s, 0.5 * s, 6 * s, { top: '#57534e', left: '#292524', right: '#44403c' }));
  const c = iso(x, y, 6 * s);
  const r = rng(seed);
  const greens = ['#14532d', '#166534', '#15803d', '#22c55e'];
  for (let i = 0; i < (big ? 12 : 8); i++) {
    ctx.fillStyle = greens[Math.floor(r() * greens.length)];
    const ang = r() * Math.PI * 2;
    const rad = r() * 5 * s;
    ctx.beginPath();
    ctx.ellipse(c.x + Math.cos(ang) * rad, c.y - 4 * s - r() * 8 * s, 3.2 * s, 2.4 * s, ang, 0, Math.PI * 2);
    ctx.fill();
  }
}

function drawDesk(ctx: CanvasRenderingContext2D, d: Desk) {
  // chair behind the person (drawn before them), desk with monitor and keyboard
  drawBox(ctx, box(d.x + 0.55, d.y + 1.25, 0.8, 0.7, 4, C.dark));
  drawBox(ctx, box(d.x, d.y, 1.9, 1, 7, { top: '#e7e5e4', left: '#78716c', right: '#a8a29e' }));
  drawBox(ctx, box(d.x + 0.45, d.y + 0.1, 1, 0.18, 8, { top: '#0f172a', left: '#020617', right: '#111827' }, 7));
  const k = iso(d.x + 0.95, d.y + 0.65, 7.2);
  ctx.fillStyle = '#334155';
  ctx.fillRect(Math.round(k.x - 4), Math.round(k.y - 1), 8, 2);
}

function drawPerson(ctx: CanvasRenderingContext2D, p: V2, color: string, code: number, seated: boolean, walkPhase: number, highlight: boolean) {
  const skin = ['#f2c9a5', '#e0ac7e', '#c68b59', '#8d5a36', '#6b3f22'][code % 5];
  const hair = ['#1f1610', '#4a2e1a', '#8b5a2b', '#d6b07a', '#2b2b30', '#7a2e1f'][(code * 3) % 6];
  const x = Math.round(p.x);
  const y = Math.round(p.y);
  ctx.fillStyle = 'rgba(0,0,0,0.28)';
  ctx.beginPath();
  ctx.ellipse(x, y, 5, 2.2, 0, 0, Math.PI * 2);
  ctx.fill();
  if (highlight) {
    ctx.strokeStyle = '#facc15';
    ctx.lineWidth = 1.2;
    ctx.beginPath();
    ctx.ellipse(x, y, 7.5, 3.4, 0, 0, Math.PI * 2);
    ctx.stroke();
  }
  const lift = seated ? 3 : 0;
  if (!seated) {
    const a = Math.round(Math.sin(walkPhase) * 1.5);
    ctx.fillStyle = '#1f2937';
    ctx.fillRect(x - 3, y - 5 + a, 2, 5 - a);
    ctx.fillRect(x + 1, y - 5 - a, 2, 5 + a);
  }
  ctx.fillStyle = color;
  ctx.fillRect(x - 4, y - 12 + lift, 8, 7);
  ctx.fillStyle = shade(color, -40);
  ctx.fillRect(x - 4, y - 6 + lift, 8, 1);
  ctx.fillStyle = skin;
  ctx.fillRect(x - 3, y - 17 + lift, 6, 5);
  ctx.fillStyle = hair;
  ctx.fillRect(x - 3, y - 18 + lift, 6, 2);
  ctx.fillRect(x - 3, y - 17 + lift, 1, 2);
}

// ------------------------------------------------------------------------------------------------
// Engine
// ------------------------------------------------------------------------------------------------

interface SimAgent {
  a: OfficeAgent;
  floor: number;
  home: V2; // tile coords where the person sits
  pos: V2;
  target: V2 | null;
  state: 'desk' | 'walk' | 'visit' | 'return';
  timer: number;
  bubble: string;
  bubbleT: number;
  phase: number;
  lastActive: number; // ms timestamp of last real brain call
  lastTask: string;
}

const LINES_ES = ['¿Revisamos el gancho?', 'Render listo ✔', 'Subamos la retención', 'Dato verificado', 'Tendencia nueva 📈', 'Miniatura lista', '¿Música más baja?', 'Aprobado ✔', 'Ajusto subtítulos', 'Café ☕'];
const LINES_EN = ['Check the hook?', 'Render done ✔', 'Boost retention', 'Fact checked', 'New trend 📈', 'Thumbnail ready', 'Lower the music?', 'Approved ✔', 'Fixing captions', 'Coffee ☕'];

const FLOOR_FOR_DEPT: Record<string, number> = {
  Executive: 0,
  Distribution: 0,
  Audiovisual: 1,
  Creative: 1,
  'Strategy & Research': 2,
  'Intelligence & Quality': 2,
};

export class IsoOffice {
  private root: HTMLElement;
  private canvas: HTMLCanvasElement;
  private ctx: CanvasRenderingContext2D;
  private floors = buildFloors();
  private floorCache: (HTMLCanvasElement | null)[] = [];
  private floorOrigin: V2[] = [];
  private sky: { key: string; canvas: HTMLCanvasElement } | null = null;
  private sim: SimAgent[] = [];
  private snap: OfficeSnapshot | null = null;
  private lang: Lang;
  private opts: OfficeOptions;
  private raf = 0;
  private running = false;
  private lastFrame = 0;
  private tick = 0;
  private cam = { x: 0, y: 0, z: 1 };
  private camTarget = { x: 0, y: 0, z: 1 };
  private focus: 'all' | number = 'all';
  private selected: string | null = null;
  private hovered: string | null = null;
  private screenPos = new Map<string, V2>();
  private propPos: { id: string; p: V2 }[] = [];
  private drag: { x: number; y: number; cx: number; cy: number; moved: boolean } | null = null;
  private pinch: { d: number; z: number } | null = null;
  private pointers = new Map<number, V2>();
  private ui: { chips: HTMLElement; activity: HTMLElement; graph: HTMLCanvasElement; graphPanel: HTMLElement; graphInfo: HTMLElement; activityToggle?: HTMLElement; graphToggle?: HTMLElement };
  private graphNodes: { x: number; y: number; vx: number; vy: number; r: number; color: string; label: string; kind: string }[] = [];
  private graphEdges: [number, number][] = [];
  private ro: ResizeObserver;
  private reported = false;

  constructor(root: HTMLElement, opts: OfficeOptions = {}) {
    this.root = root;
    this.opts = opts;
    this.lang = opts.lang ?? 'es';
    root.classList.add('iso-office');
    if (getComputedStyle(root).position === 'static') root.style.position = 'relative';
    root.style.overflow = 'hidden';
    root.style.touchAction = 'none';
    root.innerHTML = '';
    injectStyles();
    this.canvas = document.createElement('canvas');
    this.canvas.className = 'iso-canvas';
    root.appendChild(this.canvas);
    this.ctx = this.canvas.getContext('2d')!;
    this.ui = this.buildUi();
    this.layoutFloors();
    this.bindInput();
    this.ro = new ResizeObserver(() => this.resize());
    this.ro.observe(root);
    this.resize();
  }

  // ---- public API ------------------------------------------------------------------------------

  setData(s: OfficeSnapshot) {
    const first = !this.snap;
    this.snap = s;
    this.syncAgents();
    this.renderActivity();
    this.buildGraph();
    if (first) this.fitCamera(true);
  }

  setLang(l: Lang) {
    if (l === this.lang) return;
    this.lang = l;
    this.floorCache = [];
    this.renderChips();
    this.renderActivity();
  }

  select(id: string | null) {
    this.selected = id;
    if (id) {
      const s = this.sim.find((x) => x.a.id === id);
      if (s && this.focus !== 'all' && this.focus !== s.floor) this.setFocus(s.floor);
    }
  }

  setFocus(f: 'all' | number) {
    this.focus = f;
    this.renderChips();
    this.fitCamera(false);
  }

  start() {
    if (this.running) return;
    this.running = true;
    const loop = (t: number) => {
      if (!this.running) return;
      this.raf = requestAnimationFrame(loop);
      if (document.hidden || t - this.lastFrame < 50) return; // 20 fps
      const dt = Math.min(0.2, (t - this.lastFrame) / 1000);
      this.lastFrame = t;
      this.step(dt);
      this.draw();
      if (!this.reported && this.canvas.clientHeight > 40) {
        this.reported = true;
        this.opts.onDrawn?.(`${this.canvas.clientWidth}x${this.canvas.clientHeight}`);
      }
    };
    this.raf = requestAnimationFrame(loop);
  }

  stop() {
    this.running = false;
    cancelAnimationFrame(this.raf);
  }

  destroy() {
    this.stop();
    this.ro.disconnect();
    this.root.innerHTML = '';
  }

  // ---- layout & camera -------------------------------------------------------------------------

  private t(es: string, en: string) {
    return this.lang === 'es' ? es : en;
  }

  private layoutFloors() {
    // Floors stacked upward and staggered to the left, like a cutaway tower; island to the right.
    this.floorOrigin = this.floors.map((_, i) => ({ x: 360 - i * 78, y: 330 - i * (WALL + 64) }));
  }

  private worldBounds(f: 'all' | number) {
    if (f === 'all') return { x0: 30, y0: -30, x1: 770, y1: 330 + (GW + GD) * (TH / 2) + 30 };
    const o = this.floorOrigin[f];
    return { x0: o.x - GD * (TW / 2) - 20, y0: o.y - WALL - 30, x1: o.x + GW * (TW / 2) + 20, y1: o.y + (GW + GD) * (TH / 2) + 20 };
  }

  private fitCamera(instant: boolean) {
    const b = this.worldBounds(this.focus);
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const compact = this.root.classList.contains('iso-compact');
    // keep the building clear of the knowledge panel on the right (wide layouts)
    const reserved = compact ? 0 : (this.ui?.graphPanel.getBoundingClientRect().width || 0) * dpr + 20 * dpr;
    // and above the live-activity panel when the whole tower is shown
    const reservedB = compact || this.focus !== 'all' ? 0 : (this.ui?.activity.getBoundingClientRect().height || 0) * dpr * 0.55;
    const w = this.canvas.width - reserved;
    const h = this.canvas.height - reservedB;
    const z = Math.min(w / (b.x1 - b.x0), h / (b.y1 - b.y0)) * (this.focus === 'all' ? 0.98 : 0.92);
    // centre of the free area, expressed as a camera centre for the whole canvas
    const cx = (b.x0 + b.x1) / 2 + reserved / 2 / z;
    this.camTarget = { x: cx, y: (b.y0 + b.y1) / 2 + reservedB / 2 / z, z };
    if (instant) this.cam = { ...this.camTarget };
  }

  refit() {
    this.resize();
  }

  private resize() {
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const box = this.root.getBoundingClientRect();
    // a host that has not measured the page yet reports 0: use the window instead of a blank canvas
    const r = { width: box.width > 40 ? box.width : window.innerWidth, height: box.height > 40 ? box.height : window.innerHeight };
    this.canvas.width = Math.max(320, Math.round(r.width * dpr));
    this.canvas.height = Math.max(240, Math.round(r.height * dpr));
    this.canvas.style.width = r.width + 'px';
    this.canvas.style.height = r.height + 'px';
    this.root.classList.toggle('iso-compact', r.width < 760 || !!this.opts.compact);
    this.sky = null;
    this.fitCamera(true);
    this.draw();
  }

  private toScreen(w: V2): V2 {
    return { x: (w.x - this.cam.x) * this.cam.z + this.canvas.width / 2, y: (w.y - this.cam.y) * this.cam.z + this.canvas.height / 2 };
  }

  private toWorld(s: V2): V2 {
    return { x: (s.x - this.canvas.width / 2) / this.cam.z + this.cam.x, y: (s.y - this.canvas.height / 2) / this.cam.z + this.cam.y };
  }

  // ---- agents ----------------------------------------------------------------------------------

  private syncAgents() {
    if (!this.snap) return;
    const prev = new Map(this.sim.map((s) => [s.a.id, s]));
    const byFloorDept = new Map<string, Desk[]>();
    this.floors.forEach((f, fi) =>
      f.desks.forEach((d) => {
        const k = `${fi}|${d.dept}`;
        byFloorDept.set(k, [...(byFloorDept.get(k) || []), d]);
      })
    );
    const used = new Map<string, number>();
    const agents = [...this.snap.agents].sort((a, b) => a.code - b.code);
    this.sim = agents.map((a) => {
      const floor = FLOOR_FOR_DEPT[a.department] ?? 0;
      const key = `${floor}|${a.department}`;
      const list = byFloorDept.get(key) || this.floors[floor].desks;
      const idx = used.get(key) || 0;
      used.set(key, idx + 1);
      const d = list[idx % list.length];
      const home = { x: d.x + 0.95, y: d.y + 1.6 };
      const old = prev.get(a.id);
      if (old) {
        old.a = a;
        old.home = home;
        old.floor = floor;
        return old;
      }
      return { a, floor, home, pos: { ...home }, target: null, state: 'desk', timer: 2 + (a.code % 9), bubble: '', bubbleT: 0, phase: a.code, lastActive: 0, lastTask: '' };
    });
    const now = Date.now();
    for (const c of this.snap.brain || []) {
      const s = this.sim.find((x) => x.a.id === c.agent);
      const t = Date.parse(c.at);
      if (s && !isNaN(t) && t > s.lastActive) {
        s.lastActive = t;
        s.lastTask = `${c.task} · ${c.provider}${c.ok ? '' : ' ✖'}`;
        if (now - t < 120000) {
          s.bubble = this.t('Pensando…', 'Thinking…');
          s.bubbleT = 4;
        }
      }
    }
  }

  private step(dt: number) {
    this.tick++;
    // camera easing
    const k = Math.min(1, dt * 6);
    this.cam.x += (this.camTarget.x - this.cam.x) * k;
    this.cam.y += (this.camTarget.y - this.cam.y) * k;
    this.cam.z += (this.camTarget.z - this.cam.z) * k;
    const emergency = !!this.snap?.emergency;
    const lines = this.lang === 'es' ? LINES_ES : LINES_EN;
    for (const s of this.sim) {
      s.bubbleT = Math.max(0, s.bubbleT - dt);
      if (!s.a.enabled || emergency) {
        s.state = 'desk';
        s.pos.x += (s.home.x - s.pos.x) * 0.2;
        s.pos.y += (s.home.y - s.pos.y) * 0.2;
        continue;
      }
      s.timer -= dt;
      if (s.state === 'desk' && s.timer <= 0) {
        const busy = Date.now() - s.lastActive < 120000;
        if (!busy && Math.random() < 0.18) {
          const mates = this.sim.filter((o) => o !== s && o.floor === s.floor && o.state === 'desk' && o.a.enabled);
          const f = this.floors[s.floor];
          if (mates.length && Math.random() < 0.6) {
            const m = mates[Math.floor(Math.random() * mates.length)];
            s.target = { x: m.home.x + 0.8, y: m.home.y + 0.4 };
          } else {
            s.target = { x: f.coffee.x + Math.random(), y: f.coffee.y + Math.random() * 0.6 };
          }
          s.state = 'walk';
        }
        s.timer = 3 + Math.random() * 6;
      } else if (s.state === 'walk' || s.state === 'return') {
        const tgt = s.state === 'walk' ? s.target! : s.home;
        const dx = tgt.x - s.pos.x;
        const dy = tgt.y - s.pos.y;
        const dist = Math.hypot(dx, dy);
        const sp = 2.6 * dt;
        if (dist < sp) {
          s.pos = { ...tgt };
          if (s.state === 'walk') {
            s.state = 'visit';
            s.timer = 3 + Math.random() * 3;
            s.bubble = lines[Math.floor(Math.random() * lines.length)];
            s.bubbleT = 3;
          } else {
            s.state = 'desk';
            s.timer = 4 + Math.random() * 6;
          }
        } else {
          s.pos.x += (dx / dist) * sp;
          s.pos.y += (dy / dist) * sp;
          s.phase += dt * 12;
        }
      } else if (s.state === 'visit' && s.timer <= 0) {
        s.state = 'return';
      }
    }
  }

  // ---- rendering -------------------------------------------------------------------------------

  private hour() {
    // ?officeHour=22 previews night/day without waiting for the clock
    const forced = Number(new URLSearchParams(location.search).get('officeHour'));
    return Number.isFinite(forced) && forced > 0 ? forced % 24 : new Date().getHours();
  }

  private night() {
    const h = this.hour();
    return h < 6 || h >= 18;
  }

  private drawSky() {
    const w = this.canvas.width;
    const h = this.canvas.height;
    const key = `${w}x${h}|${this.night()}`;
    if (!this.sky || this.sky.key !== key) {
      const c = document.createElement('canvas');
      c.width = w;
      c.height = h;
      const g = c.getContext('2d')!;
      const n = this.night();
      const grad = g.createLinearGradient(0, 0, 0, h);
      grad.addColorStop(0, n ? '#0b1026' : '#5fa8e8');
      grad.addColorStop(0.62, n ? '#1b2448' : '#bfe0f7');
      grad.addColorStop(0.63, n ? '#0d1d38' : '#2b7bbf');
      grad.addColorStop(1, n ? '#08142a' : '#1d5c95');
      g.fillStyle = grad;
      g.fillRect(0, 0, w, h);
      const r = rng(42);
      if (n) {
        for (let i = 0; i < (w * h) / 5000; i++) {
          g.fillStyle = `rgba(255,255,255,${0.3 + r() * 0.7})`;
          g.fillRect(r() * w, r() * h * 0.6, r() > 0.9 ? 2 : 1, r() > 0.9 ? 2 : 1);
        }
        // a small constellation
        const pts = [0.08, 0.12, 0.13, 0.08, 0.19, 0.14, 0.24, 0.09, 0.3, 0.16].map((v, i) => (i % 2 ? v * h : v * w));
        g.strokeStyle = 'rgba(180,200,255,0.35)';
        g.beginPath();
        for (let i = 0; i < pts.length; i += 2) (i ? g.lineTo : g.moveTo).call(g, pts[i], pts[i + 1]);
        g.stroke();
        for (let i = 0; i < pts.length; i += 2) {
          g.fillStyle = '#fff';
          g.fillRect(pts[i] - 1, pts[i + 1] - 1, 3, 3);
        }
      } else {
        g.fillStyle = 'rgba(255,255,255,0.75)';
        for (let i = 0; i < 6; i++) {
          const cx = r() * w;
          const cy = r() * h * 0.35;
          for (let j = 0; j < 4; j++) {
            g.beginPath();
            g.ellipse(cx + j * 22, cy + (j % 2) * 4, 26, 10, 0, 0, Math.PI * 2);
            g.fill();
          }
        }
      }
      // distant mountains on the horizon
      g.fillStyle = n ? '#141b33' : '#6b8fb0';
      g.beginPath();
      g.moveTo(0, h * 0.63);
      for (let x = 0; x <= w; x += w / 12) g.lineTo(x, h * 0.63 - (20 + r() * 50) * (w / 1400));
      g.lineTo(w, h * 0.63);
      g.fill();
      // sea glints
      g.fillStyle = n ? 'rgba(255,230,170,0.08)' : 'rgba(255,255,255,0.12)';
      for (let i = 0; i < 60; i++) g.fillRect(r() * w, h * 0.65 + r() * h * 0.35, 6 + r() * 14, 1);
      this.sky = { key, canvas: c };
    }
    this.ctx.drawImage(this.sky.canvas, 0, 0);
  }

  private buildFloorCache(fi: number): HTMLCanvasElement {
    const f = this.floors[fi];
    const ox = GD * (TW / 2) + 10;
    const oy = WALL + 30;
    const w = (GW + GD) * (TW / 2) + 20;
    const h = (GW + GD) * (TH / 2) + WALL + 30 + SLAB + 30;
    const c = document.createElement('canvas');
    c.width = w * CACHE_SCALE;
    c.height = h * CACHE_SCALE;
    const g = c.getContext('2d')!;
    g.scale(CACHE_SCALE, CACHE_SCALE);
    g.translate(ox, oy);
    const night = this.night();
    const P = (x: number, y: number, z = 0) => iso(x, y, z);

    // slab sides
    poly(g, [P(0, GD), P(GW, GD), { x: P(GW, GD).x, y: P(GW, GD).y + SLAB }, { x: P(0, GD).x, y: P(0, GD).y + SLAB }], '#3f3f46');
    poly(g, [P(GW, 0), P(GW, GD), { x: P(GW, GD).x, y: P(GW, GD).y + SLAB }, { x: P(GW, 0).x, y: P(GW, 0).y + SLAB }], '#52525b');
    // wooden floor tiles
    for (let x = 0; x < GW; x++)
      for (let y = 0; y < GD; y++) poly(g, [P(x, y), P(x + 1, y), P(x + 1, y + 1), P(x, y + 1)], (x + y) % 2 ? f.wood[0] : f.wood[1]);
    g.strokeStyle = 'rgba(0,0,0,0.08)';
    g.lineWidth = 0.5;
    for (let x = 0; x <= GW; x++) {
      const a = P(x, 0);
      const b = P(x, GD);
      g.beginPath();
      g.moveTo(a.x, a.y);
      g.lineTo(b.x, b.y);
      g.stroke();
    }
    // carpets
    for (const cp of f.carpets) {
      poly(g, [P(cp.x, cp.y), P(cp.x + cp.w, cp.y), P(cp.x + cp.w, cp.y + cp.d), P(cp.x, cp.y + cp.d)], cp.color);
      poly(g, [P(cp.x + 0.15, cp.y + 0.15), P(cp.x + cp.w - 0.15, cp.y + 0.15), P(cp.x + cp.w - 0.15, cp.y + cp.d - 0.15), P(cp.x + 0.15, cp.y + cp.d - 0.15)], 'rgba(255,255,255,0.04)');
    }
    // back walls with windows
    poly(g, [P(0, 0), P(0, GD), P(0, GD, WALL), P(0, 0, WALL)], f.wallLeft);
    poly(g, [P(0, 0), P(GW, 0), P(GW, 0, WALL), P(0, 0, WALL)], f.wallRight);
    const win = night ? '#ffd27a' : '#8fd3ff';
    for (let y = 1; y < GD - 1; y += 2.5) poly(g, [P(0, y, 14), P(0, y + 1.6, 14), P(0, y + 1.6, 36), P(0, y, 36)], win, 'rgba(0,0,0,0.25)');
    for (let x = 1; x < GW - 1; x += 2.5) poly(g, [P(x, 0, 14), P(x + 1.6, 0, 14), P(x + 1.6, 0, 36), P(x, 0, 36)], win, 'rgba(0,0,0,0.25)');
    // baseboards and top trims
    g.strokeStyle = 'rgba(0,0,0,0.35)';
    g.lineWidth = 1;
    g.beginPath();
    let a = P(0, GD);
    let b = P(0, 0);
    let e = P(GW, 0);
    g.moveTo(a.x, a.y);
    g.lineTo(b.x, b.y);
    g.lineTo(e.x, e.y);
    g.stroke();
    g.strokeStyle = 'rgba(255,255,255,0.6)';
    a = P(0, GD, WALL);
    b = P(0, 0, WALL);
    e = P(GW, 0, WALL);
    g.beginPath();
    g.moveTo(a.x, a.y);
    g.lineTo(b.x, b.y);
    g.lineTo(e.x, e.y);
    g.stroke();
    // glass rooms
    for (const gl of f.glass || []) {
      g.fillStyle = 'rgba(160,220,255,0.12)';
      const q = [P(gl.x, gl.y + gl.d), P(gl.x + gl.w, gl.y + gl.d), P(gl.x + gl.w, gl.y + gl.d, 30), P(gl.x, gl.y + gl.d, 30)];
      poly(g, q, 'rgba(160,220,255,0.14)', 'rgba(200,240,255,0.5)');
      const q2 = [P(gl.x + gl.w, gl.y), P(gl.x + gl.w, gl.y + gl.d), P(gl.x + gl.w, gl.y + gl.d, 30), P(gl.x + gl.w, gl.y, 30)];
      poly(g, q2, 'rgba(160,220,255,0.10)', 'rgba(200,240,255,0.5)');
    }
    // furniture, plants and desks in depth order
    type Item = { d: number; draw: () => void };
    const items: Item[] = [];
    f.boxes.forEach((bx) => items.push({ d: bx.x + bx.w / 2 + bx.y + bx.d / 2, draw: () => drawBox(g, bx) }));
    f.desks.forEach((dk) => items.push({ d: dk.x + dk.y + 1, draw: () => drawDesk(g, dk) }));
    f.plants.forEach((p, i) => items.push({ d: p.x + p.y, draw: () => drawPlant(g, p.x, p.y, !!p.big, i * 31 + fi * 7) }));
    items.sort((p, q) => p.d - q.d).forEach((it) => it.draw());
    return c;
  }

  private floorScreen(fi: number) {
    const o = this.floorOrigin[fi];
    const ox = GD * (TW / 2) + 10;
    const oy = WALL + 30;
    return { x: o.x - ox, y: o.y - oy };
  }

  private drawIsland(ctx: CanvasRenderingContext2D) {
    // floating island with a palm and screens: the publishing hub, linked to P1 by a light bridge
    const cx = 690;
    const cy = 390;
    const g = ctx;
    g.fillStyle = '#6b4423';
    g.beginPath();
    g.moveTo(cx - 70, cy);
    g.quadraticCurveTo(cx, cy + 90, cx + 70, cy);
    g.fill();
    g.fillStyle = '#4ade80';
    g.beginPath();
    g.ellipse(cx, cy, 72, 22, 0, 0, Math.PI * 2);
    g.fill();
    g.fillStyle = '#e9d8a6';
    g.beginPath();
    g.ellipse(cx, cy - 2, 60, 17, 0, 0, Math.PI * 2);
    g.fill();
    // palm
    g.strokeStyle = '#7c4a1d';
    g.lineWidth = 4;
    g.beginPath();
    g.moveTo(cx - 34, cy - 2);
    g.quadraticCurveTo(cx - 44, cy - 40, cx - 30, cy - 70);
    g.stroke();
    g.fillStyle = '#16a34a';
    for (let i = 0; i < 6; i++) {
      g.save();
      g.translate(cx - 30, cy - 70);
      g.rotate(-Math.PI / 2 + (i - 2.5) * 0.55);
      g.beginPath();
      g.ellipse(14, 0, 16, 4, 0, 0, Math.PI * 2);
      g.fill();
      g.restore();
    }
    // screens (generic platform cards, no third-party logos)
    const screens = [
      { x: cx - 6, c: '#ef4444' },
      { x: cx + 18, c: '#e11d48' },
      { x: cx + 42, c: '#a855f7' },
    ];
    for (const s of screens) {
      g.fillStyle = '#111827';
      g.fillRect(s.x - 10, cy - 34, 20, 26);
      g.fillStyle = s.c;
      g.fillRect(s.x - 8, cy - 32, 16, 18);
      g.fillStyle = '#fff';
      g.beginPath();
      g.moveTo(s.x - 3, cy - 27);
      g.lineTo(s.x + 4, cy - 23);
      g.lineTo(s.x - 3, cy - 19);
      g.fill();
      g.fillStyle = '#374151';
      g.fillRect(s.x - 1, cy - 8, 2, 6);
    }
    // ring light
    g.strokeStyle = this.tick % 40 < 20 ? '#fde68a' : '#fef3c7';
    g.lineWidth = 3;
    g.beginPath();
    g.arc(cx + 58, cy - 36, 9, 0, Math.PI * 2);
    g.stroke();
    // light bridge to P1
    const p1 = this.floorOrigin[0];
    const a = { x: p1.x + GW * (TW / 2), y: p1.y + GW * (TH / 2) - 4 };
    const grad = g.createLinearGradient(a.x, a.y, cx - 60, cy);
    grad.addColorStop(0, 'rgba(56,189,248,0.0)');
    grad.addColorStop(1, 'rgba(56,189,248,0.55)');
    g.strokeStyle = grad;
    g.lineWidth = 2;
    g.setLineDash([4, 4]);
    g.lineDashOffset = -this.tick * 0.6;
    g.beginPath();
    g.moveTo(a.x, a.y);
    g.quadraticCurveTo((a.x + cx) / 2, a.y + 30, cx - 60, cy);
    g.stroke();
    g.setLineDash([]);
  }

  private drawRoof(ctx: CanvasRenderingContext2D) {
    // rooftop deck on P3 with pergola and a transmission mast
    const o = this.floorOrigin[2];
    const P = (x: number, y: number, z: number) => {
      const v = iso(x, y, z);
      return { x: v.x + o.x, y: v.y + o.y };
    };
    const zr = WALL + 2;
    poly(ctx, [P(0, 0, zr), P(GW, 0, zr), P(GW, GD, zr), P(0, GD, zr)], 'rgba(120,113,108,0.55)');
    ctx.strokeStyle = '#78716c';
    ctx.lineWidth = 2;
    for (const [x, y] of [
      [3, 3],
      [8, 3],
      [3, 7],
      [8, 7],
    ]) {
      const a = P(x, y, zr);
      const b = P(x, y, zr + 22);
      ctx.beginPath();
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);
      ctx.stroke();
    }
    ctx.strokeStyle = '#a8a29e';
    for (let x = 3; x <= 8; x += 1) {
      const a = P(x, 3, zr + 22);
      const b = P(x, 7, zr + 22);
      ctx.beginPath();
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);
      ctx.stroke();
    }
    // mast with blinking light
    const m0 = P(13, 2, zr);
    const m1 = P(13, 2, zr + 70);
    ctx.strokeStyle = '#94a3b8';
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(m0.x, m0.y);
    ctx.lineTo(m1.x, m1.y);
    ctx.stroke();
    for (let i = 1; i < 6; i++) {
      const y = m0.y + (m1.y - m0.y) * (i / 6);
      ctx.beginPath();
      ctx.moveTo(m0.x - 5 + i * 0.6, y);
      ctx.lineTo(m0.x + 5 - i * 0.6, y);
      ctx.stroke();
    }
    ctx.fillStyle = this.tick % 20 < 10 ? '#ef4444' : '#7f1d1d';
    ctx.beginPath();
    ctx.arc(m1.x, m1.y, 2.5, 0, Math.PI * 2);
    ctx.fill();
  }

  private draw() {
    const ctx = this.ctx;
    const W = this.canvas.width;
    const H = this.canvas.height;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.imageSmoothingEnabled = false;
    this.drawSky();
    ctx.setTransform(this.cam.z, 0, 0, this.cam.z, W / 2 - this.cam.x * this.cam.z, H / 2 - this.cam.y * this.cam.z);

    this.drawIsland(ctx);
    this.screenPos.clear();
    this.propPos = [];
    const emergency = !!this.snap?.emergency;
    // top floor first (it sits behind and above), then down to P1; a focused floor is drawn last
    // so the floors below it never cover it.
    const order = [2, 1, 0].filter((i) => i !== this.focus);
    if (this.focus !== 'all') order.push(this.focus);
    for (const fi of order) {
      if (!this.floorCache[fi]) this.floorCache[fi] = this.buildFloorCache(fi);
      const cache = this.floorCache[fi]!;
      const s = this.floorScreen(fi);
      const dim = this.focus !== 'all' && this.focus !== fi;
      ctx.globalAlpha = dim ? 0.35 : 1;
      ctx.drawImage(cache, s.x, s.y, cache.width / CACHE_SCALE, cache.height / CACHE_SCALE);
      if (fi === 2) this.drawRoof(ctx);
      const o = this.floorOrigin[fi];
      const f = this.floors[fi];
      // monitors: glow for agents at their desk; brighter when the brain worked for them recently
      for (const sa of this.sim.filter((x) => x.floor === fi)) {
        const d = { x: sa.home.x - 0.95, y: sa.home.y - 1.6 };
        const m = iso(d.x + 0.95, d.y + 0.2, 11.5);
        const busy = Date.now() - sa.lastActive < 120000;
        const on = sa.a.enabled && !emergency;
        ctx.fillStyle = !on ? '#1f2937' : busy ? (this.tick % 6 < 3 ? '#22d3ee' : '#67e8f9') : '#3b82f6';
        ctx.fillRect(Math.round(o.x + m.x - 5), Math.round(o.y + m.y - 2), 10, 4);
      }
      for (const p of f.props) {
        const v = iso(p.x, p.y, 10);
        this.propPos.push({ id: p.id, p: { x: o.x + v.x, y: o.y + v.y } });
      }
      // people, depth sorted within the floor
      const people = this.sim.filter((x) => x.floor === fi).sort((p, q) => p.pos.x + p.pos.y - (q.pos.x + q.pos.y));
      for (const sa of people) {
        const v = iso(sa.pos.x, sa.pos.y, 0);
        const sp = { x: o.x + v.x, y: o.y + v.y };
        this.screenPos.set(sa.a.id, sp);
        const seated = sa.state === 'desk';
        const color = sa.a.enabled ? DEPT_COLORS[sa.a.department] || '#64748b' : '#64748b';
        drawPerson(ctx, sp, color, sa.a.code, seated, sa.phase, this.selected === sa.a.id || this.hovered === sa.a.id);
        // status pip
        const busy = Date.now() - sa.lastActive < 120000;
        ctx.fillStyle = emergency ? '#ef4444' : !sa.a.enabled ? '#64748b' : busy ? '#22d3ee' : sa.state === 'desk' ? '#22c55e' : '#f59e0b';
        ctx.fillRect(Math.round(sp.x + 4), Math.round(sp.y - 20 + (seated ? 3 : 0)), 2, 2);
      }
      ctx.globalAlpha = 1;
    }

    // ---- screen-space overlays (crisp text) ----
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    // labels a bit smaller on phones so they do not cover the tower
    const dpr = Math.min(2, window.devicePixelRatio || 1) * (this.root.classList.contains('iso-compact') ? 0.78 : 1);
    for (let fi = 0; fi < this.floors.length; fi++) {
      const f = this.floors[fi];
      const o = this.floorOrigin[fi];
      const showRooms = this.focus === 'all' || this.focus === fi;
      const tag = this.toScreen({ x: o.x - GD * (TW / 2) - 6, y: o.y + GD * (TH / 2) - WALL * 0.2 });
      this.ctx.font = `600 ${11 * dpr}px ui-monospace, Menlo, Consolas, monospace`;
      const tagText = `🏢 ${this.lang === 'es' ? f.titleEs : f.titleEn}`;
      const tagW = this.ctx.measureText(tagText).width + 11 * dpr * 1.2;
      this.pill(Math.max(tag.x, tagW + 8 * dpr), tag.y, tagText, '#facc15', 11 * dpr, 'right');
      for (const l of showRooms ? f.labels : []) {
        const v = iso(l.x, l.y, l.z);
        const sp = this.toScreen({ x: o.x + v.x, y: o.y + v.y });
        const txt = this.lang === 'es' ? l.es : l.en;
        this.pill(sp.x, sp.y, l.tone === 'tech' && this.snap?.gpu && fi === 1 ? `GPU · ${this.snap.gpu.replace(/NVIDIA GeForce /i, '')}` : txt, l.tone === 'tech' ? '#22d3ee' : '#e5e7eb', 9.5 * dpr, 'center');
      }
    }
    const isl = this.toScreen({ x: 690, y: 470 });
    this.pill(isl.x, isl.y, this.t('🏝 ISLA DE PUBLICACIÓN', '🏝 PUBLISHING ISLAND'), '#facc15', 10 * dpr, 'center');
    const roof = this.floorOrigin[2];
    const rt = this.toScreen({ x: roof.x + 40, y: roof.y - WALL - 40 });
    this.pill(rt.x, rt.y, this.t('AZOTEA · TERRAZA', 'ROOFTOP · TERRACE'), '#e5e7eb', 9 * dpr, 'center');

    // bubbles and the selected/hovered name
    for (const sa of this.sim) {
      const sp = this.screenPos.get(sa.a.id);
      if (!sp) continue;
      const s = this.toScreen(sp);
      if (sa.bubbleT > 0 && sa.bubble) this.bubble(s.x, s.y - 26 * this.cam.z, sa.bubble, 9.5 * dpr);
      if (this.selected === sa.a.id || this.hovered === sa.a.id) this.pill(s.x, s.y + 8 * this.cam.z, `#${String(sa.a.code).padStart(2, '0')} ${sa.a.name}`, '#facc15', 10 * dpr, 'center');
    }
    if (emergency) {
      ctx.fillStyle = 'rgba(127,29,29,0.25)';
      ctx.fillRect(0, 0, W, H);
    }
  }

  private pill(x: number, y: number, text: string, color: string, size: number, align: 'center' | 'right') {
    const ctx = this.ctx;
    ctx.font = `600 ${size}px ui-monospace, Menlo, Consolas, monospace`;
    const w = ctx.measureText(text).width + size * 1.2;
    const h = size * 1.7;
    const x0 = align === 'center' ? x - w / 2 : x - w;
    ctx.fillStyle = 'rgba(12,14,22,0.82)';
    ctx.strokeStyle = color + '99';
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.roundRect(x0, y - h / 2, w, h, 4);
    ctx.fill();
    ctx.stroke();
    ctx.fillStyle = color;
    ctx.textBaseline = 'middle';
    ctx.textAlign = 'left';
    ctx.fillText(text, x0 + size * 0.6, y + 0.5);
  }

  private bubble(x: number, y: number, text: string, size: number) {
    const ctx = this.ctx;
    ctx.font = `500 ${size}px Inter, system-ui, sans-serif`;
    const w = ctx.measureText(text).width + size;
    const h = size * 1.8;
    ctx.fillStyle = 'rgba(255,255,255,0.95)';
    ctx.beginPath();
    ctx.roundRect(x - w / 2, y - h, w, h, 5);
    ctx.fill();
    ctx.beginPath();
    ctx.moveTo(x - 3, y);
    ctx.lineTo(x + 3, y);
    ctx.lineTo(x, y + 4);
    ctx.fill();
    ctx.fillStyle = '#111827';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(text, x, y - h / 2);
    ctx.textAlign = 'left';
  }

  // ---- input -----------------------------------------------------------------------------------

  private hit(sx: number, sy: number): { kind: 'agent' | 'prop'; id: string } | null {
    const w = this.toWorld({ x: sx, y: sy });
    let best: string | null = null;
    let bd = 12;
    for (const [id, p] of this.screenPos) {
      const d = Math.hypot(p.x - w.x, p.y - 8 - w.y);
      if (d < bd) {
        bd = d;
        best = id;
      }
    }
    if (best) return { kind: 'agent', id: best };
    for (const pp of this.propPos) if (Math.hypot(pp.p.x - w.x, pp.p.y - w.y) < 14) return { kind: 'prop', id: pp.id };
    return null;
  }

  private bindInput() {
    const c = this.canvas;
    const dpr = () => Math.min(2, window.devicePixelRatio || 1);
    const local = (e: PointerEvent): V2 => {
      const r = c.getBoundingClientRect();
      return { x: (e.clientX - r.left) * dpr(), y: (e.clientY - r.top) * dpr() };
    };
    c.addEventListener('pointerdown', (e) => {
      c.setPointerCapture(e.pointerId);
      const p = local(e);
      this.pointers.set(e.pointerId, p);
      if (this.pointers.size === 2) {
        const [a, b] = [...this.pointers.values()];
        this.pinch = { d: Math.hypot(a.x - b.x, a.y - b.y), z: this.camTarget.z };
      } else this.drag = { x: p.x, y: p.y, cx: this.camTarget.x, cy: this.camTarget.y, moved: false };
    });
    c.addEventListener('pointermove', (e) => {
      const p = local(e);
      if (this.pointers.has(e.pointerId)) this.pointers.set(e.pointerId, p);
      if (this.pinch && this.pointers.size === 2) {
        const [a, b] = [...this.pointers.values()];
        const d = Math.hypot(a.x - b.x, a.y - b.y);
        this.camTarget.z = Math.max(0.4, Math.min(8, this.pinch.z * (d / this.pinch.d)));
        this.cam.z = this.camTarget.z;
        return;
      }
      if (this.drag) {
        const dx = p.x - this.drag.x;
        const dy = p.y - this.drag.y;
        if (Math.hypot(dx, dy) > 4) this.drag.moved = true;
        if (this.drag.moved) {
          this.camTarget.x = this.drag.cx - dx / this.cam.z;
          this.camTarget.y = this.drag.cy - dy / this.cam.z;
          this.cam.x = this.camTarget.x;
          this.cam.y = this.camTarget.y;
        }
        return;
      }
      const h = this.hit(p.x, p.y);
      const id = h?.kind === 'agent' ? h.id : null;
      if (id !== this.hovered) this.hovered = id;
      c.style.cursor = h ? 'pointer' : 'grab';
    });
    const up = (e: PointerEvent) => {
      const p = local(e);
      const wasDrag = this.drag?.moved;
      this.pointers.delete(e.pointerId);
      if (this.pointers.size < 2) this.pinch = null;
      if (!wasDrag && this.drag) {
        const h = this.hit(p.x, p.y);
        if (h?.kind === 'agent') {
          this.selected = h.id;
          this.opts.onSelectAgent?.(h.id);
        } else if (h?.kind === 'prop') this.opts.onProp?.(h.id);
        else {
          this.selected = null;
          this.opts.onSelectAgent?.(null);
        }
      }
      this.drag = null;
    };
    c.addEventListener('pointerup', up);
    c.addEventListener('pointercancel', up);
    c.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        const p = { x: e.offsetX * dpr(), y: e.offsetY * dpr() };
        const before = this.toWorld(p);
        const z = Math.max(0.4, Math.min(8, this.camTarget.z * (e.deltaY < 0 ? 1.15 : 1 / 1.15)));
        this.camTarget.z = z;
        this.cam.z = z;
        const after = this.toWorld(p);
        this.camTarget.x += before.x - after.x;
        this.camTarget.y += before.y - after.y;
        this.cam.x = this.camTarget.x;
        this.cam.y = this.camTarget.y;
      },
      { passive: false }
    );
    c.addEventListener('dblclick', () => this.fitCamera(false));
  }

  // ---- DOM panels ------------------------------------------------------------------------------

  private buildUi() {
    const chips = el('div', 'iso-chips');
    const activity = el('div', 'iso-panel iso-activity');
    const graphPanel = el('div', 'iso-panel iso-graph');
    const graph = document.createElement('canvas');
    graph.className = 'iso-graph-canvas';
    const graphInfo = el('div', 'iso-graph-info');
    graphPanel.append(el('div', 'iso-panel-title'), graph, graphInfo);
    this.root.append(chips, activity, graphPanel);
    // phone layout toggles
    const toggles = el('div', 'iso-toggles');
    const activityToggle = el('button', 'iso-toggle');
    const graphToggle = el('button', 'iso-toggle');
    activityToggle.onclick = () => this.root.classList.toggle('iso-show-activity');
    graphToggle.onclick = () => this.root.classList.toggle('iso-show-graph');
    toggles.append(activityToggle, graphToggle);
    this.root.append(toggles);
    const ui = { chips, activity, graph, graphPanel, graphInfo, activityToggle, graphToggle };
    setTimeout(() => this.renderChips(), 0);
    let raf = 0;
    const animate = () => {
      raf = requestAnimationFrame(animate);
      if (this.running && !document.hidden && this.tick % 2 === 0) this.drawGraph();
    };
    raf = requestAnimationFrame(animate);
    void raf;
    return ui;
  }

  private renderChips() {
    if (!this.ui) return;
    const c = this.ui.chips;
    c.innerHTML = '';
    const title = el('div', 'iso-title');
    title.textContent = `${this.snap?.brand || 'Vórtica'} · ${this.t('Oficina', 'Office')}`;
    c.appendChild(title);
    const row = el('div', 'iso-chip-row');
    const opts: ['all' | number, string][] = [['all', this.t('3 pisos', '3 floors')], ...this.floors.map((f, i) => [i, f.short] as ['all' | number, string])];
    for (const [v, label] of opts) {
      const b = el('button', 'iso-chip' + (this.focus === v ? ' on' : ''));
      b.textContent = label;
      b.onclick = () => this.setFocus(v);
      row.appendChild(b);
    }
    c.appendChild(row);
    if (this.ui.activityToggle) this.ui.activityToggle.textContent = this.t('⚡ Actividad', '⚡ Activity');
    if (this.ui.graphToggle) this.ui.graphToggle.textContent = this.t('📚 Conocimiento', '📚 Knowledge');
    const gt = this.ui.graphPanel.querySelector('.iso-panel-title');
    if (gt) gt.textContent = this.t('Biblioteca · conocimiento', 'Library · knowledge');
  }

  private renderActivity() {
    if (!this.ui || !this.snap) return;
    const now = Date.now();
    const ago = (t: number) => {
      if (!t) return this.t('sin registro', 'no record');
      const s = Math.max(0, Math.round((now - t) / 1000));
      if (s < 60) return this.t(`hace ${s}s`, `${s}s ago`);
      const m = Math.round(s / 60);
      if (m < 60) return this.t(`hace ${m} min`, `${m} min ago`);
      return this.t(`hace ${Math.round(m / 60)} h`, `${Math.round(m / 60)} h ago`);
    };
    const working = this.sim.filter((s) => now - s.lastActive < 120000).length;
    const active = this.sim.filter((s) => s.a.enabled).length;
    const p = this.ui.activity;
    p.innerHTML = '';
    const head = el('div', 'iso-panel-title');
    head.innerHTML = `⚡ ${this.t('Actividad en vivo', 'Live activity')} <span>${working} ${this.t('trabajando', 'working')} · ${active} ${this.t('activos', 'active')} · ${this.sim.length} ${this.t('agentes', 'agents')}</span>`;
    p.appendChild(head);
    const grid = el('div', 'iso-cards');
    const ranked = [...this.sim].sort((a, b) => b.lastActive - a.lastActive).slice(0, 8);
    for (const s of ranked) {
      const card = el('button', 'iso-card' + (now - s.lastActive < 120000 ? ' hot' : '') + (this.selected === s.a.id ? ' sel' : ''));
      const dot = now - s.lastActive < 120000 ? '🟦' : s.a.enabled ? '🟢' : '⚪';
      card.innerHTML = `<b>${escapeHtml(s.a.name)}</b><i>${dot} ${now - s.lastActive < 120000 ? this.t('trabajando', 'working') : s.a.enabled ? this.t('en su puesto', 'at desk') : this.t('apagado', 'off')} · ${ago(s.lastActive)}</i><small>${escapeHtml(s.lastTask || s.a.responsibility).slice(0, 60)}</small>`;
      card.onclick = () => {
        this.select(s.a.id);
        this.opts.onSelectAgent?.(s.a.id);
      };
      grid.appendChild(card);
    }
    p.appendChild(grid);
    const log = el('div', 'iso-log');
    const evs = (this.snap.events || []).slice(0, 3);
    for (const e of evs) {
      const line = el('div', 'iso-log-line');
      const t = new Date(e.at);
      const summary = typeof e.summary === 'string' ? e.summary : e.summary ? JSON.stringify(e.summary) : '';
      line.innerHTML = `<span>${isNaN(t.getTime()) ? '' : t.toLocaleTimeString().slice(0, 8)}</span> <b>${escapeHtml(e.agent)}</b> ${escapeHtml(e.topic)} ${escapeHtml(summary).slice(0, 60)}`;
      log.appendChild(line);
    }
    if (!evs.length) log.textContent = this.t('Sin eventos todavía.', 'No events yet.');
    p.appendChild(log);
  }

  // ---- knowledge graph -------------------------------------------------------------------------

  private buildGraph() {
    if (!this.snap) return;
    const k = this.snap.knowledge || { rules: [], examples: [] };
    const nodes: IsoOffice['graphNodes'] = [];
    const edges: [number, number][] = [];
    const r = rng(9);
    nodes.push({ x: 0, y: 0, vx: 0, vy: 0, r: 6, color: '#22c55e', label: this.t('Biblioteca Vórtica', 'Vórtica library'), kind: 'hub' });
    const areas = new Map<string, number>();
    for (const rule of k.rules.slice(0, 24)) {
      const area = rule.area.replace('playbook:', '') || 'general';
      if (!areas.has(area)) {
        nodes.push({ x: r() * 2 - 1, y: r() * 2 - 1, vx: 0, vy: 0, r: 4.5, color: '#e5e7eb', label: area, kind: 'area' });
        areas.set(area, nodes.length - 1);
        edges.push([0, nodes.length - 1]);
      }
      nodes.push({ x: r() * 2 - 1, y: r() * 2 - 1, vx: 0, vy: 0, r: 3, color: '#4ade80', label: rule.text, kind: 'rule' });
      edges.push([areas.get(area)!, nodes.length - 1]);
    }
    for (const ex of k.examples.slice(0, 18)) {
      nodes.push({ x: r() * 2 - 1, y: r() * 2 - 1, vx: 0, vy: 0, r: 2.6, color: (ex.score ?? 0) >= 75 ? '#ffffff' : '#94a3b8', label: ex.title, kind: 'example' });
      edges.push([0, nodes.length - 1]);
    }
    if (nodes.length === 1) {
      // empty company: show agents as a seed so the panel is never blank
      for (const s of this.sim.slice(0, 14)) {
        nodes.push({ x: r() * 2 - 1, y: r() * 2 - 1, vx: 0, vy: 0, r: 2.6, color: DEPT_COLORS[s.a.department] || '#94a3b8', label: s.a.name, kind: 'agent' });
        edges.push([0, nodes.length - 1]);
      }
    }
    this.graphNodes = nodes;
    this.graphEdges = edges;
    this.ui.graphInfo.innerHTML = `<b>${this.t('Biblioteca de conocimiento', 'Knowledge library')}</b><br>${k.rules.length} ${this.t('reglas del playbook', 'playbook rules')} · ${k.examples.length} ${this.t('episodios de ejemplo', 'example episodes')}`;
  }

  private drawGraph() {
    const cv = this.ui.graph;
    const r = cv.getBoundingClientRect();
    if (!r.width || !r.height) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    if (cv.width !== Math.round(r.width * dpr)) {
      cv.width = Math.round(r.width * dpr);
      cv.height = Math.round(r.height * dpr);
    }
    const g = cv.getContext('2d')!;
    const n = this.graphNodes;
    // tiny force layout: repulsion + springs + centering
    for (let it = 0; it < 2; it++) {
      for (let i = 0; i < n.length; i++)
        for (let j = i + 1; j < n.length; j++) {
          const dx = n[j].x - n[i].x;
          const dy = n[j].y - n[i].y;
          const d2 = dx * dx + dy * dy + 0.01;
          const f = 0.0016 / d2;
          n[i].vx -= dx * f;
          n[i].vy -= dy * f;
          n[j].vx += dx * f;
          n[j].vy += dy * f;
        }
      for (const [a, b] of this.graphEdges) {
        const dx = n[b].x - n[a].x;
        const dy = n[b].y - n[a].y;
        const d = Math.hypot(dx, dy) || 0.001;
        const f = (d - 0.32) * 0.02;
        n[a].vx += (dx / d) * f;
        n[a].vy += (dy / d) * f;
        n[b].vx -= (dx / d) * f;
        n[b].vy -= (dy / d) * f;
      }
      for (const p of n) {
        if (p.kind === 'hub') {
          p.x = 0;
          p.y = 0;
          continue;
        }
        p.vx -= p.x * 0.002;
        p.vy -= p.y * 0.002;
        p.x += p.vx;
        p.y += p.vy;
        p.vx *= 0.85;
        p.vy *= 0.85;
      }
    }
    const W = cv.width;
    const H = cv.height;
    const s = Math.min(W, H) * 0.42;
    const P = (p: { x: number; y: number }) => ({ x: W / 2 + p.x * s, y: H / 2 + p.y * s });
    g.clearRect(0, 0, W, H);
    g.strokeStyle = 'rgba(148,163,184,0.25)';
    g.lineWidth = dpr;
    for (const [a, b] of this.graphEdges) {
      const pa = P(n[a]);
      const pb = P(n[b]);
      g.beginPath();
      g.moveTo(pa.x, pa.y);
      g.lineTo(pb.x, pb.y);
      g.stroke();
    }
    for (const p of n) {
      const q = P(p);
      g.fillStyle = p.color;
      g.beginPath();
      g.arc(q.x, q.y, p.r * dpr, 0, Math.PI * 2);
      g.fill();
      if (p.kind === 'hub') {
        g.strokeStyle = '#86efac';
        g.beginPath();
        g.arc(q.x, q.y, (p.r + 3) * dpr, 0, Math.PI * 2);
        g.stroke();
        g.fillStyle = '#d1d5db';
        g.font = `${9 * dpr}px Inter, sans-serif`;
        g.textAlign = 'center';
        g.fillText(p.label, q.x, q.y - 12 * dpr);
      }
    }
  }
}

function el(tag: string, cls: string) {
  const e = document.createElement(tag);
  e.className = cls;
  return e;
}

function escapeHtml(s: string) {
  return String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!);
}

let stylesInjected = false;
function injectStyles() {
  if (stylesInjected) return;
  stylesInjected = true;
  const css = `
.iso-office{background:#0b1026;border-radius:10px;font-family:Inter,system-ui,sans-serif;color:#e5e7eb;user-select:none}
.iso-canvas{display:block;cursor:grab}
.iso-chips{position:absolute;left:10px;top:10px;background:rgba(15,18,30,.85);border:1px solid rgba(255,255,255,.12);border-radius:10px;padding:8px 10px;backdrop-filter:blur(6px)}
.iso-title{font-weight:700;font-size:13px;margin-bottom:6px}
.iso-chip-row{display:flex;gap:6px;flex-wrap:wrap}
.iso-chip{background:#1e293b;color:#cbd5e1;border:1px solid #334155;border-radius:8px;padding:4px 10px;font-size:12px;cursor:pointer}
.iso-chip.on{background:#1d4ed8;color:#fff;border-color:#3b82f6}
.iso-panel{position:absolute;background:rgba(12,15,25,.88);border:1px solid rgba(255,255,255,.12);border-radius:10px;backdrop-filter:blur(6px);font-size:12px}
.iso-panel-title{font-weight:700;padding:8px 10px 4px;font-size:13px}
.iso-panel-title span{font-weight:400;color:#94a3b8;font-size:11px;margin-left:8px}
.iso-activity{left:10px;bottom:10px;width:min(520px,44%);max-height:36%;overflow:auto}
.iso-cards{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:5px;padding:4px 10px}
.iso-card{text-align:left;background:#111827;border:1px solid #1f2937;border-radius:8px;padding:6px;color:#e5e7eb;cursor:pointer;display:flex;flex-direction:column;gap:2px;font-size:11px}
.iso-card b{font-size:11.5px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.iso-card i{font-style:normal;color:#94a3b8;font-size:10.5px}
.iso-card small{color:#64748b;font-size:10px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.iso-card.hot{border-color:#22d3ee;box-shadow:0 0 0 1px rgba(34,211,238,.3) inset}
.iso-card.sel{border-color:#facc15}
.iso-log{padding:6px 10px 10px;color:#cbd5e1;font-size:11px;display:flex;flex-direction:column;gap:2px}
.iso-log-line span{color:#64748b}
.iso-log-line b{color:#38bdf8;font-weight:600}
.iso-graph{right:10px;top:10px;bottom:10px;width:min(250px,22%);display:flex;flex-direction:column}
.iso-graph-canvas{flex:1;width:100%;min-height:120px}
.iso-graph-info{padding:8px 10px;color:#94a3b8;font-size:11px;border-top:1px solid rgba(255,255,255,.08)}
.iso-graph-info b{color:#e5e7eb}
.iso-toggles{display:none;position:absolute;right:10px;top:10px;gap:6px;flex-direction:column}
.iso-toggle{background:rgba(15,18,30,.9);color:#e5e7eb;border:1px solid #334155;border-radius:8px;padding:6px 10px;font-size:12px}
.iso-compact .iso-toggles{display:flex}
.iso-compact .iso-cards{grid-template-columns:repeat(2,minmax(0,1fr))}
.iso-compact .iso-activity,.iso-compact .iso-graph{display:none}
.iso-compact.iso-show-activity .iso-activity{display:block;left:8px;right:8px;width:auto;bottom:8px;max-height:55%}
.iso-compact.iso-show-graph .iso-graph{display:flex;left:8px;right:8px;width:auto;top:auto;bottom:8px;height:55%}
`;
  const s = document.createElement('style');
  s.textContent = css;
  document.head.appendChild(s);
}
