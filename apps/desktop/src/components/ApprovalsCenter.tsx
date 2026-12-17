import React, { useEffect, useState } from 'react';
import { apiGet, apiPost } from '../lib/api';
import { EpisodeCard, Episode } from './EpisodeCard';

type Inbox = {
  authorizations: { id: string; title: string; description: string; amount_usd: number | null; created_at: string }[];
  posts: { id: string; project_id: string; platform: string; title: string; scheduled_for: string }[];
  to_rate: { id: string; title: string; niche: string; created_at: string }[];
};

/** Everything waiting for the owner: authorisations, posts to approve and episodes to rate. */
export function ApprovalsCenter({ lang, notify }: { lang: 'es' | 'en'; notify: (m: string, k?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [inbox, setInbox] = useState<Inbox | null>(null);
  const [eps, setEps] = useState<Episode[]>([]);
  const [busy, setBusy] = useState<string | null>(null);

  async function load() {
    try {
      const [i, e] = await Promise.all([apiGet<Inbox>('/api/v1/approvals/inbox'), apiGet<{ episodes: Episode[] }>('/api/v1/episodes?limit=40')]);
      setInbox(i);
      const ids = new Set(i.to_rate.map((r) => r.id));
      setEps(e.episodes.filter((x) => ids.has(x.id)));
    } catch (err: any) {
      notify(err.message || String(err), 'err');
    }
  }
  useEffect(() => {
    load();
  }, []);

  async function act(id: string, path: string, body: any, ok: string) {
    setBusy(id);
    try {
      await apiPost(path, body);
      notify(ok, 'ok');
      await load();
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(null);
    }
  }

  if (!inbox) return <div className="card">{tr('Cargando...', 'Loading...')}</div>;
  const total = inbox.authorizations.length + inbox.posts.length + inbox.to_rate.length;
  return (
    <div className="grid" style={{ gap: 14 }}>
      <div className="card">
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
          <h3 style={{ margin: 0 }}>{tr('Centro de Aprobaciones del Propietario', 'Owner Approval Center')}</h3>
          <button className="btn" onClick={load}>↻</button>
        </div>
        <div style={{ fontSize: 13, color: 'var(--muted)', marginTop: 6 }}>
          {total === 0
            ? tr('Todo al día: no hay nada esperando tu decisión.', 'All clear: nothing is waiting for you.')
            : tr(`${total} cosas esperan tu decisión. También puedes aprobar y calificar desde el celular.`, `${total} items wait for you. You can also approve and rate from the phone.`)}
        </div>
      </div>

      {inbox.posts.length > 0 && (
        <div className="card">
          <h4 style={{ marginTop: 0 }}>📤 {tr('Publicaciones por aprobar', 'Posts to approve')} ({inbox.posts.length})</h4>
          {inbox.posts.map((p) => (
            <div key={p.id} style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8, padding: '6px 0', borderTop: '1px solid var(--border)', fontSize: 13 }}>
              <span>
                <span className="badge">{p.platform}</span> {p.title}
                <span style={{ color: 'var(--muted)', fontSize: 11 }}> · {new Date(p.scheduled_for).toLocaleString()}</span>
              </span>
              <span style={{ display: 'flex', gap: 6 }}>
                <button className="btn btn-primary" disabled={busy !== null} onClick={() => act(p.id, `/api/v1/publish/${p.id}/approve`, {}, tr('Aprobado para publicar', 'Approved'))}>
                  {tr('Aprobar', 'Approve')}
                </button>
                <button className="btn btn-danger" disabled={busy !== null} onClick={() => act(p.id, `/api/v1/publish/${p.id}/cancel`, {}, tr('Publicación cancelada', 'Cancelled'))}>
                  ✕
                </button>
              </span>
            </div>
          ))}
        </div>
      )}

      {inbox.authorizations.length > 0 && (
        <div className="card">
          <h4 style={{ marginTop: 0 }}>🔐 {tr('Autorizaciones', 'Authorizations')} ({inbox.authorizations.length})</h4>
          {inbox.authorizations.map((a) => (
            <div key={a.id} style={{ padding: '6px 0', borderTop: '1px solid var(--border)', fontSize: 13 }}>
              <b>{a.title}</b> — {a.description} {a.amount_usd ? `($${a.amount_usd.toFixed(2)})` : ''}
              <div style={{ display: 'flex', gap: 6, marginTop: 4 }}>
                <button className="btn btn-primary" disabled={busy !== null} onClick={() => act(a.id, `/api/v1/approvals/${a.id}/resolve`, { approved: true }, tr('Aprobado', 'Approved'))}>
                  {tr('Aprobar', 'Approve')}
                </button>
                <button className="btn btn-danger" disabled={busy !== null} onClick={() => act(a.id, `/api/v1/approvals/${a.id}/resolve`, { approved: false }, tr('Rechazado', 'Rejected'))}>
                  {tr('Rechazar', 'Reject')}
                </button>
              </div>
            </div>
          ))}
        </div>
      )}

      {eps.length > 0 && <h4 style={{ margin: '4px 0 0' }}>⭐ {tr('Episodios por calificar', 'Episodes to rate')} ({eps.length})</h4>}
      {eps.map((e) => (
        <EpisodeCard key={e.id} ep={e} lang={lang} notify={notify} onRated={load} />
      ))}
    </div>
  );
}
