import React, { useEffect, useMemo, useRef, useState } from 'react';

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
  learnings?: any[];
  autonomy?: any;
  lang: 'en' | 'es';
  isVisible?: boolean;
  busyAction?: boolean;
  busyAutonomy?: boolean;
  busyProduce?: boolean;
  busyToggleId?: string | null;
  onToggleAgent: (id: string, enabled: boolean) => Promise<void>;
  onRunAutonomyNow?: () => Promise<void>;
  onProduceNow?: () => Promise<void>;
}

interface ZoneDef {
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

interface PrinterDef {
  id: 'printer-north' | 'printer-south';
  nameEs: string;
  nameEn: string;
  x: number;
  y: number;
  wingDepts: string[];
}

interface BinDef {
  id: string;
  nameEs: string;
  nameEn: string;
  x: number;
  y: number;
}

interface PrintedSheet {
  id: string;
  printerId: 'printer-north' | 'printer-south';
  title: string;
  author: string;
  department: string;
  createdAt: string;
  summary: string;
  content: string;
}

interface TrashNote {
  id: string;
  title: string;
  reason: string;
  timestamp: string;
}

interface SimAgent {
  data: AgentData;
  homeX: number;
  homeY: number;
  x: number;
  y: number;
  targetX: number;
  targetY: number;
  state: 'working' | 'walking_to_peer' | 'chatting' | 'walking_to_printer' | 'printing' | 'walking_home';
  timer: number;
  bubble: string | null;
  partnerId: string | null;
  partnerLabel: string | null;
  targetPrinterId: 'printer-north' | 'printer-south' | null;
  activityDetailEs: string;
  activityDetailEn: string;
  bobOffset: number;
  color: string;
}

const CANVAS_W = 1120;
const CANVAS_H = 620;

// Single continuous open-plan floor broken into glass-partitioned zones (north + south wings joined by central promenade)
const ZONES: ZoneDef[] = [
  { dept: 'Executive', titleEn: 'Executive Wing', titleEs: 'Ala Ejecutiva', x: 34, y: 54, w: 328, h: 196, accent: '#06B6D4', shirt: '#0891B2' },
  { dept: 'Strategy & Research', titleEn: 'Strategy & Research', titleEs: 'Estrategia e Investigación', x: 374, y: 54, w: 356, h: 196, accent: '#8B5CF6', shirt: '#7C3AED' },
  { dept: 'Creative', titleEn: 'Creative Studio', titleEs: 'Estudio Creativo', x: 742, y: 54, w: 344, h: 196, accent: '#EC4899', shirt: '#DB2777' },
  { dept: 'Audiovisual', titleEn: 'Audiovisual Studio', titleEs: 'Producción Audiovisual', x: 34, y: 314, w: 432, h: 244, accent: '#F59E0B', shirt: '#D97706' },
  { dept: 'Distribution', titleEn: 'Distribution Desk', titleEs: 'Distribución y Redes', x: 478, y: 314, w: 258, h: 244, accent: '#10B981', shirt: '#059669' },
  { dept: 'Intelligence & Quality', titleEn: 'Intelligence & QA', titleEs: 'Inteligencia y Calidad', x: 748, y: 314, w: 338, h: 244, accent: '#3B82F6', shirt: '#2563EB' },
];

const PRINTERS: PrinterDef[] = [
  {
    id: 'printer-north',
    nameEs: 'Impresora Norte (Guiones y Dirección)',
    nameEn: 'North Printer (Scripts & Executive)',
    x: 498,
    y: 280,
    wingDepts: ['Executive', 'Strategy & Research', 'Creative'],
  },
  {
    id: 'printer-south',
    nameEs: 'Impresora Sur (Producción y QA)',
    nameEn: 'South Printer (Production & QA)',
    x: 642,
    y: 280,
    wingDepts: ['Audiovisual', 'Distribution', 'Intelligence & Quality'],
  },
];

const BINS: BinDef[] = [
  { id: 'bin-nw', nameEs: 'Papelera Ejecutiva', nameEn: 'Executive Trash Bin', x: 342, y: 232 },
  { id: 'bin-ne', nameEs: 'Papelera Creativa', nameEn: 'Creative Trash Bin', x: 1064, y: 232 },
  { id: 'bin-sw', nameEs: 'Papelera Estudio', nameEn: 'Studio Trash Bin', x: 446, y: 538 },
  { id: 'bin-se', nameEs: 'Papelera Calidad', nameEn: 'QA Trash Bin', x: 1064, y: 538 },
];

const DEPT_ES: Record<string, string> = {
  Executive: 'Dirección Ejecutiva',
  'Strategy & Research': 'Estrategia e Investigación',
  Creative: 'Estudio Creativo',
  Audiovisual: 'Producción Audiovisual',
  Distribution: 'Distribución y Redes',
  'Intelligence & Quality': 'Inteligencia y Calidad',
};

const DIALOGUES_EN: Record<string, string[]> = {
  Executive: ['Aligning weekly OKRs', 'Mon-Wed budget looks optimal', 'Checking CR operational slot', 'All departments synchronized'],
  'Strategy & Research': ['Scanning visual science trends', 'Fact-checking data sources', 'Hook curiosity gap looks strong', 'Evaluating global retention'],
  Creative: ['Drafting Prisma & Nova scene', 'Tightening 3s visual hook', 'Updating storyboard parallax', 'Matching brand palette'],
  Audiovisual: ['Encoding 16:9 & 9:16 via GPU', 'Ducking music -12dB under voice', 'Syncing mobile safe-zone SRT', 'Zero clipping verified'],
  Distribution: ['Prepping Costa Rica schedule slot', 'Checking YouTube SEO metadata', 'Triaging community questions', 'Packaging draft bundle'],
  'Intelligence & Quality': ['QA rubric: 92/100 approved', 'Vector originality check passed', 'Running Wilson CI stats', 'Evaluating Challenger prompt'],
};

const DIALOGUES_ES: Record<string, string[]> = {
  Executive: ['Alineando metas semanales', 'Presupuesto Lun–Mié en orden', 'Revisando horario Costa Rica', 'Todos los deptos sincronizados'],
  'Strategy & Research': ['Analizando tendencias científicas', 'Verificando datos documentales', 'Hook visual con alta retención', 'Midiendo alcance internacional'],
  Creative: ['Escribiendo escena Prisma/Nova', 'Puliendo apertura de 3 seg', 'Ajustando planos del storyboard', 'Cuidando paleta de marca'],
  Audiovisual: ['Renderizando 16:9 y 9:16 en GPU', 'Aplicando ducking -12dB al audio', 'Sincronizando subtítulos SRT', 'Audio limpio sin saturación'],
  Distribution: ['Preparando ventana Costa Rica', 'Optimizando SEO y miniatura', 'Revisando comentarios seguros', 'Empaquetando borrador listo'],
  'Intelligence & Quality': ['Evaluación QA: 92/100 aprobado', 'Originalidad vectorial aprobada', 'Calculando intervalos Wilson', 'Evaluando mejora Challenger'],
};

const SKIN_TONES = ['#fbd3b3', '#f1c27d', '#e0ac69', '#c68642', '#8d5524'];
const HAIR_COLORS = ['#1e293b', '#451a03', '#78350f', '#0f172a', '#92400e', '#334155'];

export const VirtualOfficeHQ: React.FC<Props> = ({
  agents,
  dashboard,
  projects,
  learnings = [],
  autonomy,
  lang,
  isVisible = true,
  busyAction = false,
  busyAutonomy = false,
  busyProduce = false,
  busyToggleId = null,
  onToggleAgent,
  onRunAutonomyNow,
  onProduceNow,
}) => {
  const isAutonomyRunning = busyAutonomy || busyAction;
  const isProduceRunning = busyProduce;
  const [downloadedSheetId, setDownloadedSheetId] = useState<string | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const staticBgRef = useRef<HTMLCanvasElement | null>(null);
  const simRef = useRef<SimAgent[]>([]);
  const printFlashRef = useRef<Record<'printer-north' | 'printer-south', number>>({
    'printer-north': 0,
    'printer-south': 0,
  });

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [hoveredId, setHoveredId] = useState<string | null>(null);
  const [fpsMode, setFpsMode] = useState<15 | 30>(15);
  const [paused, setPaused] = useState(false);
  const [liveFeed, setLiveFeed] = useState<string[]>([]);

  const [activePrinterId, setActivePrinterId] = useState<'printer-north' | 'printer-south' | null>(null);
  const [selectedSheetId, setSelectedSheetId] = useState<string | null>(null);
  const [printedSheets, setPrintedSheets] = useState<PrintedSheet[]>([]);

  const [activeBinId, setActiveBinId] = useState<string | null>(null);
  const [trashNotes, setTrashNotes] = useState<TrashNote[]>(() => [
    {
      id: 'tr-1',
      title: 'Borrador Hook #04 descartado (duración > 5.2s)',
      reason: 'Especialista en hooks rechazó apertura lenta antes de compilar storyboard',
      timestamp: new Date().toLocaleTimeString(),
    },
    {
      id: 'tr-2',
      title: 'Toma de audio v1 con eco leve',
      reason: 'Director de voz reemplazó pista normalizada a -14 LUFS',
      timestamp: new Date().toLocaleTimeString(),
    },
  ]);

  const emergency = Boolean(dashboard?.emergency_stop);
  const selectedAgent = agents.find((a) => a.id === selectedId) || null;
  const selectedSim = simRef.current.find((s) => s.data.id === selectedId) || null;

  // Seed real printed sheets from actual projects & learnings so printers store genuine enterprise info
  useEffect(() => {
    setPrintedSheets((prev) => {
      const existingIds = new Set(prev.map((s) => s.id));
      const seeded: PrintedSheet[] = [...prev];

      projects.slice(0, 6).forEach((p: any, idx: number) => {
        const sid = `proj-sheet-${p.id}`;
        if (!existingIds.has(sid)) {
          existingIds.add(sid);
          const scenes = Array.isArray(p.storyboard) ? p.storyboard : [];
          const bodyLines = scenes
            .map((sc: any) => `Escena ${sc.index} (${sc.duration_sec}s | ${sc.camera_motion}): ${sc.narration}`)
            .join('\n');
          seeded.unshift({
            id: sid,
            printerId: idx % 2 === 0 ? 'printer-north' : 'printer-south',
            title: `Guion y Escaleta: ${p.title}`,
            author: '#12 Guionista / #23 Editor Audiovisual',
            department: 'Estudio Creativo',
            createdAt: p.created_at || new Date().toISOString(),
            summary: `Nicho: ${p.niche} | Potencial viral estimado: ${Math.round(p.viral_prediction_score || 0)}% | Estado: ${p.status}`,
            content:
              `PROYECTO: ${p.title}\nID: ${p.id}\nMARCA: PrismaOculto\nPILAR: ${p.pillar}\nPOTENCIAL PREDICTIVO INTERNO: ${p.viral_prediction_score}%\n\nGUION Y ESCENAS:\n${bodyLines || JSON.stringify(p.script, null, 2)}`,
          });
        }
      });

      learnings.slice(0, 5).forEach((l: any) => {
        const sid = `learn-sheet-${l.id}`;
        if (!existingIds.has(sid)) {
          existingIds.add(sid);
          const lTitle = l.title || l.category || 'Aprendizaje';
          const lRule = l.rule_text || l.summary || '';
          const lOrigin = l.origin || l.source || 'sistema';
          seeded.push({
            id: sid,
            printerId: 'printer-south',
            title: `Memoria Aprendida: ${lTitle}`,
            author: '#36 Supervisor de Aprendizaje',
            department: 'Inteligencia y Calidad',
            createdAt: l.created_at || new Date().toISOString(),
            summary: `Confianza: ${Math.round((l.confidence || 0) * 100)}% • ${String(lRule).slice(0, 90)}`,
            content: `TÍTULO: ${lTitle}\nNIVEL: ${l.tier || 'memory'}\nCATEGORÍA: ${l.category}\nORIGEN: ${lOrigin}\nCONFIANZA: ${(Number(l.confidence || 0) * 100).toFixed(1)}%\nREGLA: ${lRule}\nEVIDENCIA: ${l.evidence || ''}`,
          });
        }
      });

      if (seeded.length === 0 && dashboard) {
        seeded.push({
          id: 'brief-daily-0',
          printerId: 'printer-north',
          title: 'Acta Operativa Semanal — Orivon / PrismaOculto',
          author: '#01 CEO & #02 COO',
          department: 'Dirección Ejecutiva',
          createdAt: new Date().toISOString(),
          summary: `${dashboard.agents_active}/${dashboard.agents_total} agentes activos • Zona: America/Costa_Rica`,
          content: `ACTA EJECUTIVA ORIVON\nMarca Audiovisual: PrismaOculto (${dashboard.niche})\nAgentes Activos: ${dashboard.agents_active}/${dashboard.agents_total}\nProyectos: ${dashboard.projects_count}\nPublicaciones Programadas: ${dashboard.scheduled_posts_count}\nVentana Costa Rica: ${dashboard?.cadence?.operational_phase || 'Activa'}`,
        });
      }

      return seeded.slice(0, 30);
    });
  }, [projects, learnings, dashboard]);

  // Compute desk slots across 6 connected zones inside a single unified floorplan
  const deskSlots = useMemo(() => {
    const byDept = new Map<string, AgentData[]>();
    agents.forEach((a) => {
      const list = byDept.get(a.department) || [];
      list.push(a);
      byDept.set(a.department, list);
    });

    const slots: Array<{ agent: AgentData; zone: ZoneDef; hx: number; hy: number }> = [];
    ZONES.forEach((zone) => {
      const deptAgents = byDept.get(zone.dept) || [];
      const cols = zone.w > 390 ? 3 : zone.w > 300 ? 3 : 2;
      const rows = Math.max(1, Math.ceil(deptAgents.length / cols));
      const padX = 56;
      const usableW = zone.w - padX * 2;
      const stepX = cols > 1 ? Math.floor(usableW / (cols - 1)) : 0;
      const topOffset = rows >= 3 ? 66 : 74;
      const stepY = rows >= 3 ? 60 : 70;

      deptAgents.forEach((ag, idx) => {
        const col = idx % cols;
        const row = Math.floor(idx / cols);
        const hx = zone.x + padX + col * stepX;
        const hy = zone.y + topOffset + row * stepY;
        slots.push({ agent: ag, zone, hx, hy });
      });
    });
    return slots;
  }, [agents]);

  // Sync simulation agents when slots change
  useEffect(() => {
    const prevMap = new Map(simRef.current.map((s) => [s.data.id, s]));
    const nextSim: SimAgent[] = deskSlots.map(({ agent, zone, hx, hy }, idx) => {
      const prev = prevMap.get(agent.id);
      if (prev) {
        prev.data = agent;
        prev.homeX = hx;
        prev.homeY = hy;
        return prev;
      }
      return {
        data: agent,
        homeX: hx,
        homeY: hy,
        x: hx,
        y: hy,
        targetX: hx,
        targetY: hy,
        state: 'working',
        timer: 35 + ((idx * 19) % 95),
        bubble: null,
        partnerId: null,
        partnerLabel: null,
        targetPrinterId: null,
        activityDetailEs: `Trabajando en su escritorio: ${agent.responsibility}`,
        activityDetailEn: `Working at desk: ${agent.responsibility}`,
        bobOffset: idx * 0.65,
        color: zone.shirt,
      };
    });
    simRef.current = nextSim;
  }, [deskSlots]);

  // Build cached offscreen static office floorplan (zero per-frame redraw overhead for architecture/desks/furniture)
  useEffect(() => {
    const off = document.createElement('canvas');
    off.width = CANVAS_W;
    off.height = CANVAS_H;
    const octx = off.getContext('2d');
    if (!octx) return;

    // 1. Outer architectural shell (single unified office room)
    octx.fillStyle = '#070b14';
    octx.fillRect(0, 0, CANVAS_W, CANVAS_H);

    // Main continuous floor (warm slate wood-tile finish inside outer perimeter wall)
    octx.fillStyle = '#111827';
    octx.strokeStyle = '#334155';
    octx.lineWidth = 4;
    octx.beginPath();
    octx.roundRect(18, 28, CANVAS_W - 36, CANVAS_H - 94, 14);
    octx.fill();
    octx.stroke();

    // Subtle floor parquet / acoustic carpet planks
    octx.strokeStyle = 'rgba(148,163,184,0.05)';
    octx.lineWidth = 1;
    for (let x = 36; x < CANVAS_W - 24; x += 36) {
      octx.beginPath();
      octx.moveTo(x, 30);
      octx.lineTo(x, CANVAS_H - 68);
      octx.stroke();
    }
    for (let y = 44; y < CANVAS_H - 68; y += 36) {
      octx.beginPath();
      octx.moveTo(20, y);
      octx.lineTo(CANVAS_W - 20, y);
      octx.stroke();
    }

    // Panoramic glass skyline windows along top wall
    for (let wx = 44; wx < CANVAS_W - 90; wx += 108) {
      const grad = octx.createLinearGradient(wx, 14, wx, 34);
      grad.addColorStop(0, '#0ea5e955');
      grad.addColorStop(1, '#1e293b');
      octx.fillStyle = grad;
      octx.fillRect(wx, 18, 88, 14);
      octx.strokeStyle = '#38bdf8';
      octx.lineWidth = 1;
      octx.strokeRect(wx, 18, 88, 14);
    }

    // Central open-plan promenade & collaborative lounge rug
    octx.fillStyle = '#182235';
    octx.fillRect(30, 256, CANVAS_W - 60, 52);
    // Dashed architectural walkway line
    octx.strokeStyle = 'rgba(34,211,238,0.18)';
    octx.setLineDash([8, 6]);
    octx.beginPath();
    octx.moveTo(42, 282);
    octx.lineTo(CANVAS_W - 42, 282);
    octx.stroke();
    octx.setLineDash([]);

    // Central shared briefing table & coffee bar in promenade center
    octx.fillStyle = '#1e293b';
    octx.strokeStyle = '#475569';
    octx.lineWidth = 1.5;
    octx.beginPath();
    octx.roundRect(140, 265, 130, 34, 10);
    octx.fill();
    octx.stroke();
    octx.fillStyle = '#38bdf8';
    octx.font = 'bold 9px Inter, sans-serif';
    octx.textAlign = 'center';
    octx.fillText(lang === 'es' ? 'MESA DE REUNIÓN' : 'BRIEFING TABLE', 205, 285);

    // Coffee station on right side of promenade
    octx.fillStyle = '#292524';
    octx.strokeStyle = '#78716c';
    octx.beginPath();
    octx.roundRect(850, 265, 118, 34, 8);
    octx.fill();
    octx.stroke();
    octx.fillStyle = '#fbbf24';
    octx.fillText(lang === 'es' ? 'ZONA CAFÉ & RELAX' : 'COFFEE LOUNGE', 909, 285);
    octx.textAlign = 'left';

    // 2. Open-plan low glass zone partitions (NOT isolated closed rooms)
    ZONES.forEach((z) => {
      // Soft tinted zone rug
      octx.fillStyle = z.accent + '0f';
      octx.beginPath();
      octx.roundRect(z.x, z.y, z.w, z.h, 8);
      octx.fill();

      // Low frosted glass divider lines with open walkways
      octx.strokeStyle = z.accent + '55';
      octx.lineWidth = 2;
      // Top-left L corner + header rail
      octx.beginPath();
      octx.moveTo(z.x, z.y + z.h * 0.45);
      octx.lineTo(z.x, z.y + 8);
      octx.lineTo(z.x + z.w * 0.72, z.y + 8);
      octx.stroke();

      // Zone floor plaque
      octx.fillStyle = z.accent + '28';
      octx.beginPath();
      octx.roundRect(z.x + 8, z.y + 8, 178, 20, 6);
      octx.fill();
      octx.fillStyle = '#f1f5f9';
      octx.font = 'bold 10.5px Inter, sans-serif';
      octx.fillText(lang === 'es' ? z.titleEs : z.titleEn, z.x + 15, z.y + 21);

      // Corner indoor potted plant
      octx.fillStyle = '#14532d';
      octx.beginPath();
      octx.arc(z.x + z.w - 16, z.y + 18, 8, 0, Math.PI * 2);
      octx.fill();
      octx.fillStyle = '#22c55e';
      octx.beginPath();
      octx.arc(z.x + z.w - 18, z.y + 15, 4.5, 0, Math.PI * 2);
      octx.fill();
    });

    // 3. Detailed workstations (ergonomic chair, desk surface, keyboard, coffee mug)
    deskSlots.forEach(({ hx, hy, zone }) => {
      // Ergonomic swivel chair under employee
      octx.fillStyle = '#0f172a';
      octx.strokeStyle = '#475569';
      octx.lineWidth = 1;
      octx.beginPath();
      octx.roundRect(hx - 10, hy - 3, 20, 14, 5);
      octx.fill();
      octx.stroke();

      // Architectural desk top (oak/graphite border)
      octx.fillStyle = '#273549';
      octx.strokeStyle = '#64748b';
      octx.lineWidth = 1.2;
      octx.beginPath();
      octx.roundRect(hx - 23, hy - 28, 46, 17, 4);
      octx.fill();
      octx.stroke();

      // Front wooden accent strip
      octx.fillStyle = zone.accent + '88';
      octx.fillRect(hx - 21, hy - 13, 42, 2);

      // Keyboard & mousepad
      octx.fillStyle = '#0f172a';
      octx.fillRect(hx - 9, hy - 18, 14, 4);
      octx.fillStyle = '#334155';
      octx.fillRect(hx + 8, hy - 18, 6, 4);

      // Coffee mug
      octx.fillStyle = '#e2e8f0';
      octx.beginPath();
      octx.arc(hx - 17, hy - 20, 2.5, 0, Math.PI * 2);
      octx.fill();
    });

    // 4. Static shells of Multifunction Office Printers
    PRINTERS.forEach((pr) => {
      octx.fillStyle = '#334155';
      octx.strokeStyle = '#94a3b8';
      octx.lineWidth = 1.5;
      octx.beginPath();
      octx.roundRect(pr.x - 22, pr.y - 16, 44, 30, 5);
      octx.fill();
      octx.stroke();

      // Top scanner lid
      octx.fillStyle = '#1e293b';
      octx.fillRect(pr.x - 16, pr.y - 12, 32, 14);
      // Output tray
      octx.fillStyle = '#0f172a';
      octx.fillRect(pr.x - 12, pr.y + 4, 24, 7);

      octx.fillStyle = '#cbd5e1';
      octx.font = 'bold 8.5px Inter, sans-serif';
      octx.textAlign = 'center';
      octx.fillText(
        pr.id === 'printer-north'
          ? lang === 'es' ? 'IMPRESORA N.' : 'NORTH PRINTER'
          : lang === 'es' ? 'IMPRESORA S.' : 'SOUTH PRINTER',
        pr.x,
        pr.y + 24
      );
      octx.textAlign = 'left';
    });

    // 5. Office Trash Bins (`Papelera`)
    BINS.forEach((b) => {
      octx.fillStyle = '#1e293b';
      octx.strokeStyle = '#64748b';
      octx.lineWidth = 1.4;
      octx.beginPath();
      octx.arc(b.x, b.y, 9, 0, Math.PI * 2);
      octx.fill();
      octx.stroke();
      octx.fillStyle = '#020617';
      octx.beginPath();
      octx.arc(b.x, b.y, 6, 0, Math.PI * 2);
      octx.fill();
      // Paper scrap icon inside bin
      octx.fillStyle = '#cbd5e1';
      octx.fillRect(b.x - 3, b.y - 2, 4, 4);
      octx.fillStyle = '#94a3b8';
      octx.font = '8px Inter, sans-serif';
      octx.textAlign = 'center';
      octx.fillText(lang === 'es' ? 'Papelera' : 'Bin', b.x, b.y + 17);
      octx.textAlign = 'left';
    });

    staticBgRef.current = off;
  }, [deskSlots, lang]);

  // Keep logical background progression alive while user visits other tabs (zero canvas draw cost!)
  useEffect(() => {
    if (isVisible || paused || emergency) return;
    const id = window.setInterval(() => {
      const sim = simRef.current;
      const lines = lang === 'es' ? DIALOGUES_ES : DIALOGUES_EN;
      for (let i = 0; i < sim.length; i++) {
        const a = sim[i];
        if (!a.data.enabled) continue;
        if (a.state === 'working') {
          a.timer -= 15;
          if (a.timer <= 0) {
            const pool = lines[a.data.department] || ['Working...'];
            const phrase = pool[Math.floor(Math.random() * pool.length)];
            a.activityDetailEs = `En escritorio: ${phrase}`;
            a.activityDetailEn = `At desk: ${phrase}`;
            a.timer = 45 + Math.floor(Math.random() * 55);
          }
        } else if (a.state === 'walking_to_peer' || a.state === 'walking_to_printer' || a.state === 'walking_home') {
          a.x = a.targetX;
          a.y = a.targetY;
          if (a.state === 'walking_home') {
            a.state = 'working';
            a.timer = 50;
          } else {
            a.state = 'walking_home';
            a.targetX = a.homeX;
            a.targetY = a.homeY;
          }
        } else {
          a.state = 'walking_home';
          a.targetX = a.homeX;
          a.targetY = a.homeY;
          a.bubble = null;
        }
      }
    }, 2500);
    return () => window.clearInterval(id);
  }, [isVisible, paused, emergency, lang]);

  // Low-CPU 2D animation loop (15 or 30 FPS, pauses when tab hidden or on another view)
  useEffect(() => {
    if (!isVisible) return;
    let rafId = 0;
    let lastDraw = 0;
    let tickCount = 0;

    const frame = (now: number) => {
      rafId = requestAnimationFrame(frame);
      if (document.hidden || paused || !isVisible) return;
      const intervalMs = 1000 / fpsMode;
      if (now - lastDraw < intervalMs) return;
      lastDraw = now;
      tickCount += 1;

      const sim = simRef.current;
      const lines = lang === 'es' ? DIALOGUES_ES : DIALOGUES_EN;

      for (let i = 0; i < sim.length; i++) {
        const a = sim[i];
        if (!a.data.enabled || emergency) {
          a.state = 'working';
          a.x += (a.homeX - a.x) * 0.16;
          a.y += (a.homeY - a.y) * 0.16;
          a.activityDetailEs = emergency
            ? 'Suspendido por Parada de Emergencia Global'
            : 'Empleado desactivado por el propietario';
          a.activityDetailEn = emergency
            ? 'Halted by Global Emergency Stop'
            : 'Employee disabled by owner';
          a.bubble = emergency && a.data.code === 1 ? (lang === 'es' ? '¡PARADA ACTIVA!' : 'STOPPED!') : null;
          continue;
        }

        if (a.state === 'working') {
          a.timer -= 1;
          a.activityDetailEs = `En su escritorio: ${a.data.responsibility}`;
          a.activityDetailEn = `At desk: ${a.data.responsibility}`;
          if (a.timer <= 0) {
            const roll = Math.random();
            if (roll < 0.22) {
              // Walk to department wing printer to print real info sheet
              const pr =
                PRINTERS.find((p) => p.wingDepts.includes(a.data.department)) || PRINTERS[0];
              a.state = 'walking_to_printer';
              a.targetPrinterId = pr.id;
              a.targetX = pr.x + (Math.random() > 0.5 ? -26 : 26);
              a.targetY = pr.y + 8;
              a.bubble = null;
              a.activityDetailEs = `Caminando hacia ${pr.nameEs} para imprimir informe`;
              a.activityDetailEn = `Walking to ${pr.nameEn} to print brief`;
            } else {
              const candidates = sim.filter(
                (other) =>
                  other.data.id !== a.data.id &&
                  other.data.enabled &&
                  other.state === 'working' &&
                  (a.data.dependencies.includes(other.data.id) || other.data.department === a.data.department)
              );
              if (candidates.length > 0 && roll < 0.58) {
                const partner = candidates[Math.floor(Math.random() * candidates.length)];
                a.state = 'walking_to_peer';
                a.partnerId = partner.data.id;
                a.partnerLabel = `#${String(partner.data.code).padStart(2, '0')} ${partner.data.name}`;
                a.targetX = partner.homeX + (partner.homeX > 560 ? -26 : 26);
                a.targetY = partner.homeY + 6;
                a.bubble = null;
                a.activityDetailEs = `Caminando hacia ${a.partnerLabel} para coordinar tarea`;
                a.activityDetailEn = `Walking to ${a.partnerLabel} to collaborate`;
              } else {
                const pool = lines[a.data.department] || ['Working...'];
                const phrase = pool[Math.floor(Math.random() * pool.length)];
                a.bubble = phrase;
                a.activityDetailEs = `En escritorio: ${phrase}`;
                a.activityDetailEn = `At desk: ${phrase}`;
                a.timer = 48 + Math.floor(Math.random() * 60);
                setTimeout(() => {
                  if (a.state === 'working') a.bubble = null;
                }, 2600);
              }
            }
          }
        } else if (
          a.state === 'walking_to_peer' ||
          a.state === 'walking_to_printer' ||
          a.state === 'walking_home'
        ) {
          const dx = a.targetX - a.x;
          const dy = a.targetY - a.y;
          const dist = Math.hypot(dx, dy);
          const speed = fpsMode === 15 ? 4.8 : 2.4;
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
              a.activityDetailEs = `Conversando con ${a.partnerLabel || 'compañero'}: "${msg}"`;
              a.activityDetailEn = `Syncing with ${a.partnerLabel || 'peer'}: "${msg}"`;
              if (partner) {
                const pPool = lines[partner.data.department] || ['Copy that!'];
                partner.bubble = pPool[Math.floor(Math.random() * pPool.length)];
                setLiveFeed((prev) =>
                  [`#${String(a.data.code).padStart(2, '0')} ${a.data.name} ↔ ${partner.data.name}: ${msg}`, ...prev].slice(0, 6)
                );
              }
            } else if (a.state === 'walking_to_printer') {
              a.state = 'printing';
              a.timer = fpsMode === 15 ? 24 : 48;
              const pid = a.targetPrinterId || 'printer-north';
              printFlashRef.current[pid] = 28;
              const topic = projects[0]?.title || 'PrismaOculto Visual Science';
              const sheetTitle =
                lang === 'es'
                  ? `Reporte #${String(a.data.code).padStart(2, '0')} (${a.data.name})`
                  : `Report #${String(a.data.code).padStart(2, '0')} (${a.data.name})`;
              const deptEs = DEPT_ES[a.data.department] || a.data.department;
              a.bubble = lang === 'es' ? 'Imprimiendo hoja...' : 'Printing sheet...';
              a.activityDetailEs = `Imprimiendo documento operativo en ${pid === 'printer-north' ? 'Impresora Norte' : 'Impresora Sur'}`;
              a.activityDetailEn = `Printing operational sheet at ${pid}`;
              const newSheet: PrintedSheet = {
                id: `sheet-${Date.now()}-${a.data.code}`,
                printerId: pid,
                title: sheetTitle,
                author: `#${String(a.data.code).padStart(2, '0')} ${a.data.name}`,
                department: deptEs,
                createdAt: new Date().toLocaleTimeString(),
                summary: `${deptEs} • Proyecto: ${topic}`,
                content:
                  `DOCUMENTO IMPRESO POR AGENTE ORIVON\n` +
                  `Empleado: #${String(a.data.code).padStart(2, '0')} ${a.data.name}\n` +
                  `Departamento: ${deptEs}\n` +
                  `Modelo asignado: ${a.data.assigned_model}\n` +
                  `Responsabilidad: ${a.data.responsibility}\n` +
                  `Producción en curso: ${topic}\n` +
                  `Rendimiento: ${(a.data.performance_score * 100).toFixed(0)}% | Tareas completadas: ${a.data.completed_tasks}\n` +
                  `Hora de impresión: ${new Date().toLocaleString()}`,
              };
              setPrintedSheets((prev) => [newSheet, ...prev].slice(0, 28));
              setLiveFeed((prev) =>
                [`🖨️ #${String(a.data.code).padStart(2, '0')} ${a.data.name} imprimió "${sheetTitle}"`, ...prev].slice(0, 6)
              );
            } else {
              a.state = 'working';
              a.timer = 65 + Math.floor(Math.random() * 90);
              a.bubble = null;
              a.activityDetailEs = `En su escritorio: ${a.data.responsibility}`;
              a.activityDetailEn = `At desk: ${a.data.responsibility}`;
            }
          } else {
            a.x += (dx / dist) * speed;
            a.y += (dy / dist) * speed;
          }
        } else if (a.state === 'chatting' || a.state === 'printing') {
          a.timer -= 1;
          if (a.timer <= 0) {
            if (a.state === 'chatting') {
              const partner = sim.find((s) => s.data.id === a.partnerId);
              if (partner && partner.state === 'working') partner.bubble = null;
              a.partnerId = null;
              a.partnerLabel = null;
            }
            a.targetPrinterId = null;
            a.bubble = null;
            a.state = 'walking_home';
            a.targetX = a.homeX;
            a.targetY = a.homeY;
            a.activityDetailEs = 'Regresando a su escritorio';
            a.activityDetailEn = 'Returning to workstation';
          }
        }
      }

      const canvas = canvasRef.current;
      const bg = staticBgRef.current;
      if (!canvas || !bg) return;
      const ctx = canvas.getContext('2d');
      if (!ctx) return;

      // Blit static pre-rendered office background
      ctx.drawImage(bg, 0, 0);

      // Dynamic Glowing Desk Monitors + animated mini waveforms when working
      sim.forEach((a) => {
        const active = a.data.enabled && !emergency;
        ctx.fillStyle = active ? '#0c4a6e' : '#334155';
        ctx.fillRect(a.homeX - 11, a.homeY - 26, 22, 6);
        if (active) {
          ctx.fillStyle = a.state === 'working' ? '#22d3ee' : '#38bdf8';
          const barW = 4 + ((tickCount + a.data.code) % 3) * 2;
          ctx.fillRect(a.homeX - 9, a.homeY - 25, barW, 2);
          ctx.fillStyle = '#a855f7';
          ctx.fillRect(a.homeX + 1, a.homeY - 24, 6, 2);
        }
      });

      // Dynamic Printer LEDs & emerging paper sheet animation
      PRINTERS.forEach((pr) => {
        const flash = printFlashRef.current[pr.id] || 0;
        if (flash > 0) printFlashRef.current[pr.id] = flash - 1;
        // LED
        ctx.fillStyle = flash > 0 ? '#f59e0b' : '#10b981';
        ctx.beginPath();
        ctx.arc(pr.x + 14, pr.y - 9, 2.5, 0, Math.PI * 2);
        ctx.fill();
        // Paper sheet sticking out when recently printed
        if (flash > 0 || activePrinterId === pr.id) {
          ctx.fillStyle = '#f8fafc';
          ctx.fillRect(pr.x - 8, pr.y + 5, 16, flash > 0 ? 9 : 6);
          ctx.fillStyle = '#38bdf8';
          ctx.fillRect(pr.x - 6, pr.y + 7, 10, 1.5);
          ctx.fillRect(pr.x - 6, pr.y + 10, 8, 1.5);
        }
        if (activePrinterId === pr.id) {
          ctx.strokeStyle = '#facc15';
          ctx.lineWidth = 2;
          ctx.strokeRect(pr.x - 24, pr.y - 18, 48, 34);
        }
      });

      // Highlight selected Trash Bin if clicked
      BINS.forEach((b) => {
        if (activeBinId === b.id) {
          ctx.strokeStyle = '#facc15';
          ctx.lineWidth = 2;
          ctx.beginPath();
          ctx.arc(b.x, b.y, 12, 0, Math.PI * 2);
          ctx.stroke();
        }
      });

      // Connection dashed lines for chatting collaborators
      sim.forEach((a) => {
        if (a.state === 'chatting' && a.partnerId) {
          const p = sim.find((s) => s.data.id === a.partnerId);
          if (p) {
            ctx.strokeStyle = 'rgba(34,211,238,0.5)';
            ctx.setLineDash([4, 4]);
            ctx.beginPath();
            ctx.moveTo(a.x, a.y);
            ctx.lineTo(p.x, p.y);
            ctx.stroke();
            ctx.setLineDash([]);
          }
        }
      });

      // Detailed Character Sprites (legs, suit/shirt, collar/accessories, skin, hair, eyes, status LED)
      sim.forEach((a) => {
        const walking =
          a.state === 'walking_to_peer' || a.state === 'walking_to_printer' || a.state === 'walking_home';
        const active = a.data.enabled && !emergency;
        const bob = active ? Math.sin(tickCount * 0.4 + a.bobOffset) * (walking ? 2.1 : 1.1) : 0;
        const px = a.x;
        const py = a.y + bob;
        const stride = walking ? Math.sin(tickCount * 0.9 + a.bobOffset) * 3 : 0;

        // Selection or hover aura
        if (selectedId === a.data.id || hoveredId === a.data.id) {
          ctx.strokeStyle = selectedId === a.data.id ? '#facc15' : 'rgba(56,189,248,0.8)';
          ctx.lineWidth = selectedId === a.data.id ? 2.2 : 1.5;
          ctx.beginPath();
          ctx.arc(px, py - 2, 18, 0, Math.PI * 2);
          ctx.stroke();
        }

        // Shadow
        ctx.fillStyle = 'rgba(0,0,0,0.45)';
        ctx.beginPath();
        ctx.ellipse(px, a.y + 11, 9, 3.6, 0, 0, Math.PI * 2);
        ctx.fill();

        // Walking legs
        ctx.fillStyle = '#0f172a';
        ctx.fillRect(px - 5, py + 7 + stride * 0.4, 4, 5);
        ctx.fillRect(px + 1, py + 7 - stride * 0.4, 4, 5);

        // Torso / uniform by department
        ctx.fillStyle = a.data.enabled ? a.color : '#475569';
        ctx.beginPath();
        ctx.roundRect(px - 8.5, py - 4, 17, 13, 4.5);
        ctx.fill();

        // Typing arms forward when seated at desk
        if (a.state === 'working' && active) {
          const tap = ((tickCount + a.data.code) % 4) < 2 ? -1 : 1;
          ctx.fillStyle = a.color;
          ctx.fillRect(px - 9, py - 5 + tap, 3, 5);
          ctx.fillRect(px + 6, py - 5 - tap, 3, 5);
        }

        // Executive collar tie OR Audiovisual headphones/badge detail
        if (a.data.department === 'Executive') {
          ctx.fillStyle = '#f8fafc';
          ctx.fillRect(px - 2, py - 3, 4, 3);
          ctx.fillStyle = '#ef4444';
          ctx.fillRect(px - 1, py, 2, 6);
        } else if (a.data.department === 'Audiovisual') {
          ctx.strokeStyle = '#f8fafc';
          ctx.lineWidth = 1.6;
          ctx.beginPath();
          ctx.arc(px, py - 10, 7.2, Math.PI, 0);
          ctx.stroke();
        } else if (a.data.department === 'Intelligence & Quality') {
          // Badge on chest
          ctx.fillStyle = '#93c5fd';
          ctx.fillRect(px + 2, py - 1, 4, 3);
        }

        // Head with deterministic skin tone
        const skin = SKIN_TONES[a.data.code % SKIN_TONES.length];
        ctx.fillStyle = skin;
        ctx.beginPath();
        ctx.arc(px, py - 9.5, 6.2, 0, Math.PI * 2);
        ctx.fill();

        // Hair cap
        const hair = HAIR_COLORS[a.data.code % HAIR_COLORS.length];
        ctx.fillStyle = hair;
        ctx.beginPath();
        ctx.arc(px, py - 11.5, 6.1, Math.PI * 1.05, Math.PI * 1.95);
        ctx.fill();

        // Eyes (+ glasses for Intelligence & QA)
        ctx.fillStyle = '#0f172a';
        ctx.fillRect(px - 2.8, py - 10, 1.8, 1.8);
        ctx.fillRect(px + 1.2, py - 10, 1.8, 1.8);
        if (a.data.department === 'Intelligence & Quality') {
          ctx.strokeStyle = '#e2e8f0';
          ctx.lineWidth = 0.8;
          ctx.strokeRect(px - 3.6, py - 10.8, 3.2, 2.6);
          ctx.strokeRect(px + 0.5, py - 10.8, 3.2, 2.6);
        }

        // Status LED
        ctx.fillStyle = emergency
          ? '#ef4444'
          : !a.data.enabled
          ? '#64748b'
          : a.state === 'printing'
          ? '#a855f7'
          : a.state === 'chatting'
          ? '#f59e0b'
          : '#10b981';
        ctx.beginPath();
        ctx.arc(px + 9.5, py - 13, 2.7, 0, Math.PI * 2);
        ctx.fill();

        // Code tag pill
        ctx.fillStyle = 'rgba(15,23,42,0.78)';
        ctx.fillRect(px - 11, a.y + 13, 22, 10);
        ctx.fillStyle = '#e2e8f0';
        ctx.font = 'bold 8.5px monospace';
        ctx.textAlign = 'center';
        ctx.fillText(`#${String(a.data.code).padStart(2, '0')}`, px, a.y + 21);
        ctx.textAlign = 'left';
      });

      // Bottom Studio Telemetry Strip
      ctx.fillStyle = '#0f172a';
      ctx.strokeStyle = '#22d3ee';
      ctx.lineWidth = 1.4;
      ctx.beginPath();
      ctx.roundRect(18, CANVAS_H - 54, CANVAS_W - 36, 38, 8);
      ctx.fill();
      ctx.stroke();
      ctx.fillStyle = '#22d3ee';
      ctx.font = 'bold 11.5px Inter, sans-serif';
      const activeCount = sim.filter((s) => s.data.enabled).length;
      const latestProj = projects[0]?.title || (lang === 'es' ? 'PrismaOculto Listo para Operar' : 'PrismaOculto Ready');
      const bannerTxt =
        lang === 'es'
          ? `PRISMAOCULTO SALA ÚNICA EN VIVO  •  ${activeCount}/37 Empleados Activos  •  Hojas impresas: ${printedSheets.length}  •  Último: ${latestProj}  •  ${emergency ? 'PARADA DE EMERGENCIA' : 'OPERACIÓN LISTA'}`
          : `PRISMAOCULTO LIVE OPEN FLOOR  •  ${activeCount}/37 Agents Online  •  Printed Sheets: ${printedSheets.length}  •  Latest: ${latestProj}  •  ${emergency ? 'EMERGENCY STOP' : 'READY'}`;
      ctx.fillText(bannerTxt.slice(0, 125), 34, CANVAS_H - 31);

      // Speech bubbles rendered on top
      sim.forEach((a) => {
        if (!a.bubble) return;
        ctx.font = '10px Inter, sans-serif';
        const tw = Math.min(210, ctx.measureText(a.bubble).width + 14);
        const bx = Math.max(10, Math.min(CANVAS_W - 10 - tw, a.x - tw / 2));
        const by = Math.max(8, a.y - 44);
        ctx.fillStyle = 'rgba(15,23,42,0.95)';
        ctx.strokeStyle = '#22d3ee';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.roundRect(bx, by, tw, 20, 6);
        ctx.fill();
        ctx.stroke();
        ctx.fillStyle = '#f8fafc';
        ctx.fillText(a.bubble.slice(0, 34), bx + 7, by + 13);
      });
    };

    rafId = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(rafId);
  }, [isVisible, fpsMode, paused, emergency, lang, projects, selectedId, hoveredId, activePrinterId, activeBinId, printedSheets.length]);

  function getCanvasCoords(e: React.MouseEvent<HTMLCanvasElement>) {
    const canvas = canvasRef.current;
    if (!canvas) return null;
    const rect = canvas.getBoundingClientRect();
    return {
      cx: ((e.clientX - rect.left) / rect.width) * CANVAS_W,
      cy: ((e.clientY - rect.top) / rect.height) * CANVAS_H,
    };
  }

  function handleCanvasClick(e: React.MouseEvent<HTMLCanvasElement>) {
    const coords = getCanvasCoords(e);
    if (!coords) return;
    const { cx, cy } = coords;

    // 1. Check employees first
    let bestAgent: SimAgent | null = null;
    let bestD = 26;
    for (const a of simRef.current) {
      const d = Math.hypot(a.x - cx, a.y - cy);
      if (d < bestD) {
        bestD = d;
        bestAgent = a;
      }
    }
    if (bestAgent) {
      setSelectedId(bestAgent.data.id);
      return;
    }

    // 2. Check Printers
    for (const pr of PRINTERS) {
      if (Math.hypot(pr.x - cx, pr.y - cy) < 30) {
        setActivePrinterId(pr.id);
        setActiveBinId(null);
        return;
      }
    }

    // 3. Check Trash Bins
    for (const b of BINS) {
      if (Math.hypot(b.x - cx, b.y - cy) < 18) {
        setActiveBinId(b.id);
        setActivePrinterId(null);
        return;
      }
    }

    setSelectedId(null);
  }

  function handleCanvasMove(e: React.MouseEvent<HTMLCanvasElement>) {
    const coords = getCanvasCoords(e);
    if (!coords) return;
    const { cx, cy } = coords;
    let found: string | null = null;
    for (const a of simRef.current) {
      if (Math.hypot(a.x - cx, a.y - cy) < 22) {
        found = a.data.id;
        break;
      }
    }
    if (found !== hoveredId) setHoveredId(found);
  }

  function downloadSheet(sheet: PrintedSheet) {
    const blob = new Blob([sheet.content], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `${sheet.id}.txt`;
    link.click();
    URL.revokeObjectURL(url);
    setDownloadedSheetId(sheet.id);
    window.setTimeout(() => setDownloadedSheetId((cur) => (cur === sheet.id ? null : cur)), 2000);
  }

  const visibleSheets = activePrinterId
    ? printedSheets.filter((s) => s.printerId === activePrinterId)
    : printedSheets;
  const openedSheet = printedSheets.find((s) => s.id === selectedSheetId) || visibleSheets[0] || null;
  const crPhase = dashboard?.cadence?.operational_phase || '';
  const heavyAllowed = Boolean(dashboard?.cadence?.heavy_production_allowed);

  return (
    <div className="grid" style={{ gap: 14 }}>
      {/* Header & 1-click Operation Controls */}
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
        <div>
          <h1 style={{ margin: 0, fontSize: 22 }}>
            {lang === 'es' ? 'Oficina Central Orivon — Sala Única (37 Empleados IA)' : 'Orivon HQ — Single Open Office (37 AI Employees)'}
          </h1>
          <div style={{ fontSize: 12, color: 'var(--muted)' }}>
            {lang === 'es'
              ? 'Haz clic en cualquier empleado para ver su ficha y actividad actual, o en las impresoras y papeleras para abrir documentos.'
              : 'Click any employee to see their name and live activity, or click printers and bins to inspect saved documents.'}
          </div>
        </div>
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
          {onRunAutonomyNow && (
            <button
              className="btn btn-primary"
              disabled={isAutonomyRunning || isProduceRunning}
              onClick={onRunAutonomyNow}
            >
              {isAutonomyRunning && <span className="btn-spin" />}
              {isAutonomyRunning
                ? (lang === 'es' ? 'Ejecutando ciclo...' : 'Running cycle...')
                : (lang === 'es' ? '▶ Operar Ahora (Ciclo Autónomo)' : '▶ Operate Now (Autonomous Cycle)')}
            </button>
          )}
          {onProduceNow && (
            <button
              className="btn"
              disabled={isProduceRunning || isAutonomyRunning}
              onClick={onProduceNow}
            >
              {isProduceRunning && <span className="btn-spin" />}
              {isProduceRunning
                ? (lang === 'es' ? 'Produciendo episodio...' : 'Producing episode...')
                : (lang === 'es' ? '🎬 Producir Episodio' : '🎬 Produce Episode')}
            </button>
          )}
          <button className={`btn ${fpsMode === 15 ? 'btn-primary' : ''}`} onClick={() => setFpsMode(15)}>
            {lang === 'es' ? 'Eco (15 FPS)' : 'Eco (15 FPS)'}
          </button>
          <button className={`btn ${fpsMode === 30 ? 'btn-primary' : ''}`} onClick={() => setFpsMode(30)}>
            {lang === 'es' ? 'Fluido (30 FPS)' : 'Smooth (30 FPS)'}
          </button>
          <button className="btn" onClick={() => setPaused(!paused)}>
            {paused ? (lang === 'es' ? 'Reanudar' : 'Resume') : (lang === 'es' ? 'Pausar' : 'Pause')}
          </button>
        </div>
      </div>

      {/* How autonomy works status banner */}
      <div className="card" style={{ padding: '10px 14px', display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
        <div style={{ fontSize: 12.5 }}>
          <strong>{lang === 'es' ? 'Estado de Operación:' : 'Operation Mode:'}</strong>{' '}
          {autonomy?.autonomy_enabled !== false ? (
            <span style={{ color: '#10b981' }}>
              {lang === 'es'
                ? `Autopiloto activo cada 15 min (${heavyAllowed ? 'Ventana Lunes–Miércoles de producción completa' : `Modo pasivo ${crPhase}: usa "Operar Ahora" para producir hoy`}).`
                : `Autopilot active every 15m (${heavyAllowed ? 'Mon–Wed active production window' : `Passive window ${crPhase}: use "Operate Now" to force today`}).`}
            </span>
          ) : (
            <span style={{ color: '#f59e0b' }}>
              {lang === 'es' ? 'Autopiloto en pausa por el propietario.' : 'Autopilot paused by owner.'}
            </span>
          )}
        </div>
        <span className="badge">{printedSheets.length} {lang === 'es' ? 'hojas impresas' : 'printed sheets'}</span>
      </div>

      {/* Main Single-Room Open Office Canvas */}
      <div className="card" style={{ padding: 10, overflow: 'hidden' }}>
        <canvas
          ref={canvasRef}
          width={CANVAS_W}
          height={CANVAS_H}
          onClick={handleCanvasClick}
          onMouseMove={handleCanvasMove}
          style={{ width: '100%', height: 'auto', display: 'block', borderRadius: 8, cursor: 'pointer' }}
        />
      </div>

      {/* Employee Inspector + Live Feed */}
      <div className="grid grid-2">
        <div className="card">
          <h4 style={{ marginTop: 0 }}>{lang === 'es' ? 'Inspector de Empleado' : 'Employee Inspector'}</h4>
          {selectedAgent ? (
            <div style={{ fontSize: 13, display: 'flex', flexDirection: 'column', gap: 7 }}>
              <div>
                <strong>#{String(selectedAgent.code).padStart(2, '0')} {selectedAgent.name}</strong>{' '}
                <span className="badge">
                  {lang === 'es' ? (DEPT_ES[selectedAgent.department] || selectedAgent.department) : selectedAgent.department}
                </span>
              </div>
              <div style={{ padding: 8, borderRadius: 6, background: 'rgba(34,211,238,0.1)', border: '1px solid rgba(34,211,238,0.28)' }}>
                <strong>{lang === 'es' ? 'Qué está haciendo ahora:' : 'Current activity:'}</strong>{' '}
                <span>{lang === 'es' ? (selectedSim?.activityDetailEs || selectedAgent.responsibility) : (selectedSim?.activityDetailEn || selectedAgent.responsibility)}</span>
              </div>
              <div style={{ color: 'var(--muted)' }}>
                <strong>{lang === 'es' ? 'Rol:' : 'Role:'}</strong> {selectedAgent.responsibility}
              </div>
              <div>
                {lang === 'es' ? 'Modelo:' : 'Model:'} <code>{selectedAgent.assigned_model}</code> •{' '}
                {lang === 'es' ? 'Rendimiento:' : 'Score:'} {(selectedAgent.performance_score * 100).toFixed(0)}% •{' '}
                {lang === 'es' ? 'Completadas:' : 'Done:'} {selectedAgent.completed_tasks}
              </div>
              <div>
                <button
                  className="btn btn-primary"
                  disabled={busyToggleId === selectedAgent.id}
                  onClick={() => onToggleAgent(selectedAgent.id, !selectedAgent.enabled)}
                >
                  {busyToggleId === selectedAgent.id && <span className="btn-spin" />}
                  {busyToggleId === selectedAgent.id
                    ? (lang === 'es' ? 'Actualizando...' : 'Updating...')
                    : selectedAgent.enabled
                    ? (lang === 'es' ? 'Desactivar Empleado' : 'Disable Employee')
                    : (lang === 'es' ? 'Activar Empleado' : 'Enable Employee')}
                </button>
              </div>
            </div>
          ) : (
            <div style={{ fontSize: 12, color: 'var(--muted)' }}>
              {lang === 'es'
                ? 'Haz clic sobre cualquier personaje en la sala para ver su nombre, puesto y lo que está ejecutando.'
                : 'Click any character in the room to see their name, role, and live activity.'}
            </div>
          )}
        </div>

        <div className="card">
          <h4 style={{ marginTop: 0 }}>{lang === 'es' ? 'Actividad y Conversaciones en Vivo' : 'Live Office Chatter & Prints'}</h4>
          {liveFeed.length === 0 ? (
            <div style={{ fontSize: 12, color: 'var(--muted)' }}>
              {lang === 'es'
                ? 'Esperando interacciones o impresiones entre áreas...'
                : 'Waiting for collaborations or printer jobs...'}
            </div>
          ) : (
            liveFeed.map((line, i) => (
              <div key={i} style={{ fontSize: 12, padding: '5px 0', borderBottom: '1px solid var(--border)' }}>{line}</div>
            ))
          )}
        </div>
      </div>

      {/* Interactive Printers & Trash Bin Document Drawer */}
      <div className="grid grid-2">
        <div className="card">
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
            <h4 style={{ margin: 0 }}>
              🖨️ {lang === 'es' ? 'Bandeja de Hojas Impresas' : 'Office Printer Tray'}
            </h4>
            <div style={{ display: 'flex', gap: 6 }}>
              <button className={`btn ${activePrinterId === null ? 'btn-primary' : ''}`} onClick={() => setActivePrinterId(null)}>
                {lang === 'es' ? 'Todas' : 'All'}
              </button>
              <button className={`btn ${activePrinterId === 'printer-north' ? 'btn-primary' : ''}`} onClick={() => setActivePrinterId('printer-north')}>
                {lang === 'es' ? 'Norte' : 'North'}
              </button>
              <button className={`btn ${activePrinterId === 'printer-south' ? 'btn-primary' : ''}`} onClick={() => setActivePrinterId('printer-south')}>
                {lang === 'es' ? 'Sur' : 'South'}
              </button>
            </div>
          </div>
          <div style={{ maxHeight: 165, overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: 6 }}>
            {visibleSheets.map((sh) => (
              <div
                key={sh.id}
                onClick={() => setSelectedSheetId(sh.id)}
                style={{
                  padding: 8,
                  borderRadius: 6,
                  cursor: 'pointer',
                  border: openedSheet?.id === sh.id ? '1px solid #22d3ee' : '1px solid var(--border)',
                  background: openedSheet?.id === sh.id ? 'rgba(34,211,238,0.08)' : 'transparent',
                }}
              >
                <div style={{ fontSize: 12.5, fontWeight: 600 }}>{sh.title}</div>
                <div style={{ fontSize: 11, color: 'var(--muted)' }}>
                  {sh.author} • {sh.createdAt}
                </div>
              </div>
            ))}
          </div>
          {openedSheet && (
            <div style={{ marginTop: 10, padding: 10, borderRadius: 8, background: 'rgba(15,23,42,0.55)', border: '1px solid var(--border)' }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 6 }}>
                <strong style={{ fontSize: 12 }}>{openedSheet.title}</strong>
                <button className="btn" onClick={() => downloadSheet(openedSheet)}>
                  {downloadedSheetId === openedSheet.id
                    ? (lang === 'es' ? 'Descargado ✓' : 'Downloaded ✓')
                    : (lang === 'es' ? 'Descargar .txt' : 'Download .txt')}
                </button>
              </div>
              <pre style={{ margin: 0, fontSize: 11.5, whiteSpace: 'pre-wrap', color: '#e2e8f0', fontFamily: 'inherit' }}>
                {openedSheet.content}
              </pre>
            </div>
          )}
        </div>

        <div className="card">
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
            <h4 style={{ margin: 0 }}>
              🗑️ {lang === 'es' ? 'Papelera de Oficina (Borradores Descartados)' : 'Office Trash Bins (Discarded Drafts)'}
            </h4>
            <button className="btn" disabled={trashNotes.length === 0} onClick={() => setTrashNotes([])}>
              {lang === 'es' ? 'Vaciar papelera' : 'Empty bins'}
            </button>
          </div>
          {trashNotes.length === 0 ? (
            <div style={{ fontSize: 12, color: 'var(--muted)' }}>
              {lang === 'es' ? 'Las papeleras están limpias.' : 'Office trash bins are empty.'}
            </div>
          ) : (
            trashNotes.map((tr) => (
              <div key={tr.id} style={{ padding: '6px 0', borderBottom: '1px solid var(--border)', fontSize: 12 }}>
                <div><strong>{tr.title}</strong></div>
                <div style={{ color: 'var(--muted)' }}>{tr.reason} • {tr.timestamp}</div>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
};
