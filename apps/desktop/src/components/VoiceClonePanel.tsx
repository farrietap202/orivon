import React, { useEffect, useRef, useState } from 'react';
import { apiGet, apiPost, BASE_URL, LOCAL_TOKEN } from '../lib/api';

type CloneStatus = {
  supported: boolean;
  engine_ready: boolean;
  reference_ready: boolean;
  reference_secs: number;
  install_progress: string | null;
  last_error: string | null;
  tts_engine: string;
};

const READ_TEXT =
  'Hola, soy la voz de Vórtica. Hoy te voy a contar algo que casi nadie sabe: cada día usamos herramientas que cambian el mundo sin darnos cuenta. ' +
  '¿Te imaginas lo que podrías lograr si las conocieras a fondo? Quédate, porque esto te va a sorprender.';

/** Record (or upload) the owner's voice and narrate the videos with a local clone of it. */
export function VoiceClonePanel({ lang, notify, onChange }: { lang: 'es' | 'en'; notify: (msg: string, kind?: 'ok' | 'err' | 'info') => void; onChange?: () => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [st, setSt] = useState<CloneStatus | null>(null);
  const [recording, setRecording] = useState(false);
  const [secs, setSecs] = useState(0);
  const [busy, setBusy] = useState<string | null>(null);
  const [refUrl, setRefUrl] = useState<string | null>(null);
  const recRef = useRef<MediaRecorder | null>(null);
  const chunks = useRef<Blob[]>([]);
  const timer = useRef<number | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  async function load() {
    try {
      setSt(await apiGet<CloneStatus>('/api/v1/voiceclone'));
    } catch {
      /* the API is restarting */
    }
  }
  useEffect(() => {
    load();
    const id = window.setInterval(load, 4000);
    return () => window.clearInterval(id);
  }, []);

  async function upload(blob: Blob, ext: string) {
    setBusy('upload');
    try {
      const res = await fetch(`${BASE_URL}/api/v1/voiceclone/reference?ext=${encodeURIComponent(ext)}`, {
        method: 'POST',
        headers: { Authorization: `Bearer ${LOCAL_TOKEN}`, 'Content-Type': 'application/octet-stream' },
        body: blob,
      });
      const j = await res.json().catch(() => ({}));
      if (!res.ok) throw new Error(j.error || `HTTP ${res.status}`);
      notify(tr(`Tu voz quedó guardada (${j.seconds?.toFixed(1)} s)`, `Your voice was saved (${j.seconds?.toFixed(1)} s)`), 'ok');
      await load();
      await listen();
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(null);
    }
  }

  async function start() {
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, channelCount: 1 } });
      const mime = MediaRecorder.isTypeSupported('audio/webm;codecs=opus') ? 'audio/webm;codecs=opus' : '';
      const rec = new MediaRecorder(stream, mime ? { mimeType: mime } : undefined);
      chunks.current = [];
      rec.ondataavailable = (e) => e.data.size && chunks.current.push(e.data);
      rec.onstop = () => {
        stream.getTracks().forEach((t) => t.stop());
        const type = rec.mimeType || 'audio/webm';
        upload(new Blob(chunks.current, { type }), type.includes('mp4') ? 'm4a' : type.includes('ogg') ? 'ogg' : 'webm');
      };
      rec.start(500);
      recRef.current = rec;
      setRecording(true);
      setSecs(0);
      timer.current = window.setInterval(() => {
        setSecs((s) => {
          if (s + 1 >= 25) stop();
          return s + 1;
        });
      }, 1000);
    } catch (e: any) {
      notify(tr('No se pudo usar el micrófono: ', 'Could not use the microphone: ') + (e.message || e) + tr(' — puedes subir un audio.', ' — you can upload a file.'), 'err');
    }
  }
  function stop() {
    if (timer.current) window.clearInterval(timer.current);
    timer.current = null;
    setRecording(false);
    if (recRef.current && recRef.current.state !== 'inactive') recRef.current.stop();
  }

  async function listen() {
    const res = await fetch(`${BASE_URL}/api/v1/voiceclone/reference`, { headers: { Authorization: `Bearer ${LOCAL_TOKEN}` } });
    if (!res.ok) return;
    if (refUrl) URL.revokeObjectURL(refUrl);
    setRefUrl(URL.createObjectURL(await res.blob()));
  }

  async function install() {
    setBusy('install');
    try {
      const r = await apiPost<{ ok: boolean; message: string }>('/api/v1/voiceclone/install', {});
      notify(r.message, r.ok ? 'info' : 'err');
      await load();
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(null);
    }
  }

  async function useMyVoice(on: boolean) {
    setBusy('engine');
    try {
      await apiPost('/api/v1/voiceclone/enable', { enabled: on });
      notify(on ? tr('Los videos se narrarán con tu voz', 'Videos will be narrated with your voice') : tr('Tu voz quedó desactivada: narra la voz local', 'Your voice is off: the local voice narrates'), 'ok');
      await load();
      onChange?.();
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(null);
    }
  }

  if (!st) return null;
  const installing = !!st.install_progress;
  const ready = st.engine_ready && st.reference_ready;
  const on = st.tts_engine === 'clone' && ready;
  const missing = !st.reference_ready
    ? tr('Primero graba tu voz (abajo).', 'Record your voice first (below).')
    : installing
      ? st.install_progress
      : !st.engine_ready
        ? tr('Tu grabación está guardada. Falta terminar de instalar el motor de voz.', 'Your recording is saved. The voice engine still has to be installed.')
        : null;
  return (
    <div className="card">
      <h3 style={{ marginTop: 0 }}>🎙️ {tr('Tu voz', 'Your voice')}</h3>
      <div style={{ display: 'flex', gap: 14, alignItems: 'center', flexWrap: 'wrap', padding: 12, borderRadius: 10, marginBottom: 12, background: on ? 'rgba(34,197,94,0.12)' : 'rgba(127,127,127,0.10)' }}>
        <button
          role="switch"
          aria-checked={on}
          aria-label={tr('Narrar los videos con mi voz', 'Narrate videos with my voice')}
          disabled={busy !== null || (!ready && !on)}
          onClick={() => useMyVoice(!on)}
          style={{ width: 58, height: 32, borderRadius: 16, border: 'none', cursor: ready ? 'pointer' : 'not-allowed', background: on ? '#22c55e' : '#64748b', position: 'relative', opacity: ready ? 1 : 0.5 }}
        >
          <span style={{ position: 'absolute', top: 4, left: on ? 30 : 4, width: 24, height: 24, borderRadius: 12, background: '#fff', transition: 'left .15s' }} />
        </button>
        <div style={{ flex: 1, minWidth: 220 }}>
          <b>{on ? tr('Activada: los videos se narran con tu voz', 'On: videos are narrated with your voice') : tr('Desactivada: narra la voz local', 'Off: the local voice narrates')}</b>
          <div style={{ fontSize: 12, color: 'var(--muted)' }}>{missing || tr('Puedes activarla o desactivarla cuando quieras; se aplica desde el próximo video.', 'Switch it on or off any time; it applies from the next video.')}</div>
        </div>
        {!st.engine_ready && st.supported && (
          <button className="btn btn-primary" disabled={busy !== null || installing} onClick={install}>
            {(installing || busy === 'install') && <span className="btn-spin" />}
            {installing ? tr('Instalando…', 'Installing…') : tr('Instalar motor de voz (~6 GB)', 'Install voice engine (~6 GB)')}
          </button>
        )}
      </div>
      {st.last_error && <div style={{ fontSize: 12, color: '#f59e0b', marginBottom: 8 }}>⚠️ {tr('Último problema con tu voz', 'Last problem with your voice')}: {st.last_error.slice(0, 300)}</div>}
      <div style={{ fontSize: 12, color: 'var(--muted)' }}>
        {tr(
          'Graba 15–25 segundos leyendo el texto con tu tono natural, en un lugar silencioso. La IA local (Chatterbox, en tu tarjeta gráfica) aprende tu timbre y narra los videos con tu voz. No sale de tu PC.',
          'Record 15–25 seconds reading the text in your natural tone, somewhere quiet. The local AI (Chatterbox, on your GPU) learns your timbre and narrates the videos with your voice. It never leaves your PC.'
        )}
      </div>
      <div style={{ margin: '10px 0', padding: 10, borderRadius: 8, background: 'rgba(255,255,255,0.04)', fontSize: 13, lineHeight: 1.5 }}>“{READ_TEXT}”</div>
      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center', fontSize: 13 }}>
        {!recording ? (
          <button className="btn btn-primary" disabled={busy !== null} onClick={start}>
            ● {st.reference_ready ? tr('Grabar de nuevo', 'Record again') : tr('Grabar mi voz', 'Record my voice')}
          </button>
        ) : (
          <button className="btn btn-danger" onClick={stop}>
            ■ {tr('Detener', 'Stop')} · {secs}s / 25s
          </button>
        )}
        <button className="btn" disabled={busy !== null || recording} onClick={() => fileRef.current?.click()}>
          ⤒ {tr('Subir audio', 'Upload audio')}
        </button>
        <input
          ref={fileRef}
          type="file"
          accept="audio/*"
          style={{ display: 'none' }}
          onChange={(e) => {
            const f = e.target.files?.[0];
            if (f) upload(f, f.name.split('.').pop() || 'wav');
            e.target.value = '';
          }}
        />
        {busy === 'upload' && <span className="btn-spin" />}
        {st.reference_ready && (
          <>
            <span>✅ {tr('Muestra guardada', 'Sample saved')} ({st.reference_secs}s)</span>
            <button className="btn" onClick={listen}>▶ {tr('Escuchar', 'Listen')}</button>
          </>
        )}
        {refUrl && <audio src={refUrl} controls autoPlay style={{ height: 32 }} />}
      </div>
      {!st.supported && <div style={{ marginTop: 10, fontSize: 13 }}>⚠️ {tr('La clonación de voz no está disponible en este equipo', 'Voice cloning is not available on this computer')}</div>}
      {st.engine_ready && st.reference_ready && (
        <div style={{ fontSize: 11, color: 'var(--muted)', marginTop: 6 }}>
          {tr('Usa "Escuchar muestra" (arriba) para oír cómo suena tu voz clonada. Tarda más la primera vez.', 'Use "Play sample" (above) to hear your cloned voice. The first time takes longer.')}
        </div>
      )}
    </div>
  );
}
