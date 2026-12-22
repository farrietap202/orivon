import React, { useEffect, useState } from 'react';
import { apiGet, apiPost, mediaUrl } from '../../lib/api';

type Chapter = { n: number; title: string; what: string; project_id: string; status: string; recap: string };
type Novel = { id: string; title: string; genre: string; status: string; created_at: string; bible: { logline?: string; hook?: string; characters?: { name: string; role?: string }[] } & Record<string, any>; chapters: Chapter[] };
type State = { enabled: boolean; per_day: number; minutes: number; idea: string; novels: Novel[] };
const ST: Record<string, [string, string]> = { escribiendo: ['Escribiéndose', 'Being written'], en_produccion: ['En producción', 'In production'], terminada: ['Terminada', 'Finished'], cancelada: ['Cancelada', 'Cancelled'] };

/** Animated novels for YouTube: on/off, what the next one is about and the chapters of each. */
export function NovelsCenter({ lang, notify }: { lang: 'es' | 'en'; notify: (m: string, k?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [st, setSt] = useState<State | null>(null);
  const [idea, setIdea] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [play, setPlay] = useState<string | null>(null);
  const [sure, setSure] = useState<string | null>(null);
  const load = () => apiGet<State>('/api/v1/novels').then(setSt).catch(() => {});
  useEffect(() => {
    load();
    const t = window.setInterval(load, 8000);
    return () => window.clearInterval(t);
  }, []);
  async function act(fn: () => Promise<unknown>, ok: string) {
    setBusy(true);
    try {
      await fn();
      notify(ok, 'ok');
      await load();
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(false);
    }
  }
  if (!st) return <div className="card">{tr('Abriendo las novelas…', 'Opening novels…')}</div>;
  const text = idea ?? st.idea;
  return (
    <div className="grid" style={{ gap: 14 }}>
      <div className="card">
        <div className="cal-head">
          <div style={{ flex: 1, minWidth: 220 }}>
            <h2 style={{ margin: 0 }}>{tr('Novelas animadas', 'Animated novels')}</h2>
            <div className="cal-sub">{tr('15 capítulos con inicio y final, en horizontal y solo para YouTube. Las demás redes siguen con sus videos.', '15 chapters with a beginning and an end, wide, only for YouTube.')}</div>
          </div>
          <button className={`btn ${st.enabled ? '' : 'btn-primary'}`} disabled={busy} onClick={() => act(() => apiPost('/api/v1/plan/config', { novels: !st.enabled }), st.enabled ? tr('Novelas desactivadas', 'Novels off') : tr('Novelas activadas', 'Novels on'))}>
            {st.enabled ? tr('Desactivar novelas', 'Turn novels off') : tr('Activar novelas', 'Turn novels on')}
          </button>
        </div>
        <label className="cal-field" style={{ marginTop: 12 }}>
          {tr('De qué quieres la próxima (opcional)', 'What should the next one be about? (optional)')}
          <textarea rows={2} value={text} onChange={(e) => setIdea(e.target.value)} placeholder={tr('Ejemplo: dos hermanas que pelean por la soda de su abuela y un heredero que nadie esperaba', 'Example: two sisters fighting over their grandmother’s diner')} />
        </label>
        {idea !== null && idea !== st.idea && <button className="btn btn-primary" style={{ marginTop: 8 }} disabled={busy} onClick={() => act(async () => { await apiPost('/api/v1/plan/config', { novel_idea: idea }); setIdea(null); }, tr('El equipo la usará en la próxima novela', 'The team will use it for the next novel'))}>{tr('Guardar idea', 'Save idea')}</button>}
      </div>
      {st.novels.length === 0 && <div className="card cal-empty">{st.enabled ? tr('El equipo escribirá la primera novela al planear los próximos días.', 'The team will write the first novel when planning the next days.') : tr('Aún no hay novelas. Actívalas y el equipo escribe la primera.', 'No novels yet. Turn them on and the team writes the first one.')}</div>}
      {st.novels.map((n) => {
        const done = n.chapters.filter((c) => c.status === 'lista').length;
        return (
          <div className="card" key={n.id}>
            <div className="cal-head">
              <div style={{ flex: 1 }}>
                <h3 style={{ margin: 0 }}>{n.title}</h3>
                <div className="cal-sub">{n.genre} · {(ST[n.status] || [n.status, n.status])[lang === 'es' ? 0 : 1]} · {tr(`${done} de ${n.chapters.length} capítulos hechos`, `${done} of ${n.chapters.length} chapters made`)}</div>
              </div>
              {n.status === 'en_produccion' && (sure === n.id
                ? <button className="btn btn-danger" disabled={busy} onClick={() => act(() => apiPost(`/api/v1/novels/${n.id}/cancel`, {}), tr('Novela cancelada: se escribirá otra', 'Cancelled: another one will be written')).then(() => setSure(null))}>{tr('Confirmar cancelación', 'Confirm')}</button>
                : <button className="btn" onClick={() => setSure(n.id)}>{tr('Cancelar novela', 'Cancel novel')}</button>)}
            </div>
            <div className="cal-bar"><span style={{ width: `${(done / Math.max(1, n.chapters.length)) * 100}%` }} /></div>
            {n.bible?.logline && <p style={{ fontSize: 13 }}>{n.bible.logline}</p>}
            <div className="nov-list">
              {n.chapters.map((c) => (
                <div key={c.n} className={c.status === 'lista' ? 'done' : ''}>
                  <b>{c.n}. {c.title}</b>
                  <small>{c.status === 'lista' ? c.recap || c.what : c.what}</small>
                  {c.project_id && c.status === 'lista' && (play === c.project_id
                    ? <video className="wide" src={mediaUrl(c.project_id, 'video')} poster={mediaUrl(c.project_id, 'thumbnail')} controls autoPlay playsInline />
                    : <button className="btn" onClick={() => setPlay(c.project_id)}>{tr('Ver capítulo', 'Watch')}</button>)}
                </div>
              ))}
            </div>
          </div>
        );
      })}
    </div>
  );
}
