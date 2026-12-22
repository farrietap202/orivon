import React, { useEffect, useState } from 'react';
import { apiGet, apiPost } from '../lib/api';

type Knob = { id: string; label: string; min: number; max: number; step: number; value: number; default: number };
type Change = { id: string; knob: string; label: string; from: number; to: number; reason: string; source: string; created_at: string; before_score: number | null; after_score: number | null; status: string };
type Episode = { title: string; at: string; skill: string; score: number; stars: number | null };
type Data = {
  knobs: Knob[];
  changes: Change[];
  waiting_second_opinion: { id: string; rule: string; area: string; evidence: string }[];
  episodes: Episode[];
  pending_comments: number;
  quality_threshold: number;
  models: { writer: string; eyes: string; writer_ready: boolean };
};

const AUDITOR: Record<string, string> = { visual: 'Auditor visual', audio: 'Auditor de sonido', images: 'Auditor de imágenes', text: 'Auditor de subtítulos' };

/** What the company learned about HOW it makes the videos: values, why they changed and whether it helped. */
export function LearningPanel({ lang, notify }: { lang: 'es' | 'en'; notify: (msg: string, kind?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [d, setD] = useState<Data | null>(null);
  const [draft, setDraft] = useState<Record<string, number>>({});
  const [busy, setBusy] = useState(false);

  async function load() {
    try {
      setD(await apiGet<Data>('/api/v1/learning'));
      setDraft({});
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    }
  }
  useEffect(() => {
    load();
    const t = window.setInterval(() => !document.hidden && load(), 20000);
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
  if (!d) return null;
  const who = (s: string) => (s === 'owner' ? tr('tu comentario', 'your comment') : s === 'manual' ? tr('tú, a mano', 'you, by hand') : AUDITOR[s.replace('auditor:', '')] || s);
  const STATE: Record<string, [string, string]> = {
    active: [tr('probándose', 'being tried'), '#f59e0b'],
    kept: [tr('se queda', 'kept'), '#22c55e'],
    reverted: [tr('deshecho', 'undone'), '#ef4444'],
    requested: [tr('espera un segundo aviso', 'waiting for a second opinion'), 'var(--muted)'],
  };
  const SIN = tr('Antes de las skills', 'Before the skills');
  const groups = Array.from(new Set(d.episodes.map((e) => e.skill || SIN)));
  const mean = (v: Episode[]) => (v.length ? v.reduce((a, e) => a + e.score, 0) / v.length : null);

  return (
    <>
      <div className="card">
        <h3 style={{ marginTop: 0 }}>📈 {tr('¿Está mejorando?', 'Is it improving?')}</h3>
        {d.episodes.length === 0 ? (
          <div style={{ fontSize: 13, color: 'var(--muted)' }}>{tr('Aún no hay videos auditados.', 'No audited videos yet.')}</div>
        ) : (
          groups.map((g) => {
            const eps = d.episodes.filter((e) => (e.skill || SIN) === g);
            const last = mean(eps.slice(-5));
            const prev = eps.length > 5 ? mean(eps.slice(-10, -5)) : null;
            const diff = last != null && prev != null ? last - prev : null;
            return (
              <div key={g} style={{ marginBottom: 12 }}>
                <div style={{ fontSize: 13 }}>
                  <b>{g}</b> · {eps.length} {tr('videos', 'videos')} · {tr('nota de los auditores en los últimos 5', 'auditors’ mark, last 5')}: <b>{last?.toFixed(0)}</b>
                  {diff != null && <span style={{ color: diff >= 0 ? '#22c55e' : '#ef4444' }}> {diff >= 0 ? '▲' : '▼'} {Math.abs(diff).toFixed(1)} {tr('frente a los 5 anteriores', 'vs. the 5 before')}</span>}
                </div>
                <div style={{ display: 'flex', alignItems: 'flex-end', gap: 3, height: 54, marginTop: 4 }}>
                  {eps.map((e) => (
                    <div
                      key={e.at}
                      title={`${e.title}\n${e.score.toFixed(0)}/100${e.stars ? ' · ' + e.stars + '★' : ''}`}
                      style={{ width: 14, height: `${Math.max(6, ((e.score - 40) / 60) * 100)}%`, borderRadius: 3, background: e.score >= 80 ? '#22c55e' : e.score >= 65 ? '#f59e0b' : '#ef4444' }}
                    />
                  ))}
                </div>
              </div>
            );
          })
        )}
        <div style={{ fontSize: 12, color: 'var(--muted)' }}>
          {tr('IA local', 'Local AI')}: {tr('escribe', 'writes')} <b>{d.models.writer}</b> · {tr('mira los videos', 'watches the videos')} <b>{d.models.eyes}</b>
          {d.pending_comments > 0 && <> · ⏳ {d.pending_comments} {tr('comentarios tuyos por leer (se leen cuando el equipo termina)', 'of your comments waiting (read when the team is free)')}</>}
        </div>
        <div style={{ fontSize: 13, marginTop: 10 }}>
          {tr('Nota mínima para publicar', 'Minimum mark to publish')}{' '}
          <input type="number" min={50} max={95} style={{ width: 60 }} value={draft.q ?? d.quality_threshold} onChange={(e) => setDraft({ ...draft, q: Number(e.target.value) })} onBlur={() => draft.q != null && draft.q !== d.quality_threshold && act(() => apiPost('/api/v1/learning/knob', { id: 'quality_threshold', value: draft.q }), tr('Nota mínima guardada', 'Minimum mark saved'))} /> / 100
        </div>
      </div>

      <div className="card">
        <h3 style={{ marginTop: 0 }}>🎛️ {tr('Cómo se hacen ahora los videos', 'How videos are made now')}</h3>
        <div style={{ fontSize: 12, color: 'var(--muted)', marginBottom: 8 }}>
          {tr('Estos valores los mueve el aprendizaje. También puedes cambiarlos tú: lo que pidas manda sobre los auditores.', 'Learning moves these values. You can change them too: what you ask for wins over the auditors.')}
        </div>
        <div className="grid" style={{ gap: 8, gridTemplateColumns: 'repeat(auto-fit, minmax(290px, 1fr))' }}>
          {d.knobs.map((k) => {
            const v = draft[k.id] ?? k.value;
            const commit = () => draft[k.id] != null && draft[k.id] !== k.value && act(() => apiPost('/api/v1/learning/knob', { id: k.id, value: draft[k.id] }), `${k.label}: ${draft[k.id]}`);
            return (
              <label key={k.id} style={{ fontSize: 13, display: 'block' }}>
                <div style={{ display: 'flex', justifyContent: 'space-between' }}>
                  <span>{k.label}</span>
                  <span style={{ color: Math.abs(k.value - k.default) > 0.001 ? '#38bdf8' : 'var(--muted)' }}>{k.id === 'screen_text' ? [tr('nada', 'none'), tr('solo lo que aporta', 'only what adds'), tr('siempre', 'always')][Math.round(v)] : v.toFixed(2)}</span>
                </div>
                <input type="range" style={{ width: '100%' }} min={k.min} max={k.max} step={k.id === 'screen_text' ? 1 : 0.01} value={v} disabled={busy} onChange={(e) => setDraft({ ...draft, [k.id]: Number(e.target.value) })} onMouseUp={commit} onTouchEnd={commit} onKeyUp={commit} />
              </label>
            );
          })}
        </div>
      </div>

      <div className="card">
        <h3 style={{ marginTop: 0 }}>🧪 {tr('Qué cambió, por qué y si ayudó', 'What changed, why and whether it helped')}</h3>
        {d.changes.length === 0 ? (
          <div style={{ fontSize: 13, color: 'var(--muted)' }}>{tr('Todavía no hay cambios. Califica un video y escribe un comentario: verás aquí qué se ajusta.', 'No changes yet. Rate a video and write a comment: you will see here what is adjusted.')}</div>
        ) : (
          <table style={{ width: '100%', fontSize: 12.5, borderCollapse: 'collapse' }}>
            <tbody>
              {d.changes.slice(0, 20).map((c) => (
                <tr key={c.id} style={{ borderTop: '1px solid var(--border)', verticalAlign: 'top' }}>
                  <td style={{ padding: '5px 4px' }}><b>{c.label}</b><div style={{ color: 'var(--muted)' }}>{c.from} → {c.to}</div></td>
                  <td>«{c.reason}»<div style={{ color: 'var(--muted)' }}>{who(c.source)}</div></td>
                  <td style={{ color: (STATE[c.status] || ['', ''])[1], whiteSpace: 'nowrap' }}>
                    {(STATE[c.status] || [c.status])[0]}
                    {c.after_score != null && <div style={{ color: 'var(--muted)' }}>{c.before_score?.toFixed(0) ?? '—'} → {c.after_score.toFixed(0)}</div>}
                  </td>
                  <td>
                    {(c.status === 'active' || c.status === 'kept') && (
                      <button className="btn" style={{ padding: '1px 8px', fontSize: 11 }} disabled={busy} onClick={() => act(() => apiPost(`/api/v1/learning/undo/${c.id}`, {}), tr('Cambio deshecho', 'Change undone'))}>{tr('Deshacer', 'Undo')}</button>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        {d.waiting_second_opinion.length > 0 && (
          <details style={{ marginTop: 8, fontSize: 12.5 }}>
            <summary>{tr('Ideas de los auditores que esperan confirmarse en otro video', 'Auditor ideas waiting to be confirmed by another video')} ({d.waiting_second_opinion.length})</summary>
            <ul>{d.waiting_second_opinion.map((r) => <li key={r.id}>{r.rule} <span style={{ color: 'var(--muted)' }}>— {r.evidence}</span></li>)}</ul>
          </details>
        )}
      </div>
    </>
  );
}
