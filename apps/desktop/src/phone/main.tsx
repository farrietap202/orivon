// The computer's screens on the phone: the same components, in one script for the Android WebView
// (assets/studio). The page never sees the address or the key of the computer: it asks for /pc/… and
// the app (StudioView.kt) takes it there. GET goes through the WebView's own requests, so videos and
// pictures work; the rest goes through the bridge, because Android does not hand over their body.
import React, { useEffect, useRef, useState } from 'react';
import ReactDOM from 'react-dom/client';
import baseCss from '../index.css?inline';
import studioCss from '../components/studio/studio.css?inline';
import phoneCss from './phone.css?inline';
import { setBaseUrl } from '../lib/api';
import { CalendarCenter } from '../components/studio/CalendarCenter';
import { NovelsCenter } from '../components/studio/NovelsCenter';
import { LibraryCenter } from '../components/studio/LibraryCenter';
import { BrandCard } from '../components/studio/BrandCard';
import { NichePicker } from '../components/studio/NichePicker';
import { ApprovalsCenter } from '../components/ApprovalsCenter';
import { AnalyticsCenter } from '../components/AnalyticsCenter';
import { TrendsCenter } from '../components/TrendsCenter';
import { PublishCenter } from '../components/PublishCenter';
import { MediaCenter } from '../components/MediaCenter';
import { SkillsCenter } from '../components/SkillsCenter';
import { TestModeCenter } from '../components/TestModeCenter';
import { KnowledgeCenter } from '../components/KnowledgeCenter';
import { BrainCenter } from '../components/BrainCenter';
import { EvolutionCenter } from '../components/EvolutionCenter';

type Bridge = { request(id: string, method: string, path: string, body: string): void; onReady?(): void; onError?(m: string): void; openTab?(n: number): void };
const bridge = (window as any).OrivonBridge as Bridge | undefined;

const style = document.createElement('style');
style.textContent = [baseCss, studioCss, phoneCss].join('\n');
document.head.appendChild(style);
document.documentElement.classList.add('dark');
window.addEventListener('error', (e) => bridge?.onError?.(e.message));

setBaseUrl(location.origin + '/pc', 'phone');
const waiting = new Map<string, (r: Response) => void>();
let last = 0;
(window as any).__orivonReply = (id: string, status: number, type: string, base64: string) => {
  const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
  waiting.get(id)?.(new Response(bytes, { status, headers: { 'Content-Type': type || 'application/json' } }));
  waiting.delete(id);
};
if (bridge) {
  const real = window.fetch.bind(window);
  window.fetch = (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input instanceof Request ? input.url : input);
    const method = (init?.method || 'GET').toUpperCase();
    if (method === 'GET' || !url.startsWith(location.origin + '/pc/')) return real(input, init);
    if (init?.body != null && typeof init.body !== 'string') return Promise.reject(new Error('Los archivos se suben desde la computadora'));
    return new Promise((done) => {
      const id = String(++last);
      waiting.set(id, done);
      bridge.request(id, method, url.slice(location.origin.length + 3), (init?.body as string) || '');
    });
  };
}

type Item = { key: string; icon: string; name: string; what: string };
const PAGES: Item[] = [
  { key: 'calendar', icon: '📅', name: 'Calendario', what: 'Lo que sale cada día' },
  { key: 'novels', icon: '🎭', name: 'Novelas', what: 'Activarlas y ver capítulos' },
  { key: 'niche', icon: '🎯', name: 'Nicho y nombre', what: 'De qué trata el canal' },
  { key: 'library', icon: '📚', name: 'Biblioteca', what: 'Todo lo que la IA aprendió' },
  { key: 'approvals', icon: '✅', name: 'Decisiones', what: 'Aprobar y calificar' },
  { key: 'publish', icon: '📤', name: 'Publicación', what: 'Redes y cola de salida' },
  { key: 'trends', icon: '🔥', name: 'Tendencias', what: 'Radar de videos virales' },
  { key: 'analytics', icon: '📈', name: 'Resultados', what: 'Cómo va cada video' },
  { key: 'testmode', icon: '🧪', name: 'Modo prueba', what: 'Entrenar sin publicar' },
  { key: 'skills', icon: '📖', name: 'Skills', what: 'Los estilos de video' },
  { key: 'media', icon: '🎙️', name: 'Voz y video', what: 'Calidad, voces y música' },
  { key: 'learning', icon: '🧠', name: 'Aprendizaje', what: 'Reglas y ejemplos' },
  { key: 'brain', icon: '⚙️', name: 'Cerebro IA', what: 'Quién piensa cada tarea' },
  { key: 'evolution', icon: '🧬', name: 'Evolución', what: 'Mejoras del equipo' },
];

function Phone() {
  const [page, setPage] = useState(location.hash.slice(1) || 'calendar');
  const [toast, setToast] = useState<{ m: string; k: string } | null>(null);
  const timer = useRef(0);
  const notify = (m: string, k: 'ok' | 'err' | 'info' = 'info') => {
    window.clearTimeout(timer.current);
    setToast({ m, k });
    timer.current = window.setTimeout(() => setToast(null), k === 'err' ? 7000 : 3500);
  };
  useEffect(() => {
    const go = () => {
      setPage(location.hash.slice(1) || 'calendar');
      window.scrollTo(0, 0);
    };
    window.addEventListener('hashchange', go);
    // Android does not give this page a file picker
    const files = (e: Event) => {
      const t = e.target as HTMLElement;
      if (t instanceof HTMLInputElement && t.type === 'file') {
        e.preventDefault();
        notify('Los archivos se suben desde la computadora', 'info');
      }
    };
    document.addEventListener('click', files, true);
    bridge?.onReady?.();
    return () => {
      window.removeEventListener('hashchange', go);
      document.removeEventListener('click', files, true);
    };
  }, []);
  const p = { lang: 'es' as const, notify };
  const now = PAGES.find((x) => x.key === page);
  return (
    <div className="phone">
      {page !== 'menu' && page !== 'calendar' && now && <header className="phone-top"><button className="btn" onClick={() => (location.hash = 'menu')}>‹ Más</button><b>{now.name}</b></header>}
      {page === 'menu' && (
        <div className="phone-menu">
          {PAGES.filter((x) => x.key !== 'calendar').map((x) => <button key={x.key} onClick={() => (location.hash = x.key)}><i>{x.icon}</i><b>{x.name}</b><small>{x.what}</small></button>)}
          {bridge?.openTab && <button onClick={() => bridge.openTab!(1)}><i>🎬</i><b>Videos hechos</b><small>Abrir y compartir</small></button>}
        </div>
      )}
      {page === 'calendar' && <CalendarCenter {...p} />}
      {page === 'novels' && <NovelsCenter {...p} />}
      {page === 'niche' && <div className="grid"><NicheNow {...p} /><BrandCard {...p} /></div>}
      {page === 'library' && <LibraryCenter lang="es" />}
      {page === 'approvals' && <ApprovalsCenter {...p} />}
      {page === 'publish' && <PublishCenter {...p} />}
      {page === 'trends' && <TrendsCenter {...p} />}
      {page === 'analytics' && <AnalyticsCenter {...p} />}
      {page === 'testmode' && <TestModeCenter {...p} />}
      {page === 'skills' && <SkillsCenter {...p} />}
      {page === 'media' && <MediaCenter {...p} />}
      {page === 'learning' && <KnowledgeCenter {...p} />}
      {page === 'brain' && <BrainCenter {...p} />}
      {page === 'evolution' && <EvolutionCenter {...p} />}
      {toast && <div className={`phone-toast ${toast.k}`} role="status">{toast.m}</div>}
    </div>
  );
}

function NicheNow(p: { lang: 'es'; notify: (m: string, k?: 'ok' | 'err' | 'info') => void }) {
  const [niche, setNiche] = useState('');
  const load = () => fetch(location.origin + '/pc/api/v1/niches').then((r) => r.json()).then((j) => setNiche(j.selected || '')).catch(() => {});
  useEffect(() => {
    load();
  }, []);
  return <div className="card"><h3 style={{ marginTop: 0 }}>De qué tratan los videos</h3><NichePicker {...p} value={niche} onChange={load} /></div>;
}

class Guard extends React.Component<{ children: React.ReactNode }, { err: string }> {
  state = { err: '' };
  static getDerivedStateFromError(e: any) {
    return { err: String(e?.message || e) };
  }
  componentDidCatch(e: any) {
    bridge?.onError?.(String(e?.message || e));
  }
  render() {
    return this.state.err ? <div className="card" style={{ margin: 12 }}><p>Esta pantalla falló: {this.state.err}</p><button className="btn btn-primary" onClick={() => location.reload()}>Volver a abrir</button></div> : this.props.children;
  }
}

ReactDOM.createRoot(document.getElementById('root')!).render(<Guard><Phone /></Guard>);
