// The knowledge library as a living map: every rule, episode, viral formula or experiment is a point
// the owner can drag, hover (or tap on the phone) and open. No framework: the desktop office, the
// Library page and the phone share it.

export type LibraryNode = { id: string; group: string; title: string; text: string; meta: string; at: string; weight: number; more?: Record<string, any> };
export type LibraryGroup = { id: string; name: string; color: string };
export type Library = { nodes: LibraryNode[]; groups: LibraryGroup[] };

type P = { id: string; x: number; y: number; vx: number; vy: number; r: number; color: string; hub: boolean; label: string; node?: LibraryNode; group: string; fresh: boolean };

const MORE: Record<string, string> = {
  porque: 'Por qué',
  resultado: 'Resultado',
  nota: 'Tu comentario',
  critica: 'Lo que señaló el crítico',
  tema: 'Tema',
  visto_en: 'Visto en',
  antes: 'Calidad antes',
  despues: 'Calidad después',
  cambios: 'Lo que cambia',
  aciertos: 'Lo que funcionó',
  reglas: 'Reglas propias',
};

const esc = (s: unknown) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!);

/** What a point is, where it came from and how it did, as HTML. */
export function describeNode(n: LibraryNode, group?: LibraryGroup): string {
  const extra = Object.entries(n.more || {})
    .map(([k, v]) => {
      const list = Array.isArray(v) ? v.filter(Boolean) : v == null || v === '' ? [] : [typeof v === 'number' ? v.toFixed(0) : v];
      return list.length ? `<div class="kg-more"><b>${esc(MORE[k] || k)}</b>${list.map((x) => `<p>${esc(x)}</p>`).join('')}</div>` : '';
    })
    .join('');
  const d = n.at ? new Date(n.at) : null;
  const when = d && !isNaN(d.getTime()) ? d.toLocaleDateString('es', { day: 'numeric', month: 'long', year: 'numeric' }) : '';
  return `<span class="kg-tag" style="color:${group?.color || '#94a3b8'}">● ${esc(group?.name || n.group)}</span><h4>${esc(n.title)}</h4><p>${esc(n.text)}</p><small>${esc(n.meta)}${when ? ` · ${when}` : ''}</small>${extra}`;
}

export class KnowledgeGraph {
  private ctx: CanvasRenderingContext2D;
  private pts: P[] = [];
  private byId = new Map<string, P>();
  private links: [P, P][] = [];
  private groups: LibraryGroup[] = [];
  private view = { x: 0, y: 0, z: 1 };
  private alpha = 1;
  private hover: P | null = null;
  private held: P | null = null;
  private chosen: P | null = null;
  private pan: { x: number; y: number; vx: number; vy: number } | null = null;
  private pinch = 0;
  private moved = 0;
  private touches = new Map<number, { x: number; y: number }>();
  private tip: HTMLElement;
  private hidden = new Set<string>();
  private query = '';
  private signature = '';
  private raf = 0;
  private dead = false;
  /** A point was chosen (or null). */
  onOpen?: (n: LibraryNode | null, g?: LibraryGroup) => void;

  constructor(private cv: HTMLCanvasElement) {
    this.ctx = cv.getContext('2d')!;
    cv.style.touchAction = 'none';
    cv.style.cursor = 'grab';
    this.tip = document.createElement('div');
    this.tip.className = 'kg-tip';
    document.body.appendChild(this.tip);
    injectGraphStyles();
    this.bind();
    const loop = () => {
      if (this.dead) return;
      this.raf = requestAnimationFrame(loop);
      if (!document.hidden && this.cv.offsetParent !== null) this.frame();
    };
    this.raf = requestAnimationFrame(loop);
  }

  destroy() {
    this.dead = true;
    cancelAnimationFrame(this.raf);
    this.tip.remove();
    window.removeEventListener('pointermove', this.move);
    window.removeEventListener('pointerup', this.up);
    window.removeEventListener('pointercancel', this.up);
  }

  /** New data keeps every point where the owner left it. */
  setData(lib: Library) {
    const sig = lib.nodes.map((n) => n.id + n.meta).join('|');
    if (sig === this.signature) return;
    this.signature = sig;
    this.groups = lib.groups.filter((g) => lib.nodes.some((n) => n.group === g.id));
    const old = this.byId;
    this.byId = new Map();
    this.pts = [];
    this.links = [];
    const put = (p: P) => {
      const was = old.get(p.id);
      if (was) {
        p.x = was.x;
        p.y = was.y;
      }
      this.byId.set(p.id, p);
      this.pts.push(p);
      return p;
    };
    this.groups.forEach((g, i) => {
      const a = (i / this.groups.length) * Math.PI * 2 - Math.PI / 2;
      put({ id: 'hub_' + g.id, x: Math.cos(a) * 150, y: Math.sin(a) * 150, vx: 0, vy: 0, r: 11, color: g.color, hub: true, label: g.name, group: g.id, fresh: false });
    });
    const day = Date.now() - 86400000;
    lib.nodes.forEach((n, i) => {
      const hub = this.byId.get('hub_' + n.group);
      if (!hub) return;
      const a = i * 2.399963;
      const d = 34 + 5 * Math.sqrt(i);
      const p = put({ id: n.id, x: hub.x + Math.cos(a) * d, y: hub.y + Math.sin(a) * d, vx: 0, vy: 0, r: 3.4 + n.weight * 4.2, color: hub.color, hub: false, label: n.title, node: n, group: n.group, fresh: Date.parse(n.at) > day });
      this.links.push([hub, p]);
    });
    for (let i = 0; i < this.groups.length; i++) this.links.push([this.byId.get('hub_' + this.groups[i].id)!, this.byId.get('hub_' + this.groups[(i + 1) % this.groups.length].id)!]);
    this.alpha = Math.max(this.alpha, old.size ? 0.35 : 1);
    if (!old.size) for (let k = 0; k < 90; k++) this.physics();
    if (!old.size) this.fit();
  }

  setFilter(hidden: Set<string>, query: string) {
    this.hidden = hidden;
    this.query = query.trim().toLowerCase();
  }

  fit() {
    const r = this.cv.getBoundingClientRect();
    if (!r.width || !this.pts.length) return;
    const xs = this.pts.map((p) => p.x);
    const ys = this.pts.map((p) => p.y);
    const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
    this.view.z = Math.min(2, Math.min((r.width - 36) / Math.max(80, x1 - x0), (r.height - 54) / Math.max(80, y1 - y0)));
    this.view.x = (x0 + x1) / 2;
    this.view.y = (y0 + y1) / 2;
  }

  private visible(p: P) {
    if (this.hidden.has(p.group)) return false;
    if (!this.query || p.hub) return true;
    const n = p.node!;
    return `${n.title} ${n.text} ${n.meta}`.toLowerCase().includes(this.query);
  }

  private physics() {
    const v = this.pts;
    const a = this.alpha;
    for (let i = 0; i < v.length; i++) {
      for (let j = i + 1; j < v.length; j++) {
        const dx = v[j].x - v[i].x;
        const dy = v[j].y - v[i].y;
        const d2 = dx * dx + dy * dy + 1;
        if (d2 > 40000) continue;
        const f = ((v[i].hub && v[j].hub ? 5200 : v[i].hub || v[j].hub ? 420 : 190) * a) / d2;
        const [fx, fy] = [(dx / Math.sqrt(d2)) * f, (dy / Math.sqrt(d2)) * f];
        v[i].vx -= fx;
        v[i].vy -= fy;
        v[j].vx += fx;
        v[j].vy += fy;
      }
    }
    for (const [p, q] of this.links) {
      const dx = q.x - p.x;
      const dy = q.y - p.y;
      const d = Math.hypot(dx, dy) || 1;
      const f = (d - (p.hub && q.hub ? 170 : 52)) * 0.05 * a;
      p.vx += (dx / d) * f * (p.hub && !q.hub ? 0.05 : 1);
      p.vy += (dy / d) * f * (p.hub && !q.hub ? 0.05 : 1);
      q.vx -= (dx / d) * f;
      q.vy -= (dy / d) * f;
    }
    for (const p of v) {
      p.vx = Math.max(-9, Math.min(9, (p.vx - p.x * 0.002 * a) * 0.8));
      p.vy = Math.max(-9, Math.min(9, (p.vy - p.y * 0.002 * a) * 0.8));
      if (p === this.held) continue;
      p.x += p.vx;
      p.y += p.vy;
    }
    this.alpha *= 0.985;
  }

  private frame() {
    const r = this.cv.getBoundingClientRect();
    if (!r.width || !r.height) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const [W, H] = [Math.round(r.width * dpr), Math.round(r.height * dpr)];
    if (this.cv.width !== W || this.cv.height !== H) {
      this.cv.width = W;
      this.cv.height = H;
      if (this.pts.length) this.fit();
    }
    if (this.held) this.alpha = Math.max(this.alpha, 0.3);
    if (this.alpha > 0.02) this.physics();
    const g = this.ctx;
    const { x, y, z } = this.view;
    const S = (p: { x: number; y: number }) => [W / 2 + (p.x - x) * z * dpr, H / 2 + (p.y - y) * z * dpr] as const;
    g.clearRect(0, 0, W, H);
    const focus = this.held || this.hover || this.chosen;
    g.lineWidth = dpr;
    for (const [a, b] of this.links) {
      if (!this.visible(a) || !this.visible(b)) continue;
      const on = focus && (a === focus || b === focus);
      const [ax, ay] = S(a);
      const [bx, by] = S(b);
      g.strokeStyle = b.color;
      g.globalAlpha = on ? 0.9 : a.hub && b.hub ? 0.14 : 0.22;
      g.beginPath();
      g.moveTo(ax, ay);
      g.lineTo(bx, by);
      g.stroke();
    }
    const size = Math.max(0.7, Math.min(1.7, Math.sqrt(z)));
    const beat = (Math.sin(performance.now() / 420) + 1) / 2;
    for (const p of this.pts) {
      if (!this.visible(p)) continue;
      const [px, py] = S(p);
      const rad = p.r * size * dpr * (p === focus ? 1.35 : 1);
      if (p.fresh || p === focus) {
        g.globalAlpha = p === focus ? 0.35 : 0.12 + 0.2 * beat;
        g.fillStyle = p.color;
        g.beginPath();
        g.arc(px, py, rad * 2, 0, Math.PI * 2);
        g.fill();
      }
      g.globalAlpha = 1;
      g.fillStyle = p.color;
      g.beginPath();
      g.arc(px, py, rad, 0, Math.PI * 2);
      g.fill();
      g.fillStyle = 'rgba(255,255,255,.45)';
      g.beginPath();
      g.arc(px - rad * 0.3, py - rad * 0.32, rad * 0.32, 0, Math.PI * 2);
      g.fill();
      if (p.hub || p === focus || (z > 1.5 && !p.hub)) {
        const t = p.label.length > 34 ? p.label.slice(0, 33) + '…' : p.label;
        g.font = `${p.hub ? 700 : 500} ${(p.hub ? 10.5 : 10) * dpr}px Inter, system-ui, sans-serif`;
        g.textAlign = 'center';
        g.lineWidth = 3 * dpr;
        g.strokeStyle = 'rgba(8,11,24,.85)';
        const half = g.measureText(t).width / 2 + 4;
        const tx = Math.max(half, Math.min(W - half, px));
        g.strokeText(t, tx, py - rad - 5 * dpr);
        g.fillStyle = '#f1f5f9';
        g.fillText(t, tx, py - rad - 5 * dpr);
        g.lineWidth = dpr;
      }
    }
    g.globalAlpha = 1;
  }

  private at(e: { clientX: number; clientY: number }) {
    const r = this.cv.getBoundingClientRect();
    return { sx: e.clientX - r.left, sy: e.clientY - r.top, x: (e.clientX - r.left - r.width / 2) / this.view.z + this.view.x, y: (e.clientY - r.top - r.height / 2) / this.view.z + this.view.y };
  }

  private pick(e: { clientX: number; clientY: number }, slack: number) {
    const q = this.at(e);
    let best: P | null = null;
    let near = slack / this.view.z;
    for (const p of this.pts) {
      if (!this.visible(p)) continue;
      const d = Math.hypot(p.x - q.x, p.y - q.y) - p.r / Math.max(1, Math.sqrt(this.view.z));
      if (d < near) {
        near = d;
        best = p;
      }
    }
    return best;
  }

  private showTip(p: P | null, e?: PointerEvent) {
    if (!p || !e || e.pointerType === 'touch') {
      this.tip.style.display = 'none';
      return;
    }
    const g = this.groups.find((x) => x.id === p.group);
    this.tip.innerHTML = p.node ? describeNode(p.node, g) : `<h4>${esc(p.label)}</h4><small>${this.pts.filter((x) => !x.hub && x.group === p.group).length} elementos</small>`;
    this.tip.style.display = 'block';
    const b = this.tip.getBoundingClientRect();
    this.tip.style.left = Math.max(8, Math.min(window.innerWidth - b.width - 8, e.clientX - b.width - 16 > 8 ? e.clientX - b.width - 16 : e.clientX + 16)) + 'px';
    this.tip.style.top = Math.max(8, Math.min(window.innerHeight - b.height - 8, e.clientY - 20)) + 'px';
  }

  private bind() {
    this.cv.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      e.stopPropagation();
      this.touches.set(e.pointerId, { x: e.clientX, y: e.clientY });
      this.moved = 0;
      if (this.touches.size === 2) {
        const [a, b] = [...this.touches.values()];
        this.pinch = Math.hypot(a.x - b.x, a.y - b.y);
        this.held = null;
        this.pan = null;
        return;
      }
      this.held = this.pick(e, e.pointerType === 'touch' ? 20 : 9);
      if (!this.held) this.pan = { x: e.clientX, y: e.clientY, vx: this.view.x, vy: this.view.y };
      this.cv.style.cursor = 'grabbing';
      this.showTip(null);
    });
    this.cv.addEventListener('pointerleave', () => {
      if (!this.held) {
        this.hover = null;
        this.showTip(null);
      }
    });
    this.cv.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        e.stopPropagation();
        this.zoom(Math.exp(-e.deltaY * 0.0014), e);
      },
      { passive: false }
    );
    this.cv.addEventListener('dblclick', () => this.fit());
    window.addEventListener('pointermove', this.move);
    window.addEventListener('pointerup', this.up);
    window.addEventListener('pointercancel', this.up);
  }

  private zoom(k: number, e: { clientX: number; clientY: number }) {
    const a = this.at(e);
    this.view.z = Math.max(0.25, Math.min(6, this.view.z * k));
    const b = this.at(e);
    this.view.x += a.x - b.x;
    this.view.y += a.y - b.y;
  }

  private move = (e: PointerEvent) => {
    const t = this.touches.get(e.pointerId);
    if (t) {
      this.moved += Math.abs(e.clientX - t.x) + Math.abs(e.clientY - t.y);
      t.x = e.clientX;
      t.y = e.clientY;
      if (this.touches.size === 2) {
        const [a, b] = [...this.touches.values()];
        const d = Math.hypot(a.x - b.x, a.y - b.y);
        if (this.pinch) this.zoom(d / this.pinch, { clientX: (a.x + b.x) / 2, clientY: (a.y + b.y) / 2 });
        this.pinch = d;
      } else if (this.held) {
        const q = this.at(e);
        this.held.x = q.x;
        this.held.y = q.y;
      } else if (this.pan) {
        this.view.x = this.pan.vx - (e.clientX - this.pan.x) / this.view.z;
        this.view.y = this.pan.vy - (e.clientY - this.pan.y) / this.view.z;
      }
      return;
    }
    if (e.target !== this.cv) return;
    this.hover = this.pick(e, 8);
    this.cv.style.cursor = this.hover ? 'pointer' : 'grab';
    this.showTip(this.hover, e);
  };

  private up = (e: PointerEvent) => {
    if (!this.touches.delete(e.pointerId)) return;
    this.pinch = 0;
    if (this.moved < 6) {
      this.chosen = this.held;
      this.onOpen?.(this.chosen?.node ?? null, this.groups.find((g) => g.id === this.chosen?.group));
    }
    if (!this.touches.size) {
      this.held = null;
      this.pan = null;
      this.cv.style.cursor = 'grab';
    }
  };
}

let done = false;
export function injectGraphStyles() {
  if (done) return;
  done = true;
  const s = document.createElement('style');
  s.textContent = `
.kg-tip{position:fixed;display:none;z-index:200;max-width:320px;max-height:60vh;overflow:hidden;background:rgba(10,14,28,.97);border:1px solid rgba(255,255,255,.18);border-radius:12px;padding:10px 12px;color:#e5e7eb;font:12px/1.45 Inter,system-ui,sans-serif;pointer-events:none;box-shadow:0 14px 36px rgba(0,0,0,.45)}
.kg-tip h4,.kg-detail h4{margin:3px 0 4px;font-size:13.5px;color:#fff}
.kg-tip p,.kg-detail p{margin:0 0 5px}
.kg-tip small,.kg-detail small{color:#94a3b8}
.kg-tag{font-size:11px;font-weight:700}
.kg-more{margin-top:7px;padding-top:6px;border-top:1px solid rgba(255,255,255,.1)}
.kg-more b{font-size:11px;color:#cbd5e1}
.kg-more p{margin:2px 0;color:#cbd5e1}
.kg-detail{color:#e5e7eb;font:12.5px/1.5 Inter,system-ui,sans-serif}`;
  document.head.appendChild(s);
}
