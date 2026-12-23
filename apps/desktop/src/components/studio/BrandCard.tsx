import React, { useEffect, useState } from 'react';
import { apiGet, apiPost } from '../../lib/api';


// the phone serves its files from /assets/studio/
const BRAND_IMG = location.pathname.startsWith('/assets/') ? 'brand/tuanimados-avatar.svg' : '/brand/tuanimados-avatar.svg';

/** The channel's name and handle: what every video, caption and profile text uses. */
export function BrandCard({ lang, notify }: { lang: 'es' | 'en'; notify: (m: string, k?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [b, setB] = useState<{ name: string; handle: string; tagline: string } | null>(null);
  const [name, setName] = useState('');
  const [handle, setHandle] = useState('');
  const load = () => apiGet<any>('/api/v1/brand').then((r) => { setB(r); setName(r.name); setHandle(r.handle); }).catch(() => {});
  useEffect(() => {
    load();
  }, []);
  if (!b) return null;
  const changed = name.trim() !== b.name || handle.trim() !== b.handle;
  return (
    <div className="card brand-card">
      <img src={BRAND_IMG} alt="" />
      <div style={{ flex: 1, minWidth: 220 }}>
        <h3 style={{ margin: 0 }}>{b.name}</h3>
        <div className="cal-sub">@{b.handle} · {b.tagline}</div>
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginTop: 8 }}>
          <input style={{ flex: 1, minWidth: 150 }} value={name} onChange={(e) => setName(e.target.value)} aria-label={tr('Nombre del canal', 'Channel name')} />
          <input style={{ flex: 1, minWidth: 150 }} value={handle} onChange={(e) => setHandle(e.target.value)} aria-label={tr('Usuario', 'Handle')} />
          <button className="btn btn-primary" disabled={!changed || name.trim().length < 2} onClick={async () => {
            try {
              await apiPost('/api/v1/brand', { name, handle });
              notify(tr('Nombre cambiado: los próximos videos ya lo llevan', 'Name changed: next videos carry it'), 'ok');
              load();
            } catch (e: any) {
              notify(e.message || String(e), 'err');
            }
          }}>{tr('Cambiar nombre', 'Change name')}</button>
        </div>
      </div>
    </div>
  );
}
