import React, { useEffect, useState } from 'react';
import { apiGet, apiPost } from '../../lib/api';

type Stat = { name: string; promise: string; ai_score: number; episodes: number; avg_score: number };

/** The owner chooses the only niche to work on, or any. */
export function NichePicker({ lang, notify, value, onChange }: { lang: 'es' | 'en'; notify: (m: string, k?: 'ok' | 'err' | 'info') => void; value: string; onChange?: () => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [list, setList] = useState<Stat[]>([]);
  const [open, setOpen] = useState(false);
  const [own, setOwn] = useState('');
  const [busy, setBusy] = useState<string | null>(null);
  const load = () => apiGet<{ explored: Stat[] }>('/api/v1/niches').then((r) => setList(r.explored)).catch(() => {});
  useEffect(() => {
    if (open) load();
  }, [open]);

  async function choose(name: string) {
    setBusy(name || 'any');
    try {
      await apiPost('/api/v1/niches', { name });
      notify(name ? tr(`Desde ahora todo es sobre «${name}»`, `From now on everything is about "${name}"`) : tr('El equipo elige libremente el nicho', 'The team chooses the niche freely'), 'ok');
      setOpen(false);
      onChange?.();
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(null);
    }
  }
  async function suggest() {
    setBusy('suggest');
    try {
      await apiPost('/api/v1/niches/explore', {});
      await load();
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(null);
    }
  }

  return (
    <div className={`cal-switch niche ${value ? 'on' : ''}`}>
      <button className="niche-now" onClick={() => setOpen(!open)} aria-expanded={open}>
        <span><b>{tr('Nicho', 'Niche')}</b><small>{value || tr('Cualquiera: la IA elige el más viral', 'Any: the AI chooses')}</small></span>
        <i>{open ? '▴' : '▾'}</i>
      </button>
      {open && (
        <div className="niche-list">
          <button className={value ? '' : 'on'} disabled={busy !== null} onClick={() => choose('')}><b>{tr('Cualquier nicho', 'Any niche')}</b><small>{tr('La IA busca lo que se está haciendo viral', 'The AI looks for what is going viral')}</small></button>
          {list.map((n) => (
            <button key={n.name} className={value === n.name ? 'on' : ''} disabled={busy !== null} onClick={() => choose(n.name)}>
              <b>{n.name}</b>
              <small>{n.promise}{n.episodes > 0 ? ` · ${n.episodes} ${tr('pruebas', 'tests')}, ${n.avg_score.toFixed(0)}/100` : ''}</small>
            </button>
          ))}
          <div style={{ display: 'flex', gap: 6 }}>
            <input value={own} onChange={(e) => setOwn(e.target.value)} placeholder={tr('Escribe otro nicho', 'Write another niche')} onKeyDown={(e) => e.key === 'Enter' && own.trim().length > 2 && choose(own.trim())} />
            <button className="btn" disabled={busy !== null || own.trim().length < 3} onClick={() => choose(own.trim())}>{tr('Usar', 'Use')}</button>
          </div>
          <button className="btn" disabled={busy !== null} onClick={suggest}>{busy === 'suggest' && <span className="btn-spin" />} {tr('Que la IA explore más nichos', 'Explore more niches')}</button>
        </div>
      )}
    </div>
  );
}
