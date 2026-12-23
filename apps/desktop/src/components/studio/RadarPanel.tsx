import React, { useEffect, useState } from 'react';
import { apiDelete, apiGet, apiPost } from '../../lib/api';

type Channel = { id: string; name: string; kind: string };
type Pattern = { kind: string; formula: string; why: string; example: string; times: number; created_at: string };
const KIND: Record<string, [string, string]> = { humor: ['Humor', 'Humour'], info: ['Curiosidades', 'Curiosities'], novela: ['Novelas', 'Novels'] };

/** Which channels the AI watches and the formulas it took from their viral videos. */
export function RadarPanel({ lang, notify }: { lang: 'es' | 'en'; notify: (m: string, k?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [st, setSt] = useState<{ channels: Channel[]; patterns: Pattern[]; last_scan: string | null } | null>(null);
  const [text, setText] = useState('');
  const [kind, setKind] = useState('humor');
  const [busy, setBusy] = useState<string | null>(null);
  const load = () => apiGet<any>('/api/v1/radar').then(setSt).catch((e) => notify(e.message || String(e), 'err'));
  useEffect(() => {
    load();
  }, []);
  async function act(id: string, fn: () => Promise<any>, ok: (r: any) => string) {
    setBusy(id);
    try {
      const r = await fn();
      notify(ok(r), 'ok');
      await load();
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(null);
    }
  }
  if (!st) return null;
  return (
    <div className="card">
      <div className="cal-head">
        <div style={{ flex: 1, minWidth: 220 }}>
          <h3 style={{ margin: 0 }}>{tr('Radar de videos virales', 'Viral video radar')}</h3>
          <div className="cal-sub">{tr('La IA mira qué videos de estos canales explotaron, entiende por qué y usa la fórmula con ideas propias. Nunca copia el video.', 'The AI finds which videos exploded, understands why and uses the formula with its own ideas. It never copies the video.')}</div>
        </div>
        <button className="btn btn-primary" disabled={busy !== null} onClick={() => act('scan', () => apiPost('/api/v1/radar/scan', {}), (r) => tr(`${r.learned.length} fórmulas nuevas`, `${r.learned.length} new formulas`))}>{busy === 'scan' && <span className="btn-spin" />} {tr('Buscar ahora', 'Search now')}</button>
      </div>
      {st.patterns.length === 0 ? <p className="cal-sub">{tr('Aún no se ha buscado. El equipo lo hace solo al planear cada semana.', 'Not searched yet. The team does it when planning each week.')}</p> : (
        <div className="radar-list">
          {st.patterns.slice(0, 12).map((p, i) => <div key={i}><span className="badge">{(KIND[p.kind] || [p.kind, p.kind])[lang === 'es' ? 0 : 1]} · {p.times.toFixed(1)}×</span><b>{p.formula}</b><small>{p.why}</small></div>)}
        </div>
      )}
      <details>
        <summary>{tr(`Canales que mira (${st.channels.length})`, `Channels (${st.channels.length})`)}</summary>
        <div className="radar-ch">
          {st.channels.map((c) => <span key={c.id}>{c.name || c.id} <small>{(KIND[c.kind] || [c.kind, c.kind])[lang === 'es' ? 0 : 1]}</small><button aria-label={tr('Quitar canal', 'Remove channel')} disabled={busy !== null} onClick={() => act('del', () => apiDelete(`/api/v1/radar/channel/${c.id}`), () => tr('Canal quitado', 'Channel removed'))}>✕</button></span>)}
        </div>
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
          <input style={{ flex: 1, minWidth: 200 }} value={text} onChange={(e) => setText(e.target.value)} placeholder={tr('Pega el enlace de un canal de YouTube', 'Paste a YouTube channel link')} />
          <select style={{ width: 150 }} value={kind} onChange={(e) => setKind(e.target.value)}>{Object.entries(KIND).map(([k, v]) => <option key={k} value={k}>{v[lang === 'es' ? 0 : 1]}</option>)}</select>
          <button className="btn" disabled={busy !== null || !text.trim()} onClick={() => act('add', () => apiPost('/api/v1/radar/channel', { text, kind }), (r) => { setText(''); return tr(`Agregado: ${r.channel.name}`, `Added: ${r.channel.name}`); })}>{busy === 'add' && <span className="btn-spin" />} {tr('Agregar', 'Add')}</button>
        </div>
      </details>
    </div>
  );
}
