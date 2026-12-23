import React, { useEffect, useRef, useState } from 'react';
import { apiGet, BASE_URL, LOCAL_TOKEN } from '../../lib/api';

/** Every character speaks with the owner's own recording, transformed: here he hears them. */
export function CharacterVoices({ lang, notify }: { lang: 'es' | 'en'; notify: (m: string, k?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [st, setSt] = useState<{ ready: boolean; voices: { id: string; name: string; sample: boolean }[] } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const audio = useRef<HTMLAudioElement | null>(null);
  const load = () => apiGet<any>('/api/v1/voices').then(setSt).catch(() => {});
  useEffect(() => {
    load();
    return () => audio.current?.pause();
  }, []);
  async function play(id: string) {
    setBusy(id);
    try {
      const r = await fetch(`${BASE_URL}/api/v1/voices/${id}`, { headers: { Authorization: `Bearer ${LOCAL_TOKEN}` } });
      if (!r.ok) throw new Error((await r.json().catch(() => ({}))).error || `HTTP ${r.status}`);
      audio.current?.pause();
      audio.current = new Audio(URL.createObjectURL(await r.blob()));
      await audio.current.play();
      load();
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(null);
    }
  }
  if (!st) return null;
  return (
    <div className="card">
      <h3 style={{ marginTop: 0 }}>{tr('Tu voz, para cada personaje', 'Your voice, for every character')}</h3>
      <div className="cal-sub" style={{ marginBottom: 8 }}>
        {st.ready ? tr('Todas salen de tu grabación. La primera vez tarda uno o dos minutos en prepararlas.', 'They all come from your recording. The first time takes a minute or two.') : tr('Graba tu voz arriba y actívala para que los personajes hablen con ella.', 'Record your voice above and turn it on.')}
      </div>
      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
        {st.voices.map((v) => <button key={v.id} className="btn" disabled={!st.ready || busy !== null} onClick={() => play(v.id)}>{busy === v.id ? <span className="btn-spin" /> : '▶'} {v.name}</button>)}
      </div>
    </div>
  );
}
