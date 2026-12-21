import React, { useState } from 'react';
import { apiPost, BASE_URL, LOCAL_TOKEN } from '../lib/api';

export type Audit = { auditor: string; name: string; score: number; findings: string[]; fixes: string[] };
export type Episode = {
  id: string;
  title: string;
  niche: string;
  created_at: string;
  demo: boolean;
  has_video: boolean;
  qa: number | null;
  critic: number | null;
  stars: number | null;
  note: string;
  audit: number | null;
  views: number;
  likes: number;
  published: number;
  audits: Audit[];
  skill?: { name: string; version: string | null; candidate: boolean; script_score: number | null } | null;
};

const ICON: Record<string, string> = { visual: '🎨', audio: '🔊', images: '🖼️', text: '🔤', skill: '📘', variety: '🎲' };

export function scoreColor(s: number | null | undefined) {
  if (s == null) return 'var(--muted)';
  return s >= 85 ? '#22c55e' : s >= 70 ? '#f59e0b' : '#ef4444';
}

export function videoUrl(id: string) {
  return `${BASE_URL}/api/v1/projects/${id}/media/video_9_16?token=${encodeURIComponent(LOCAL_TOKEN)}`;
}

/** One episode: video, scores, the four auditors and the owner's 1–5 star rating. */
export function EpisodeCard({ ep, lang, notify, onRated }: { ep: Episode; lang: 'es' | 'en'; notify: (m: string, k?: 'ok' | 'err' | 'info') => void; onRated?: () => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [stars, setStars] = useState<number>(ep.stars ?? 0);
  const [note, setNote] = useState(ep.note || '');
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);
  const [showVideo, setShowVideo] = useState(false);

  async function save(n: number) {
    setStars(n);
    setBusy(true);
    try {
      await apiPost(`/api/v1/episodes/${ep.id}/rate`, { stars: n, note });
      notify(tr('Calificación guardada: la IA la tendrá en cuenta', 'Rating saved: the AI will take it into account'), 'ok');
      onRated?.();
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="card" style={{ display: 'flex', gap: 14, flexWrap: 'wrap' }}>
      <div style={{ width: 150, flex: '0 0 150px' }}>
        {ep.has_video && showVideo ? (
          <video src={videoUrl(ep.id)} controls autoPlay style={{ width: 150, borderRadius: 8, background: '#000' }} />
        ) : (
          <button className="btn" disabled={!ep.has_video} style={{ width: 150, height: 266, borderRadius: 8 }} onClick={() => setShowVideo(true)}>
            {ep.has_video ? '▶ ' + tr('Ver video', 'Watch') : tr('Sin video', 'No video')}
          </button>
        )}
      </div>
      <div style={{ flex: 1, minWidth: 260 }}>
        <div style={{ display: 'flex', gap: 6, alignItems: 'center', flexWrap: 'wrap' }}>
          {ep.demo && <span className="badge">🧪 {tr('Prueba', 'Test')}</span>}
          <span className="badge">{ep.niche}</span>
          {ep.skill && (
            <span className="badge" title={tr('Skill con la que se escribió', 'Skill used to write it')}>
              📘 {ep.skill.name} v{ep.skill.version}
              {ep.skill.candidate ? ' · ' + tr('candidata', 'candidate') : ''}
            </span>
          )}
          <span style={{ fontSize: 11, color: 'var(--muted)' }}>{new Date(ep.created_at).toLocaleString()}</span>
        </div>
        <h4 style={{ margin: '6px 0' }}>{ep.title}</h4>
        <div style={{ display: 'flex', gap: 14, fontSize: 13, flexWrap: 'wrap' }}>
          <span>
            {tr('Auditores', 'Auditors')}: <b style={{ color: scoreColor(ep.audit) }}>{ep.audit != null ? ep.audit.toFixed(0) : '—'}</b>
          </span>
          <span>
            QA: <b style={{ color: scoreColor(ep.qa) }}>{ep.qa != null ? ep.qa.toFixed(0) : '—'}</b>
          </span>
          <span>
            {tr('Crítico', 'Critic')}: <b style={{ color: scoreColor(ep.critic) }}>{ep.critic != null ? ep.critic.toFixed(0) : '—'}</b>
          </span>
          {!ep.demo && (
            <span>
              👁 {ep.views} · ♥ {ep.likes}
            </span>
          )}
        </div>
        {ep.audits.length > 0 && (
          <div style={{ marginTop: 8 }}>
            <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
              {ep.audits.map((a) => (
                <span key={a.auditor} className="badge" style={{ borderColor: scoreColor(a.score) }}>
                  {ICON[a.auditor] || '•'} {a.name.replace('Auditor ', '')}: <b style={{ color: scoreColor(a.score) }}>{a.score.toFixed(0)}</b>
                </span>
              ))}
              <button className="btn" style={{ padding: '2px 8px', fontSize: 12 }} onClick={() => setOpen(!open)}>
                {open ? tr('Ocultar detalle', 'Hide details') : tr('Ver qué dijeron', 'What they said')}
              </button>
            </div>
            {open &&
              ep.audits.map((a) => (
                <div key={a.auditor} style={{ fontSize: 12, marginTop: 8 }}>
                  <b>
                    {ICON[a.auditor]} {a.name}
                  </b>
                  {a.findings.map((f, i) => (
                    <div key={i} style={{ color: 'var(--muted)' }}>
                      • {f}
                    </div>
                  ))}
                  {a.fixes.map((f, i) => (
                    <div key={i}>➜ {f}</div>
                  ))}
                </div>
              ))}
          </div>
        )}
        <div style={{ marginTop: 10, display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
          <span style={{ fontSize: 13 }}>{tr('Tu calificación:', 'Your rating:')}</span>
          {[1, 2, 3, 4, 5].map((n) => (
            <button
              key={n}
              disabled={busy}
              onClick={() => save(n)}
              title={`${n}★`}
              style={{ background: 'none', border: 'none', cursor: 'pointer', fontSize: 22, padding: 0, color: n <= stars ? '#fbbf24' : 'var(--muted)' }}
            >
              ★
            </button>
          ))}
          <input
            style={{ flex: 1, minWidth: 180 }}
            placeholder={tr('Comentario opcional (ej. subtítulos más grandes, voz más alegre)', 'Optional comment')}
            value={note}
            onChange={(e) => setNote(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && stars > 0 && save(stars)}
          />
          {stars > 0 && (
            <button className="btn" disabled={busy} onClick={() => save(stars)}>
              {tr('Guardar', 'Save')}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
