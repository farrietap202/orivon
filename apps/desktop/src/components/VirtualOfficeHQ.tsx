import React, { useEffect, useRef, useState } from 'react';

interface AgentData {
  id: string;
  code: number;
  name: string;
  department: string;
  responsibility: string;
  assigned_model: string;
  status: string;
  enabled: boolean;
  completed_tasks: number;
  performance_score: number;
  dependencies: string[];
}

interface Props {
  agents: AgentData[];
  dashboard: any;
  projects: any[];
  lang: 'en' | 'es';
  onToggleAgent: (id: string, enabled: boolean) => Promise<void>;
}

interface RoomDef {
  dept: string;
  titleEn: string;
  titleEs: string;
  x: number;
  y: number;
  w: number;
  h: number;
  accent: string;
  shirt: string;
}

interface SimAgent {
  data: AgentData;
  homeX: number;
  homeY: number;
  x: number;
  y: number;
  targetX: number;
  targetY: number;
  state: 'working' | 'walking_to_peer' | 'chatting' | 'walking_home';
  timer: number;
  bubble: string | null;
  partnerId: string | null;
  bobOffset: number;
  color: string;
}

const ROOMS: RoomDef[] = [
  { dept: 'Executive', titleEn: 'Executive Suite', titleEs: 'Dirección Ejecutiva', x: 24, y: 24, w: 312, h: 170, accent: '#06B6D4', shirt: '#0891B2' },
  { dept: 'Strategy & Research', titleEn: 'Strategy & Research Lab', titleEs: 'Estrategia e Investigación', x: 364, y: 24, w: 312, h: 170, accent: '#8B5CF6', shirt: '#7C3AED' },
  { dept: 'Creative', titleEn: 'Creative Studio', titleEs: 'Estudio Creativo', x: 704, y: 24, w: 312, h: 170, accent: '#EC4899', shirt: '#DB2777' },
  { dept: 'Audiovisual', titleEn: 'Audiovisual Production Floor', titleEs: 'Planta Audiovisual', x: 24, y: 234, w: 416, h: 256, accent: '#F59E0B', shirt: '#D97706' },
  { dept: 'Distribution', titleEn: 'Distribution & Community', titleEs: 'Distribución y Comunidad', x: 468, y: 234, w: 236, h: 256, accent: '#10B981', shirt: '#059669' },
  { dept: 'Intelligence & Quality', titleEn: 'Intelligence & QA Vault', titleEs: 'Inteligencia y Calidad', x: 732, y: 234, w: 284, h: 256, accent: '#3B82F6', shirt: '#2563EB' },
];

const DIALOGUES_EN: Record<string, string[]> = {
  Executive: ['Aligning weekly OKRs', 'Mon-Wed budget looks optimal', 'Checking CR schedule', 'All departments green'],
  'Strategy & Research': ['Scanning visual science trends', 'Fact-checking resonance data', 'Hook curiosity gap looks strong', 'Evaluating global retention'],
  Creative: ['Drafting Vektor & Nova scene', 'Tightening 3s visual hook', 'Updating storyboard parallax', 'Matching brand palette'],
  Audiovisual: ['Rendering 16:9 & 9:16 frames', 'Ducking music -12dB under voice', 'Syncing mobile safe-zone SRT', 'Audio clipping: 0 samples'],
  Distribution: ['Prepping Costa Rica release slot', 'Checking YouTube SEO metadata', 'Triaging community questions', 'Packaging draft bundle'],
  'Intelligence & Quality': ['QA rubric: 92/100 approved', 'Vector originality check passed', 'Running Wilson CI stats', 'Testing Challenger prompt'],
};

const DIALOGUES_ES: Record<string, string[]> = {
  Executive: ['Alineando OKRs semanales', 'Presupuesto Lun-Mié en orden', 'Revisando horario Costa Rica', 'Todos los deptos activos'],
  'Strategy & Research': ['Analizando tendencias científicas', 'Verificando datos documentales', 'Hook visual con alta retención', 'Midiendo interés internacional'],
  Creative: ['Escribiendo escena Vektor/Nova', 'Puliendo apertura de 3 seg', 'Ajustando cámaras del storyboard', 'Cuidando paleta de marca'],
  Audiovisual: ['Renderizando 16:9 y 9:16', 'Aplicando ducking -12dB al audio', 'Sincronizando subtítulos SRT', 'Saturación de audio: 0 picos'],
  Distribution: ['Preparando publicación CR', 'Optimizando SEO y miniaturas', 'Revisando comentarios seguros', 'Exportando paquete listo'],
  'Intelligence & Quality': ['Evaluación QA: 92/100 aprobado', 'Originalidad vectorial verificada', 'Calculando intervalos Wilson', 'Probando Challenger en sandbox'],
};

export const VirtualOfficeHQ: React.FC<Props> = ({ agents, dashboard, projects, lang, onToggleAgent }) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const simRef = useRef<SimAgent[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [fpsMode, setFpsMode] = useState<15 | 30>(15);
  const [paused, setPaused] = useState(false);
  const [liveFeed, setLiveFeed] = useState<string[]>([]);

  const emergency = Boolean(dashboard?.emergency_stop);
  const selectedAgent = agents.find((a) => a.id === selectedId) || null;

  // Initialize / sync 37 sprite positions when agents list updates
  useEffect(() => {
    const prevMap = new Map(simRef.current.map((s) => [s.data.id, s]));
    const byDept = new Map<string, AgentData[]>();
    agents.forEach((a) => {
      const list = byDept.get(a.department) || [];
      list.push(a);
      byDept.set(a.department, list);
    });

    const nextSim: SimAgent[] = [];
    ROOMS.forEach((room) => {
      const deptAgents = byDept.get(room.dept) || [];
      const cols = room.w > 350 ? 3 : room.w > 260 ? 3 : 2;
      const startX = room.x + 54;
      const startY = room.y + 62;
      const stepX = Math.floor((room.w - 72) / cols);
      const stepY = room.h > 200 ? 64 : 58;

      deptAgents.forEach((ag, idx) => {
        const col = idx % cols;
        const row = Math.floor(idx / cols);
        const hx = startX + col * stepX;
        const hy = startY + row * stepY;
        const prev = prevMap.get(ag.id);
        if (prev) {
          prev.data = ag;
          prev.homeX = hx;
          prev.homeY = hy;
          nextSim.push(prev);
        } else {
          nextSim.push({
            data: ag,
            homeX: hx,
            homeY: hy,
            x: hx,
            y: hy,
            targetX: hx,
            targetY: hy,
            state: 'working',
            timer: 40 + (idx * 23) % 120,
            bubble: null,
            partnerId: null,
            bobOffset: idx * 0.7,
            color: room.shirt,
          });
        }
      });
    });
    simRef.current = nextSim;
  }, [agents]);

  // Low-CPU 2D Canvas animation loop (15 or 30 FPS, pauses when tab hidden)
  useEffect(() => {
    let rafId = 0;
    let lastDraw = 0;
    let tickCount = 0;

    const frame = (now: number) => {
      rafId = requestAnimationFrame(frame);
      if (document.hidden || paused) return;
      const intervalMs = 1000 / fpsMode;
      if (now - lastDraw < intervalMs) return;
      lastDraw = now;
      tickCount += 1;

      const sim = simRef.current;
      const lines = lang === 'es' ? DIALOGUES_ES : DIALOGUES_EN;

      // Update agent movement & collaboration state
      for (let i = 0; i < sim.length; i++) {
        const a = sim[i];
        if (!a.data.enabled || emergency) {
          a.state = 'working';
          a.x += (a.homeX - a.x) * 0.15;
          a.y += (a.homeY - a.y) * 0.15;
          a.bubble = emergency && a.data.code === 1 ? (lang === 'es' ? '¡PARADA ACTIVA!' : 'STOPPED!') : null;
          continue;
        }

        if (a.state === 'working') {
          a.timer -= 1;
          if (a.timer <= 0) {
            // Pick a dependency partner or teammate to collaborate with
            const candidates = sim.filter(
              (other) =>
                other.data.id !== a.data.id &&
                other.data.enabled &&
                other.state === 'working' &&
                (a.data.dependencies.includes(other.data.id) || other.data.department === a.data.department)
            );
            if (candidates.length > 0 && Math.random() < 0.45) {
              const partner = candidates[Math.floor(Math.random() * candidates.length)];
              a.state = 'walking_to_peer';
              a.partnerId = partner.data.id;
              a.targetX = partner.homeX + (partner.homeX > 500 ? -24 : 24);
              a.targetY = partner.homeY + 6;
              a.bubble = null;
            } else {
              const pool = lines[a.data.department] || ['Working...'];
              a.bubble = pool[Math.floor(Math.random() * pool.length)];
              a.timer = 45 + Math.floor(Math.random() * 55);
              setTimeout(() => {
                if (a.state === 'working') a.bubble = null;
              }, 2600);
            }
          }
        } else if (a.state === 'walking_to_peer' || a.state === 'walking_home') {
          const dx = a.targetX - a.x;
          const dy = a.targetY - a.y;
          const dist = Math.hypot(dx, dy);
          const speed = fpsMode === 15 ? 4.4 : 2.2;
          if (dist <= speed) {
            a.x = a.targetX;
            a.y = a.targetY;
            if (a.state === 'walking_to_peer') {
              a.state = 'chatting';
              a.timer = fpsMode === 15 ? 36 : 72;
              const pool = lines[a.data.department] || ['Syncing task'];
              const msg = pool[Math.floor(Math.random() * pool.length)];
              a.bubble = msg;
              const partner = sim.find((s) => s.data.id === a.partnerId);
              if (partner) {
                const pPool = lines[partner.data.department] || ['Copy that!'];
                partner.bubble = pPool[Math.floor(Math.random() * pPool.length)];
                setLiveFeed((prev) => [`${a.data.name} ↔ ${partner.data.name}: ${msg}`, ...prev].slice(0, 6));
              }
            } else {
              a.state = 'working';
              a.timer = 65 + Math.floor(Math.random() * 90);
              a.bubble = null;
            }
          } else {
            a.x += (dx / dist) * speed;
            a.y += (dy / dist) * speed;
          }
        } else if (a.state === 'chatting') {
          a.timer -= 1;
          if (a.timer <= 0) {
            const partner = sim.find((s) => s.data.id === a.partnerId);
            if (partner && partner.state === 'working') partner.bubble = null;
            a.partnerId = null;
            a.bubble = null;
            a.state = 'walking_home';
            a.targetX = a.homeX;
            a.targetY = a.homeY;
          }
        }
      }

      const canvas = canvasRef.current;
      if (!canvas) return;
      const ctx = canvas.getContext('2d');
      if (!ctx) return;

      // 1. Office floor & subtle grid
      ctx.fillStyle = '#090d16';
      ctx.fillRect(0, 0, 1040, 560);
      ctx.strokeStyle = 'rgba(148,163,184,0.06)';
      ctx.lineWidth = 1;
      for (let gx = 0; gx < 1040; gx += 32) {
        ctx.beginPath(); ctx.moveTo(gx, 0); ctx.lineTo(gx, 560); ctx.stroke();
      }
      for (let gy = 0; gy < 560; gy += 32) {
        ctx.beginPath(); ctx.moveTo(0, gy); ctx.lineTo(1040, gy); ctx.stroke();
      }

      // Main hallway carpet strip
      ctx.fillStyle = '#111827';
      ctx.fillRect(24, 200, 992, 28);
      ctx.fillStyle = 'rgba(6,182,212,0.18)';
      ctx.fillRect(24, 213, 992, 2);

      // 2. Department Rooms + Desks + Monitors
      ROOMS.forEach((r) => {
        ctx.fillStyle = '#111827';
        ctx.strokeStyle = r.accent + '66';
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.roundRect(r.x, r.y, r.w, r.h, 12);
        ctx.fill();
        ctx.stroke();

        // Room header bar
        ctx.fillStyle = r.accent + '22';
        ctx.fillRect(r.x + 2, r.y + 2, r.w - 4, 24);
        ctx.fillStyle = '#f8fafc';
        ctx.font = 'bold 11px Inter, sans-serif';
        ctx.fillText(lang === 'es' ? r.titleEs : r.titleEn, r.x + 10, r.y + 18);

        // Decorative office plant
        ctx.fillStyle = '#065f46';
        ctx.beginPath(); ctx.arc(r.x + r.w - 16, r.y + r.h - 14, 7, 0, Math.PI * 2); ctx.fill();
        ctx.fillStyle = '#10b981';
        ctx.beginPath(); ctx.arc(r.x + r.w - 18, r.y + r.h - 17, 4, 0, Math.PI * 2); ctx.fill();
      });

      // VektorLab Studio Wall Monitor in hallway bottom
      ctx.fillStyle = '#0f172a';
      ctx.strokeStyle = '#22d3ee';
      ctx.lineWidth = 1.5;
      ctx.beginPath(); ctx.roundRect(24, 504, 992, 42, 8); ctx.fill(); ctx.stroke();
      ctx.fillStyle = '#22d3ee';
      ctx.font = 'bold 12px Inter, sans-serif';
      const activeCount = sim.filter((s) => s.data.enabled).length;
      const latestProj = projects[0]?.title || 'VektorLab Ready';
      ctx.fillText(
        `VEKTORLAB LIVE STUDIO  •  ${activeCount}/37 Agents Online  •  Latest: ${latestProj}  •  ${emergency ? 'EMERGENCY STOP' : 'AUTONOMOUS OPERATIONS'}`,
        40,
        529
      );

      // 3. Desks for each agent
      sim.forEach((a) => {
        ctx.fillStyle = '#1e293b';
        ctx.fillRect(a.homeX - 16, a.homeY - 22, 32, 13);
        // Glowing monitor screen
        ctx.fillStyle = a.data.enabled && !emergency ? '#22d3ee' : '#475569';
        ctx.fillRect(a.homeX - 8, a.homeY - 20, 16, 4);
      });

      // 4. Draw connection lines for active chats
      sim.forEach((a) => {
        if (a.state === 'chatting' && a.partnerId) {
          const p = sim.find((s) => s.data.id === a.partnerId);
          if (p) {
            ctx.strokeStyle = 'rgba(34,211,238,0.45)';
            ctx.setLineDash([4, 4]);
            ctx.beginPath(); ctx.moveTo(a.x, a.y); ctx.lineTo(p.x, p.y); ctx.stroke();
            ctx.setLineDash([]);
          }
        }
      });

      // 5. Draw 37 cute game-style employee avatars
      sim.forEach((a) => {
        const bob = a.data.enabled && !emergency ? Math.sin(tickCount * 0.35 + a.bobOffset) * 1.6 : 0;
        const px = a.x;
        const py = a.y + bob;

        // Selection ring
        if (selectedId === a.data.id) {
          ctx.strokeStyle = '#facc15';
          ctx.lineWidth = 2;
          ctx.beginPath(); ctx.arc(px, py - 2, 16, 0, Math.PI * 2); ctx.stroke();
        }

        // Shadow
        ctx.fillStyle = 'rgba(0,0,0,0.45)';
        ctx.beginPath(); ctx.ellipse(px, a.y + 10, 9, 4, 0, 0, Math.PI * 2); ctx.fill();

        // Body / shirt
        ctx.fillStyle = a.data.enabled ? a.color : '#475569';
        ctx.beginPath(); ctx.roundRect(px - 8, py - 3, 16, 12, 4); ctx.fill();

        // Head
        ctx.fillStyle = '#fde68a';
        ctx.beginPath(); ctx.arc(px, py - 8, 6.5, 0, Math.PI * 2); ctx.fill();

        // Eyes
        ctx.fillStyle = '#0f172a';
        ctx.fillRect(px - 3, py - 9, 2, 2);
        ctx.fillRect(px + 1, py - 9, 2, 2);

        // Status LED
        ctx.fillStyle = emergency ? '#ef4444' : !a.data.enabled ? '#64748b' : a.state === 'chatting' ? '#f59e0b' : '#10b981';
        ctx.beginPath(); ctx.arc(px + 9, py - 12, 3, 0, Math.PI * 2); ctx.fill();

        // Agent code tag
        ctx.fillStyle = '#cbd5e1';
        ctx.font = '9px monospace';
        ctx.textAlign = 'center';
        ctx.fillText(`#${String(a.data.code).padStart(2, '0')}`, px, a.y + 20);
        ctx.textAlign = 'left';
      });

      // 6. Floating speech bubbles drawn on top so text never clips behind sprites
      sim.forEach((a) => {
        if (!a.bubble) return;
        ctx.font = '10px Inter, sans-serif';
        const tw = Math.min(200, ctx.measureText(a.bubble).width + 14);
        const bx = Math.max(8, Math.min(1032 - tw, a.x - tw / 2));
        const by = Math.max(8, a.y - 42);
        ctx.fillStyle = 'rgba(15,23,42,0.94)';
        ctx.strokeStyle = '#22d3ee';
        ctx.lineWidth = 1;
        ctx.beginPath(); ctx.roundRect(bx, by, tw, 20, 6); ctx.fill(); ctx.stroke();
        ctx.fillStyle = '#f8fafc';
        ctx.fillText(a.bubble.slice(0, 34), bx + 7, by + 13);
      });
    };

    rafId = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(rafId);
  }, [fpsMode, paused, emergency, lang, projects, selectedId]);

  function handleCanvasClick(e: React.MouseEvent<HTMLCanvasElement>) {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const cx = ((e.clientX - rect.left) / rect.width) * 1040;
    const cy = ((e.clientY - rect.top) / rect.height) * 560;
    let best: SimAgent | null = null;
    let bestD = 28;
    for (const a of simRef.current) {
      const d = Math.hypot(a.x - cx, a.y - cy);
      if (d < bestD) {
        bestD = d;
        best = a;
      }
    }
    setSelectedId(best ? best.data.id : null);
  }

  return (
    <div className="grid" style={{ gap: 14 }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
        <div>
          <h1 style={{ margin: 0, fontSize: 22 }}>
            {lang === 'es' ? 'Oficina Virtual HQ — 37 Empleados IA' : 'Virtual Office HQ — 37 AI Employees'}
          </h1>
          <div style={{ fontSize: 12, color: 'var(--muted)' }}>
            {lang === 'es'
              ? 'Simulación 2D ultraligera en tiempo real. Haz clic en cualquier empleado para inspeccionarlo.'
              : 'Ultra-lightweight real-time 2D simulation. Click any employee to inspect or toggle.'}
          </div>
        </div>
        <div style={{ display: 'flex', gap: 8 }}>
          <button className={`btn ${fpsMode === 15 ? 'btn-primary' : ''}`} onClick={() => setFpsMode(15)}>Eco (15 FPS)</button>
          <button className={`btn ${fpsMode === 30 ? 'btn-primary' : ''}`} onClick={() => setFpsMode(30)}>Smooth (30 FPS)</button>
          <button className="btn" onClick={() => setPaused(!paused)}>{paused ? 'Resume' : 'Pause'}</button>
        </div>
      </div>

      <div className="card" style={{ padding: 10, overflow: 'hidden' }}>
        <canvas
          ref={canvasRef}
          width={1040}
          height={560}
          onClick={handleCanvasClick}
          style={{ width: '100%', height: 'auto', display: 'block', borderRadius: 8, cursor: 'pointer' }}
        />
      </div>

      <div className="grid grid-2">
        <div className="card">
          <h4 style={{ marginTop: 0 }}>{lang === 'es' ? 'Conversaciones en Vivo' : 'Live Office Chatter'}</h4>
          {liveFeed.length === 0 ? (
            <div style={{ fontSize: 12, color: 'var(--muted)' }}>
              {lang === 'es' ? 'Esperando interacciones entre departamentos...' : 'Waiting for cross-department collaborations...'}
            </div>
          ) : (
            liveFeed.map((line, i) => (
              <div key={i} style={{ fontSize: 12, padding: '4px 0', borderBottom: '1px solid var(--border)' }}>{line}</div>
            ))
          )}
        </div>

        <div className="card">
          <h4 style={{ marginTop: 0 }}>{lang === 'es' ? 'Inspector de Empleado' : 'Employee Inspector'}</h4>
          {selectedAgent ? (
            <div style={{ fontSize: 13, display: 'flex', flexDirection: 'column', gap: 6 }}>
              <div><strong>#{String(selectedAgent.code).padStart(2, '0')} {selectedAgent.name}</strong> <span className="badge">{selectedAgent.department}</span></div>
              <div style={{ color: 'var(--muted)' }}>{selectedAgent.responsibility}</div>
              <div>Model: <code>{selectedAgent.assigned_model}</code> • Score: {(selectedAgent.performance_score * 100).toFixed(0)}% • Done: {selectedAgent.completed_tasks}</div>
              <div>
                <button className="btn btn-primary" onClick={() => onToggleAgent(selectedAgent.id, !selectedAgent.enabled)}>
                  {selectedAgent.enabled ? 'Disable Employee' : 'Enable Employee'}
                </button>
              </div>
            </div>
          ) : (
            <div style={{ fontSize: 12, color: 'var(--muted)' }}>
              {lang === 'es' ? 'Haz clic sobre cualquier personaje en la oficina.' : 'Click any character in the office canvas.'}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
