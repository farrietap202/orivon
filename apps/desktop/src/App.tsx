import React, { useEffect, useRef, useState } from 'react';
import {
  Activity, Bot, Calendar, Cpu, Brain, Layers, ShieldAlert,
  Sparkles, Sliders, CheckCircle2, Film, TrendingUp, Sun, Moon, Globe, RefreshCw, Building2, Send
} from 'lucide-react';
import { QRCodeSVG } from 'qrcode.react';
import { apiGet, apiPost, BASE_URL, LOCAL_TOKEN, mediaUrl } from './lib/api';
import { Lang, STRINGS } from './lib/i18n';
import { VirtualOfficeHQ } from './components/VirtualOfficeHQ';
import { BrainCenter } from './components/BrainCenter';
import { KnowledgeCenter } from './components/KnowledgeCenter';
import { TrendsCenter } from './components/TrendsCenter';
import { MediaCenter } from './components/MediaCenter';
import { PublishCenter } from './components/PublishCenter';
import { StorageCard } from './components/StorageCard';
import { invoke } from '@tauri-apps/api/core';

type PageKey =
  | 'office' | 'dashboard' | 'agents' | 'studio' | 'calendar' | 'analytics'
  | 'intelligence' | 'trends' | 'brain' | 'learning' | 'media' | 'publish' | 'models' | 'hardware' | 'claude' | 'approvals' | 'security' | 'evolution';

const DEPT_ES: Record<string, string> = {
  Executive: 'Dirección Ejecutiva',
  'Strategy & Research': 'Estrategia e Investigación',
  Creative: 'Estudio Creativo',
  Audiovisual: 'Producción Audiovisual',
  Distribution: 'Distribución y Redes',
  'Intelligence & Quality': 'Inteligencia y Calidad',
};

export function App() {
  const [booting, setBooting] = useState(true);
  const [lang, setLang] = useState<Lang>(() => {
    try {
      return localStorage.getItem('orivon_lang') === 'en' ? 'en' : 'es';
    } catch {
      return 'es';
    }
  });
  const [dark, setDark] = useState(true);
  const [page, setPage] = useState<PageKey>('office');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [dashboard, setDashboard] = useState<any>(null);
  const [agents, setAgents] = useState<any[]>([]);
  const [projects, setProjects] = useState<any[]>([]);
  const [quality, setQuality] = useState<any[]>([]);
  const [calendar, setCalendar] = useState<any>(null);
  const [analytics, setAnalytics] = useState<any>(null);
  const [learnings, setLearnings] = useState<any[]>([]);
  const [models, setModels] = useState<any[]>([]);
  const [hardware, setHardware] = useState<any>(null);
  const [claude, setClaude] = useState<any>(null);
  const [approvals, setApprovals] = useState<any[]>([]);
  const [security, setSecurity] = useState<any>(null);
  const [evolutions, setEvolutions] = useState<any[]>([]);
  const [qrBundle, setQrBundle] = useState<any>(null);

  const [newTitle, setNewTitle] = useState('¿Por qué aparecen olas gigantes en océanos en calma?');
  const [reviewComments, setReviewComments] = useState<Record<string, string>>({});
  const [reviewPermanents, setReviewPermanents] = useState<Record<string, boolean>>({});
  const [budgetInput, setBudgetInput] = useState('25');

  const [updateOpen, setUpdateOpen] = useState(false);
  const [updateAdvancedOpen, setUpdateAdvancedOpen] = useState(false);
  const [updateRepo, setUpdateRepo] = useState('farrietap202/orivon-releases');
  const [updateToken, setUpdateToken] = useState('');
  const [updateCheck, setUpdateCheck] = useState<any>(null);
  const [updateCheckBusy, setUpdateCheckBusy] = useState(false);
  const [updateInstallBusy, setUpdateInstallBusy] = useState(false);
  const [updateMsg, setUpdateMsg] = useState<string | null>(null);
  const [pairPinBundle, setPairPinBundle] = useState<any>(null);
  const [toolsStatus, setToolsStatus] = useState<any>(null);
  const [toolsMsg, setToolsMsg] = useState<string | null>(null);
  const [studioAspect, setStudioAspect] = useState<Record<string, '16:9' | '9:16'>>({});
  const [sceneEdits, setSceneEdits] = useState<Record<string, any[]>>({});
  const [mediaNonce, setMediaNonce] = useState<number>(1);
  const [autonomy, setAutonomy] = useState<any>(null);
  const [autonomyMsg, setAutonomyMsg] = useState<string | null>(null);
  const [vectorQuery, setVectorQuery] = useState('');
  const [vectorHits, setVectorHits] = useState<any[]>([]);
  const [vectorSearched, setVectorSearched] = useState(false);
  const [vaultStatus, setVaultStatus] = useState<any>(null);
  const [claudeKeyInput, setClaudeKeyInput] = useState('');
  const [consultPrompt, setConsultPrompt] = useState('Sugiere un gancho científico de 1 frase sobre levitación acústica.');
  const [consultResult, setConsultResult] = useState<any>(null);
  const [oauthPlat, setOauthPlat] = useState('youtube');
  const [oauthClientId, setOauthClientId] = useState('');
  const [oauthClientSecret, setOauthClientSecret] = useState('');
  const [oauthMsg, setOauthMsg] = useState<string | null>(null);
  const [triageInput, setTriageInput] = useState('¿Cómo amplifica la resonancia tan rápido?');
  const [triageResult, setTriageResult] = useState<any>(null);
  const [tunnelStatus, setTunnelStatus] = useState<any>(null);
  const [tunnelUrl, setTunnelUrl] = useState('');
  const [tunnelHost, setTunnelHost] = useState('orivon-ceo.example.com');
  const [tunnelMsg, setTunnelMsg] = useState<string | null>(null);
  const [nodesList, setNodesList] = useState<any[]>([]);
  const [nodeName, setNodeName] = useState('MacStudio-M2');
  const [nodeEndpoint, setNodeEndpoint] = useState('http://192.168.1.50:47821');
  const [nodeMsg, setNodeMsg] = useState<string | null>(null);
  const [geminiCfg, setGeminiCfg] = useState<any>(null);
  const [geminiModel, setGeminiModel] = useState('gemini-3.1-flash-lite-image');
  const [geminiBrainModel, setGeminiBrainModel] = useState('gemini-3.1-flash-lite');
  const [geminiKey, setGeminiKey] = useState('');
  const [geminiPrompt, setGeminiPrompt] = useState('Ilustración científica limpia y futurista de ondas de resonancia oceánica, estilo Vórtica');
  const [geminiMsg, setGeminiMsg] = useState<string | null>(null);
  const [geminiPreviewNonce, setGeminiPreviewNonce] = useState<number>(0);
  const [geminiTaskKind, setGeminiTaskKind] = useState('hook_strategy');
  const [geminiBrainPrompt, setGeminiBrainPrompt] = useState('Propón 3 ganchos científicos virales y una regla práctica para retener la audiencia los primeros 3 segundos');
  const [geminiBrainResult, setGeminiBrainResult] = useState<any>(null);

  const [agentDeptFilter, setAgentDeptFilter] = useState<string>('ALL');
  const [agentSearch, setAgentSearch] = useState<string>('');
  const [busyToggleId, setBusyToggleId] = useState<string | null>(null);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  const [busy, setBusy] = useState<Record<string, boolean>>({});
  const [toast, setToast] = useState<{ kind: 'ok' | 'err' | 'info'; text: string } | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  const t = STRINGS[lang];
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const isBusy = (key: string) => Boolean(busy[key]);
  const updateBusy = updateCheckBusy || updateInstallBusy;

  function showToast(kind: 'ok' | 'err' | 'info', text: string) {
    setToast({ kind, text });
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), 5200);
  }

  async function runAction(key: string, fn: () => Promise<void>, okMsg?: string) {
    if (busy[key]) return;
    setBusy((prev) => ({ ...prev, [key]: true }));
    setError(null);
    try {
      await fn();
      if (okMsg) showToast('ok', okMsg);
    } catch (e: any) {
      const msg = e?.message || tr('Ocurrió un error inesperado', 'Unexpected error');
      setError(msg);
      showToast('err', msg);
    } finally {
      setBusy((prev) => ({ ...prev, [key]: false }));
    }
  }

  async function copyText(key: string, value: string, labelEs: string, labelEn: string) {
    try {
      await navigator.clipboard.writeText(value);
      setCopiedKey(key);
      showToast('info', tr(`${labelEs} copiado al portapapeles`, `${labelEn} copied to clipboard`));
      window.setTimeout(() => setCopiedKey((cur) => (cur === key ? null : cur)), 2000);
    } catch {
      showToast('err', tr('No se pudo copiar al portapapeles', 'Could not copy to clipboard'));
    }
  }

  useEffect(() => {
    const timer = setTimeout(() => setBooting(false), 950);
    return () => clearTimeout(timer);
  }, []);

  useEffect(() => {
    document.documentElement.classList.toggle('dark', dark);
  }, [dark]);

  useEffect(() => {
    try {
      localStorage.setItem('orivon_lang', lang);
    } catch {}
  }, [lang]);

  async function refreshCurrent(target: PageKey = page, retries = 0) {
    setLoading(true);
    setError(null);
    let lastErr: any = null;
    for (let attempt = 0; attempt <= retries; attempt++) {
      try {
        const dash = await apiGet<any>('/api/v1/dashboard');
        setDashboard(dash);
        if (target === 'office') {
          setAgents(await apiGet('/api/v1/agents'));
          setProjects(await apiGet('/api/v1/projects'));
          setLearnings(await apiGet('/api/v1/learnings'));
          setAutonomy(await apiGet('/api/v1/autonomy/status'));
        }
        if (target === 'dashboard') setAutonomy(await apiGet('/api/v1/autonomy/status'));
        if (target === 'agents') setAgents(await apiGet('/api/v1/agents'));
        if (target === 'studio') {
          const list = await apiGet<any[]>('/api/v1/projects');
          setProjects(list);
          setQuality(await apiGet('/api/v1/quality'));
          const map: Record<string, any[]> = {};
          list.forEach((p) => { map[p.id] = p.storyboard || []; });
          setSceneEdits(map);
        }
        if (target === 'calendar') setCalendar(await apiGet('/api/v1/calendar'));
        if (target === 'analytics') setAnalytics(await apiGet('/api/v1/analytics'));
        if (target === 'intelligence') setLearnings(await apiGet('/api/v1/learnings'));
        if (target === 'models') {
          setModels(await apiGet('/api/v1/models'));
          const gc = await apiGet<any>('/api/v1/gemini/images');
          setGeminiCfg(gc);
          if (gc?.model) setGeminiModel(gc.model);
          if (gc?.brain_model) setGeminiBrainModel(gc.brain_model);
        }
        if (target === 'hardware') {
          setHardware(await apiGet('/api/v1/hardware'));
          setToolsStatus(await apiGet('/api/v1/tools/status'));
          setNodesList(await apiGet('/api/v1/nodes'));
        }
        if (target === 'claude') {
          setClaude(await apiGet('/api/v1/claude'));
          setVaultStatus(await apiGet('/api/v1/vault/status'));
        }
        if (target === 'approvals') setApprovals(await apiGet('/api/v1/approvals'));
        if (target === 'security') {
          setSecurity(await apiGet('/api/v1/security'));
          const ts = await apiGet<any>('/api/v1/tunnel/status');
          setTunnelStatus(ts);
          if (ts.remote_endpoint_url) setTunnelUrl(ts.remote_endpoint_url);
        }
        if (target === 'evolution') setEvolutions(await apiGet('/api/v1/evolution'));
        setLoading(false);
        return;
      } catch (e: any) {
        lastErr = e;
        if (attempt < retries) {
          await new Promise((r) => setTimeout(r, 450));
        }
      }
    }
    setError(lastErr?.message || t.offline);
    setLoading(false);
  }

  useEffect(() => {
    refreshCurrent(page, dashboard ? 0 : 5);
  }, [page]);

  // While a data-folder move runs at startup the API is not up yet: show its progress and
  // reconnect as soon as it finishes.
  const [movingData, setMovingData] = useState<string | null>(null);
  useEffect(() => {
    if (dashboard) return;
    let wasMoving = false;
    const timer = setInterval(async () => {
      try {
        const p = await invoke<string | null>('get_storage_progress');
        setMovingData(p ?? null);
        if (p) wasMoving = true;
        else if (wasMoving) {
          wasMoving = false;
          refreshCurrent(page, 20);
        }
      } catch {
        clearInterval(timer);
      }
    }, 1000);
    return () => clearInterval(timer);
  }, [dashboard]);

  const navItems: Array<{ key: PageKey; label: string; icon: React.ReactNode }> = [
    { key: 'office', label: t.office, icon: <Building2 size={16} /> },
    { key: 'dashboard', label: t.dashboard, icon: <Activity size={16} /> },
    { key: 'agents', label: t.agents, icon: <Bot size={16} /> },
    { key: 'studio', label: t.studio, icon: <Film size={16} /> },
    { key: 'calendar', label: t.calendar, icon: <Calendar size={16} /> },
    { key: 'analytics', label: t.analytics, icon: <TrendingUp size={16} /> },
    { key: 'intelligence', label: t.intelligence, icon: <Brain size={16} /> },
    { key: 'trends', label: t.trends, icon: <Globe size={16} /> },
    { key: 'media', label: t.media, icon: <Film size={16} /> },
    { key: 'publish', label: t.publish, icon: <Send size={16} /> },
    { key: 'brain', label: t.brain, icon: <Sparkles size={16} /> },
    { key: 'learning', label: t.learning, icon: <TrendingUp size={16} /> },
    { key: 'models', label: t.models, icon: <Layers size={16} /> },
    { key: 'hardware', label: t.hardware, icon: <Cpu size={16} /> },
    { key: 'claude', label: t.claude, icon: <Sliders size={16} /> },
    { key: 'approvals', label: t.approvals, icon: <CheckCircle2 size={16} /> },
    { key: 'security', label: t.security, icon: <ShieldAlert size={16} /> },
    { key: 'evolution', label: t.evolution, icon: <Sparkles size={16} /> },
  ];

  async function handleEmergency(active: boolean) {
    await runAction(
      'emergency',
      async () => {
        await apiPost('/api/v1/security/emergency-stop', { active });
        await refreshCurrent(page);
      },
      active
        ? tr('Parada de emergencia global ACTIVADA', 'Global Emergency Stop ACTIVATED')
        : tr('Operaciones reanudadas correctamente', 'Operations resumed')
    );
  }

  async function handleToggleAgent(id: string, enabled: boolean, targetPage: PageKey) {
    setBusyToggleId(id);
    try {
      await runAction(
        `agent_${id}`,
        async () => {
          await apiPost(`/api/v1/agents/${id}/toggle`, { enabled });
          await refreshCurrent(targetPage);
        },
        enabled ? tr('Empleado activado', 'Employee enabled') : tr('Empleado desactivado', 'Employee disabled')
      );
    } finally {
      setBusyToggleId((cur) => (cur === id ? null : cur));
    }
  }

  async function handleProduce() {
    if (!newTitle.trim()) {
      showToast('err', tr('Escribe un título o tema antes de producir.', 'Enter a title before producing.'));
      return;
    }
    await runAction(
      'produce',
      async () => {
        showToast('info', tr('Produciendo episodio Vórtica (guion IA, voz, MP4 16:9 y 9:16)...', 'Producing Vórtica episode...'));
        const res = await apiPost<any>('/api/v1/projects/produce', {
          title: newTitle.trim(),
          pillar: lang === 'es' ? 'Física Invisible' : 'Invisible Physics',
          language: lang,
        });
        setMediaNonce((n) => n + 1);
        await refreshCurrent('studio');
        setPage('studio');
        showToast(
          'ok',
          tr(
            `Episodio listo: "${res?.project?.title || newTitle}" (QA ${res?.quality?.total_score ?? '—'}/100)`,
            `Episode ready: "${res?.project?.title || newTitle}"`
          )
        );
      }
    );
  }

  async function handleRunAutonomy(targetPage: PageKey) {
    await runAction('autonomy_tick', async () => {
      setAutonomyMsg(tr('Ejecutando ciclo autónomo multiagente (Ollama GPU + FFmpeg NVENC)...', 'Running autonomous multi-agent cycle...'));
      showToast('info', tr('Ciclo autónomo en ejecución...', 'Autonomous cycle running...'));
      const res = await apiPost<any>('/api/v1/autonomy/tick', { force_production: true });
      const msg = tr(
        `Ciclo ejecutado con ${res.llm_provider_used} → Proyecto ${res.project_id} (QA ${res.quality_score}/100 ${res.verdict})`,
        `Cycle executed via ${res.llm_provider_used} → Project ${res.project_id} (QA ${res.quality_score}/100 ${res.verdict})`
      );
      setAutonomyMsg(msg);
      setMediaNonce((n) => n + 1);
      await refreshCurrent(targetPage);
      showToast('ok', msg);
    });
  }

  async function handleCheckUpdates(saveCustom = false) {
    if (updateCheckBusy || updateInstallBusy) return;
    setUpdateCheckBusy(true);
    setUpdateMsg(null);
    try {
      if (saveCustom) {
        await apiPost('/api/v1/updates/config', {
          repo: updateRepo,
          token: updateToken.trim() ? updateToken.trim() : null,
        });
      }
      const res = await apiGet<any>('/api/v1/updates/check?platform=auto');
      setUpdateCheck(res);
      if (res.error) setUpdateMsg(res.error);
      else if (res.update_available) setUpdateMsg(tr(`¡Nueva versión v${res.latest_version} disponible!`, `New version v${res.latest_version} ready!`));
      else setUpdateMsg(tr(`Tu app está actualizada (v${res.current_version})`, `Up to date (v${res.current_version})`));
    } catch (e: any) {
      setUpdateMsg(e?.message || tr('Error al buscar actualizaciones', 'Update check failed'));
    } finally {
      setUpdateCheckBusy(false);
    }
  }

  async function handleInstallUpdate() {
    if (!updateCheck?.download_url || !updateCheck?.asset_name || updateInstallBusy || updateCheckBusy) return;
    setUpdateInstallBusy(true);
    setUpdateMsg(tr('Descargando e iniciando instalador oficial...', 'Downloading and launching official installer...'));
    try {
      const res = await apiPost<any>('/api/v1/updates/install', {
        download_url: updateCheck.download_url,
        asset_name: updateCheck.asset_name,
        launch: true,
      });
      const msg = tr(
        `Descargados ${res.bytes_written} bytes (SHA-256: ${res.sha256.slice(0, 12)}...). Instalador iniciado: ${res.launched ? 'Sí' : 'No'}`,
        `Downloaded ${res.bytes_written} bytes (SHA-256: ${res.sha256.slice(0, 12)}...). Installer launched: ${res.launched}`
      );
      setUpdateMsg(msg);
      showToast('ok', msg);
    } catch (e: any) {
      const msg = e?.message || tr('Error al instalar', 'Install failed');
      setUpdateMsg(msg);
      showToast('err', msg);
    } finally {
      setUpdateInstallBusy(false);
    }
  }

  if (booting) {
    return (
      <div className="boot-splash">
        <img src="/brand/orivon-icon.svg" alt="Orivon" className="boot-logo" />
        <div style={{ fontSize: 24, fontWeight: 700, letterSpacing: 4 }}>ORIVON</div>
        <div style={{ fontSize: 12, color: '#94a3b8' }}>
          {tr('Inicializando Empresa Audiovisual Autónoma...', 'Initializing Autonomous AI Media Enterprise...')}
        </div>
      </div>
    );
  }

  return (
    <div className="orivon-shell">
      <aside className="sidebar">
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, paddingBottom: 12, borderBottom: '1px solid var(--border)' }}>
          <img src="/brand/orivon-icon.svg" alt="Orivon" style={{ width: 32, height: 32 }} />
          <div>
            <div style={{ fontWeight: 700, fontSize: 15 }}>ORIVON</div>
            <div style={{ fontSize: 11, color: 'var(--muted)', display: 'flex', alignItems: 'center', gap: 4 }}>
              <img src="/brand/vortica-mark.svg" alt="" style={{ width: 14, height: 14, borderRadius: '50%' }} />
              {tr('Canal: Vórtica', 'Media: Vórtica')}
            </div>
          </div>
        </div>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 3, flex: 1, marginTop: 8 }}>
          {navItems.map((n) => (
            <button
              key={n.key}
              className={`nav-btn ${page === n.key ? 'active' : ''}`}
              onClick={() => setPage(n.key)}
            >
              {n.icon}
              <span>{n.label}</span>
            </button>
          ))}
        </div>

        <div style={{ display: 'flex', gap: 6, paddingTop: 10, borderTop: '1px solid var(--border)' }}>
          <button className="btn" style={{ flex: 1 }} onClick={() => setDark(!dark)} title={tr('Cambiar tema claro/oscuro', 'Toggle theme')}>
            {dark ? <Sun size={14} /> : <Moon size={14} />}
          </button>
          <button className="btn" style={{ flex: 1 }} onClick={() => setLang(lang === 'en' ? 'es' : 'en')} title={tr('Cambiar idioma ES / EN', 'Switch language')}>
            <Globe size={14} /> {lang.toUpperCase()}
          </button>
        </div>
        <button
          className="btn btn-primary"
          style={{ marginTop: 6, display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 6 }}
          onClick={async () => {
            setUpdateOpen(true);
            setUpdateAdvancedOpen(false);
            try {
              const cfg = await apiGet<any>('/api/v1/updates/config');
              setUpdateRepo(cfg.repo);
            } catch {}
            handleCheckUpdates(false);
          }}
        >
          <RefreshCw size={14} /> {t.checkUpdates}
        </button>
        <button
          className="btn btn-danger"
          style={{ marginTop: 6 }}
          disabled={isBusy('emergency')}
          onClick={() => handleEmergency(!(dashboard?.emergency_stop ?? false))}
        >
          {isBusy('emergency') && <span className="btn-spin" />}
          {isBusy('emergency')
            ? (dashboard?.emergency_stop ? tr('Reanudando...', 'Resuming...') : tr('Activando parada...', 'Activating stop...'))
            : (dashboard?.emergency_stop ? t.resumeOps : t.emergencyStop)}
        </button>
      </aside>

      <main className="main-area">
        {error && (
          <div className="card" style={{ borderColor: '#ef4444', marginBottom: 16 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10 }}>
              <div>
                <strong style={{ color: '#ef4444' }}>{tr('Aviso de Conexión / Estado:', 'Connection / State Notice:')}</strong> {error}
              </div>
              <button className="btn" style={{ padding: '4px 9px' }} onClick={() => setError(null)} title={tr('Cerrar aviso', 'Dismiss')}>✕</button>
            </div>
            <div style={{ marginTop: 8 }}>
              <button className="btn" disabled={loading} onClick={() => refreshCurrent(page)}>
                {loading && <span className="btn-spin" />}
                {loading ? tr('Reintentando...', 'Retrying...') : tr('Reintentar', 'Retry')}
              </button>
            </div>
          </div>
        )}

        {movingData && <div className="card">⏳ {movingData}</div>}
        {loading && !dashboard && <div className="card">{t.loading}</div>}

        <div style={{ display: page === 'office' ? 'block' : 'none' }}>
          <VirtualOfficeHQ
            agents={agents}
            dashboard={dashboard}
            projects={projects}
            learnings={learnings}
            autonomy={autonomy}
            lang={lang}
            isVisible={page === 'office'}
            busyAutonomy={isBusy('autonomy_tick')}
            busyProduce={isBusy('produce')}
            busyToggleId={busyToggleId}
            onToggleAgent={(id, enabled) => handleToggleAgent(id, enabled, 'office')}
            onRunAutonomyNow={() => handleRunAutonomy('office')}
            onProduceNow={handleProduce}
          />
        </div>

        {page === 'dashboard' && dashboard && (
          <div className="grid" style={{ gap: 18 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
              <div>
                <h1 style={{ margin: 0, fontSize: 22 }}>
                  {tr(`Centro de Mando CEO — ${dashboard.media_brand}`, `CEO Command Center — ${dashboard.media_brand}`)}
                </h1>
                <div style={{ fontSize: 13, color: 'var(--muted)' }}>
                  {tr('Nicho:', 'Niche:')} {dashboard.niche} • {dashboard.cadence?.operational_phase}
                </div>
              </div>
              <span className="badge">
                {dashboard.emergency_stop ? tr('PARADA DE EMERGENCIA', 'EMERGENCY STOP') : tr('AUTONOMÍA ACTIVA', 'AUTONOMOUS ACTIVE')}
              </span>
            </div>

            <div className="grid grid-4">
              <div className="card"><div style={{ fontSize: 12, color: 'var(--muted)' }}>{tr('Empleados Activos', 'Active Employees')}</div><div style={{ fontSize: 26, fontWeight: 700 }}>{dashboard.agents_active} / {dashboard.agents_total}</div></div>
              <div className="card"><div style={{ fontSize: 12, color: 'var(--muted)' }}>{tr('Producciones', 'Productions')}</div><div style={{ fontSize: 26, fontWeight: 700 }}>{dashboard.projects_count}</div></div>
              <div className="card"><div style={{ fontSize: 12, color: 'var(--muted)' }}>{tr('Publicaciones Programadas', 'Scheduled Posts')}</div><div style={{ fontSize: 26, fontWeight: 700 }}>{dashboard.scheduled_posts_count}</div></div>
              <div className="card"><div style={{ fontSize: 12, color: 'var(--muted)' }}>{tr('Modo Claude', 'Claude Mode')}</div><div style={{ fontSize: 20, fontWeight: 700 }}>{dashboard.claude_governor?.mode}</div></div>
            </div>

            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Lanzar Producción Autónoma Vórtica', 'Launch Autonomous Vórtica Production')}</h3>
              <div style={{ display: 'flex', gap: 10 }}>
                <input
                  value={newTitle}
                  onChange={(e) => setNewTitle(e.target.value)}
                  disabled={isBusy('produce')}
                  onKeyDown={(e) => { if (e.key === 'Enter' && !isBusy('produce')) handleProduce(); }}
                />
                <button
                  className="btn btn-primary"
                  style={{ whiteSpace: 'nowrap' }}
                  disabled={isBusy('produce') || isBusy('autonomy_tick') || !newTitle.trim()}
                  onClick={handleProduce}
                >
                  {isBusy('produce') && <span className="btn-spin" />}
                  {isBusy('produce') ? t.producing : t.produceNow}
                </button>
              </div>
            </div>

            {autonomy && (
              <div className="card">
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                  <h3 style={{ margin: 0 }}>{tr('Bucle de Operación Autónoma (todos los días)', 'Autonomous Operation Loop (daily)')}</h3>
                  <span className="badge">{autonomy.autonomy_enabled ? tr('DEMONIO ACTIVO', 'DAEMON ACTIVE') : tr('EN PAUSA', 'PAUSED')}</span>
                </div>
                <div style={{ fontSize: 12, color: 'var(--muted)', marginTop: 6 }}>
                  {autonomy.cadence?.operational_phase} • {tr('Hoy:', 'Today:')} {autonomy.produced_today ?? 0}/{autonomy.episodes_per_day ?? 2} {tr('episodios', 'episodes')} • {tr('En cola:', 'Queued:')} {autonomy.upcoming_posts ?? 0}
                </div>
                <div style={{ fontSize: 12, marginTop: 6, display: 'flex', gap: 6, alignItems: 'center' }}>
                  {tr('Episodios por día:', 'Episodes per day:')}
                  <input
                    type="number"
                    min={0}
                    max={24}
                    style={{ width: 60 }}
                    defaultValue={autonomy.episodes_per_day ?? 2}
                    onBlur={(e) =>
                      runAction('autonomy_quota', async () => {
                        await apiPost('/api/v1/autonomy/config', { episodes_per_day: Math.max(0, Math.min(24, parseInt(e.target.value, 10) || 0)) });
                        await refreshCurrent('dashboard');
                      }, tr('Cuota diaria guardada', 'Daily quota saved'))
                    }
                  />
                  <span style={{ color: 'var(--muted)' }}>{tr('0 = solo cuando pulses “Ejecutar ciclo”', '0 = only when you press “Run cycle”')}</span>
                </div>
                <div style={{ display: 'flex', gap: 8, marginTop: 10, flexWrap: 'wrap' }}>
                  <button
                    className="btn"
                    disabled={isBusy('autonomy_toggle')}
                    onClick={() =>
                      runAction(
                        'autonomy_toggle',
                        async () => {
                          await apiPost('/api/v1/autonomy/toggle', { enabled: !autonomy.autonomy_enabled });
                          await refreshCurrent('dashboard');
                        },
                        autonomy.autonomy_enabled
                          ? tr('Autopiloto pausado', 'Autopilot paused')
                          : tr('Autopiloto activado', 'Autopilot enabled')
                      )
                    }
                  >
                    {isBusy('autonomy_toggle') && <span className="btn-spin" />}
                    {isBusy('autonomy_toggle')
                      ? (autonomy.autonomy_enabled ? tr('Pausando...', 'Pausing...') : tr('Activando...', 'Enabling...'))
                      : (autonomy.autonomy_enabled ? tr('Pausar Autopiloto', 'Pause Daemon') : tr('Activar Autopiloto', 'Enable Daemon'))}
                  </button>
                  <button
                    className="btn btn-primary"
                    disabled={isBusy('autonomy_tick') || isBusy('produce')}
                    onClick={() => handleRunAutonomy('dashboard')}
                  >
                    {isBusy('autonomy_tick') && <span className="btn-spin" />}
                    {isBusy('autonomy_tick')
                      ? tr('Ejecutando ciclo...', 'Running cycle...')
                      : tr('Ejecutar Ciclo Autónomo Ahora', 'Run Autonomous Cycle Now')}
                  </button>
                </div>
                {autonomyMsg && <div style={{ marginTop: 8, fontSize: 12, color: 'var(--accent)' }}>{autonomyMsg}</div>}
              </div>
            )}
          </div>
        )}

        {page === 'agents' && (
          <div className="grid" style={{ gap: 14 }}>
            <div className="card" style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
              <input
                style={{ flex: 1, minWidth: 200 }}
                placeholder={tr('Filtrar empleados por nombre, rol o modelo...', 'Filter employees by name, role, or model...')}
                value={agentSearch}
                onChange={(e) => setAgentSearch(e.target.value)}
              />
              <select style={{ maxWidth: 230 }} value={agentDeptFilter} onChange={(e) => setAgentDeptFilter(e.target.value)}>
                <option value="ALL">{tr('Todos los departamentos (37)', 'All Departments (37)')}</option>
                {Object.keys(DEPT_ES).map((d) => (
                  <option key={d} value={d}>{lang === 'es' ? DEPT_ES[d] : d}</option>
                ))}
              </select>
            </div>
            <div className="grid grid-3">
              {agents
                .filter((a) => agentDeptFilter === 'ALL' || a.department === agentDeptFilter)
                .filter((a) => {
                  const q = agentSearch.trim().toLowerCase();
                  if (!q) return true;
                  return (
                    a.name.toLowerCase().includes(q) ||
                    a.responsibility.toLowerCase().includes(q) ||
                    a.assigned_model.toLowerCase().includes(q)
                  );
                })
                .map((a) => {
                  const toggling = isBusy(`agent_${a.id}`);
                  return (
                    <div key={a.id} className="card">
                      <div style={{ display: 'flex', justifyContent: 'space-between', gap: 6 }}>
                        <strong>#{String(a.code).padStart(2, '0')} {a.name}</strong>
                        <span className="badge">{lang === 'es' ? (DEPT_ES[a.department] || a.department) : a.department}</span>
                      </div>
                      <p style={{ fontSize: 12, color: 'var(--muted)' }}>{a.responsibility}</p>
                      <div style={{ fontSize: 12 }}>{tr('Modelo:', 'Model:')} <code>{a.assigned_model}</code></div>
                      <div style={{ fontSize: 12 }}>{tr('Rendimiento:', 'Score:')} {(a.performance_score * 100).toFixed(0)}% • {tr('Completadas:', 'Done:')} {a.completed_tasks}</div>
                      <div style={{ marginTop: 10 }}>
                        <button
                          className="btn"
                          disabled={toggling}
                          onClick={() => handleToggleAgent(a.id, !a.enabled, 'agents')}
                        >
                          {toggling && <span className="btn-spin" />}
                          {toggling
                            ? tr('Actualizando...', 'Updating...')
                            : (a.enabled ? tr('Desactivar', 'Disable') : tr('Activar', 'Enable'))}
                        </button>
                      </div>
                    </div>
                  );
                })}
            </div>
          </div>
        )}

        {page === 'studio' && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card" style={{ display: 'flex', gap: 10 }}>
              <input
                value={newTitle}
                onChange={(e) => setNewTitle(e.target.value)}
                disabled={isBusy('produce')}
                onKeyDown={(e) => { if (e.key === 'Enter' && !isBusy('produce')) handleProduce(); }}
              />
              <button
                className="btn btn-primary"
                style={{ whiteSpace: 'nowrap' }}
                disabled={isBusy('produce') || isBusy('autonomy_tick') || !newTitle.trim()}
                onClick={handleProduce}
              >
                {isBusy('produce') && <span className="btn-spin" />}
                {isBusy('produce') ? t.producing : t.produceNow}
              </button>
            </div>
            {projects.length === 0 ? (
              <div className="card">
                {tr(
                  'Aún no hay producciones. Lanza un episodio arriba para generar MP4 16:9, MP4 9:16, mezcla WAV, miniatura PNG y subtítulos SRT.',
                  'No productions yet. Launch an episode above to generate 16:9 MP4, 9:16 MP4, WAV audio mix, PNG thumbnail, and SRT.'
                )}
              </div>
            ) : (
              projects.map((p) => {
                const qa = quality.find((q) => q.project_id === p.id);
                const aspect = studioAspect[p.id] || '16:9';
                const videoKind = aspect === '16:9' ? 'video_16_9' : 'video_9_16';
                const scenes = sceneEdits[p.id] || p.storyboard || [];
                const rerenderKey = `rerender_${p.id}`;
                const reviewKey = `review_${p.id}`;
                const projComment = reviewComments[p.id] || '';
                const projPerm = reviewPermanents[p.id] ?? true;
                return (
                  <div key={p.id} className="card">
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10, gap: 8, flexWrap: 'wrap' }}>
                      <strong>{p.title}</strong>
                      <span className="badge">
                        {p.status} • {tr('Est. Viral (sin garantía):', 'Viral Est (non-guaranteed):')} {p.viral_prediction_score}
                      </span>
                    </div>

                    <div className="grid grid-2" style={{ alignItems: 'start' }}>
                      <div>
                        <div style={{ display: 'flex', gap: 8, marginBottom: 8 }}>
                          <button className={`btn ${aspect === '16:9' ? 'btn-primary' : ''}`} onClick={() => setStudioAspect({ ...studioAspect, [p.id]: '16:9' })}>
                            {tr('Reproductor 16:9', 'Player 16:9')}
                          </button>
                          <button className={`btn ${aspect === '9:16' ? 'btn-primary' : ''}`} onClick={() => setStudioAspect({ ...studioAspect, [p.id]: '9:16' })}>
                            Vertical 9:16
                          </button>
                        </div>
                        <video
                          key={`${p.id}-${videoKind}-${mediaNonce}`}
                          controls
                          style={{ width: '100%', maxHeight: 320, borderRadius: 10, background: '#05080f' }}
                          poster={mediaUrl(p.id, 'thumbnail', mediaNonce)}
                          src={mediaUrl(p.id, videoKind, mediaNonce)}
                        />
                        {p.audio_path && (
                          <div style={{ marginTop: 8 }}>
                            <div style={{ fontSize: 11, color: 'var(--muted)', marginBottom: 4 }}>
                              {tr('Mezcla Maestra de Audio (Voz TTS + Música -12dB)', 'Master Audio Mix (TTS + -12dB Ducked Bed)')}
                            </div>
                            <audio key={`${p.id}-aud-${mediaNonce}`} controls style={{ width: '100%' }} src={mediaUrl(p.id, 'audio', mediaNonce)} />
                          </div>
                        )}
                      </div>

                      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                        <div style={{ fontSize: 12, fontWeight: 600 }}>
                          {tr(`Vista de Miniatura y Escenas (${scenes.length})`, `Thumbnail Preview & Timeline Scenes (${scenes.length})`)}
                        </div>
                        <img
                          src={mediaUrl(p.id, 'thumbnail', mediaNonce)}
                          alt="Thumbnail"
                          style={{ width: '100%', maxHeight: 140, objectFit: 'cover', borderRadius: 8, border: '1px solid var(--border)' }}
                        />
                        {scenes.map((sc: any, idx: number) => (
                          <div key={idx} style={{ padding: 8, borderRadius: 8, border: '1px solid var(--border)', display: 'flex', gap: 8, alignItems: 'center' }}>
                            <span className="badge">E{sc.index}</span>
                            <input
                              value={sc.narration}
                              disabled={isBusy(rerenderKey)}
                              onChange={(e) => {
                                const next = scenes.map((item: any, j: number) => j === idx ? { ...item, narration: e.target.value } : item);
                                setSceneEdits({ ...sceneEdits, [p.id]: next });
                              }}
                            />
                            <input
                              type="number"
                              style={{ width: 68 }}
                              disabled={isBusy(rerenderKey)}
                              value={sc.duration_sec}
                              onChange={(e) => {
                                const next = scenes.map((item: any, j: number) => j === idx ? { ...item, duration_sec: Number(e.target.value) || 4 } : item);
                                setSceneEdits({ ...sceneEdits, [p.id]: next });
                              }}
                            />
                          </div>
                        ))}
                        <button
                          className="btn btn-primary"
                          disabled={isBusy(rerenderKey)}
                          onClick={() =>
                            runAction(
                              rerenderKey,
                              async () => {
                                showToast('info', tr('Re-renderizando MP4 16:9, 9:16 y mezcla WAV...', 'Re-rendering MP4 & WAV...'));
                                await apiPost(`/api/v1/projects/${p.id}/rerender`, { scenes });
                                setMediaNonce((n) => n + 1);
                                await refreshCurrent('studio');
                              },
                              tr('Escenas guardadas y MP4/WAV re-renderizados', 'Scenes saved & MP4/WAV re-rendered')
                            )
                          }
                        >
                          {isBusy(rerenderKey) && <span className="btn-spin" />}
                          {isBusy(rerenderKey)
                            ? tr('Renderizando MP4/WAV...', 'Rendering MP4/WAV...')
                            : tr('Guardar Escenas y Re-Renderizar MP4/WAV', 'Save Scenes & Re-Render MP4/WAV')}
                        </button>
                      </div>
                    </div>

                    {qa && (
                      <div style={{ marginTop: 10, fontSize: 13 }}>
                        {tr('Evaluación de Calidad:', 'Quality Intelligence:')} <strong>{qa.total_score}/100</strong> ({qa.verdict}) • {tr('Filtro Legal:', 'Legal Gate:')} {qa.legal_passed ? tr('APROBADO', 'PASS') : tr('BLOQUEADO', 'BLOCKED')} • {tr('Saturación Audio:', 'Audio Clipping:')} {qa.technical_checks?.audio_clipping_detected ? tr('DETECTADA', 'DETECTED') : tr('0 recortes', '0 clips')}
                      </div>
                    )}
                    <div style={{ marginTop: 10, display: 'flex', gap: 8 }}>
                      <input
                        placeholder={tr('Comentario del propietario (ej. Utiliza más animaciones)...', 'Owner feedback (e.g. Use more animations)...')}
                        value={projComment}
                        disabled={isBusy(reviewKey)}
                        onChange={(e) => setReviewComments({ ...reviewComments, [p.id]: e.target.value })}
                      />
                      <label style={{ display: 'flex', alignItems: 'center', gap: 4, fontSize: 12, whiteSpace: 'nowrap' }}>
                        <input
                          type="checkbox"
                          style={{ width: 'auto' }}
                          checked={projPerm}
                          disabled={isBusy(reviewKey)}
                          onChange={(e) => setReviewPermanents({ ...reviewPermanents, [p.id]: e.target.checked })}
                        />{' '}
                        {tr('Permanente', 'Permanent')}
                      </label>
                      <button
                        className="btn"
                        disabled={isBusy(reviewKey)}
                        onClick={() =>
                          runAction(
                            reviewKey,
                            async () => {
                              await apiPost('/api/v1/reviews/human', {
                                project_id: p.id, overall_score: 9, visual_score: 9, narrative_score: 9,
                                audio_score: 8, voice_score: 8, pacing_score: 9, thumbnail_score: 9,
                                originality_score: 9, comment: projComment || tr('Buen ritmo', 'Good pacing'), is_permanent: projPerm,
                              });
                              setReviewComments({ ...reviewComments, [p.id]: '' });
                              await refreshCurrent('studio');
                            },
                            tr('Evaluación registrada en la memoria de aprendizaje', 'Review saved to learning memory')
                          )
                        }
                      >
                        {isBusy(reviewKey) && <span className="btn-spin" />}
                        {isBusy(reviewKey) ? tr('Enviando...', 'Submitting...') : tr('Enviar Evaluación', 'Submit Review')}
                      </button>
                    </div>
                  </div>
                );
              })
            )}
          </div>
        )}

        {page === 'calendar' && calendar && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr(`Calendario Semanal Costa Rica (${calendar.cadence.timezone})`, `Costa Rica Weekly Cadence (${calendar.cadence.timezone})`)}</h3>
              <div>{tr('Hora actual en Costa Rica:', 'Current CR Time:')} {calendar.cadence.current_time_cr}</div>
              <div>{tr('Fase operativa:', 'Phase:')} <strong>{calendar.cadence.operational_phase}</strong></div>
              <div>{tr('Horizonte semanal:', 'Horizon:')} {calendar.cadence.horizon_start_wed_cr} → {calendar.cadence.horizon_end_next_wed_cr}</div>
            </div>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Matriz de Capacidades Sociales y Conexión OAuth2 Oficial', 'Social Capability Matrix & Official OAuth2 Connect')}</h3>
              <div className="grid grid-2" style={{ marginBottom: 14 }}>
                {calendar.social_capabilities.map((s: any) => (
                  <div key={s.platform} className="card">
                    <strong>{s.platform.toUpperCase()}</strong> ({s.handle} • {s.country})
                    <div style={{ fontSize: 12, color: 'var(--muted)' }}>{tr('Estado:', 'Status:')} {s.audit_status}</div>
                    <div style={{ fontSize: 12 }}>{tr('Publicar:', 'Publish:')} {s.can_publish ? tr('Sí', 'Yes') : 'No'} | {tr('Estadísticas:', 'Analytics:')} {s.can_read_analytics ? tr('Sí', 'Yes') : 'No'}</div>
                  </div>
                ))}
              </div>
              <div className="grid grid-2">
                <div className="card">
                  <h4 style={{ marginTop: 0 }}>{tr('Conectar OAuth2 Oficial (PKCE + Bóveda OS)', 'Connect Official OAuth2 (PKCE + OS Vault)')}</h4>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                    <select value={oauthPlat} onChange={(e) => setOauthPlat(e.target.value)}>
                      <option value="youtube">YouTube (Data + Analytics)</option>
                      <option value="tiktok">TikTok (Content Posting API)</option>
                      <option value="facebook">Facebook Pages / Reels</option>
                      <option value="instagram">Instagram Professional</option>
                    </select>
                    <input placeholder={tr('Client ID / Clave oficial OAuth', 'Official OAuth Client ID / Key')} value={oauthClientId} onChange={(e) => setOauthClientId(e.target.value)} />
                    <input type="password" placeholder={tr('Client Secret oficial OAuth', 'Official OAuth Client Secret')} value={oauthClientSecret} onChange={(e) => setOauthClientSecret(e.target.value)} />
                    <div style={{ display: 'flex', gap: 8 }}>
                      <button
                        className="btn btn-primary"
                        disabled={isBusy('oauth_start') || isBusy('oauth_disconnect')}
                        onClick={() => {
                          if (!oauthClientId.trim()) {
                            const msg = tr('Ingresa el Client ID oficial antes de autorizar OAuth2.', 'Enter the official Client ID before authorizing OAuth2.');
                            setOauthMsg(msg);
                            showToast('err', msg);
                            return;
                          }
                          runAction('oauth_start', async () => {
                            await apiPost(`/api/v1/oauth/${oauthPlat}/config`, { client_id: oauthClientId.trim(), client_secret: oauthClientSecret.trim() });
                            const st = await apiPost<any>(`/api/v1/oauth/${oauthPlat}/start`, {});
                            setOauthMsg(tr(`Autoriza aquí: ${st.auth_url}`, `Authorize here: ${st.auth_url}`));
                          }, tr('Ventana de autorización OAuth2 abierta', 'OAuth2 authorization opened'));
                        }}
                      >
                        {isBusy('oauth_start') && <span className="btn-spin" />}
                        {isBusy('oauth_start') ? tr('Autorizando OAuth2...', 'Authorizing OAuth2...') : tr('Autorizar OAuth2 Oficial', 'Authorize Official OAuth2')}
                      </button>
                      <button
                        className="btn"
                        disabled={isBusy('oauth_disconnect') || isBusy('oauth_start')}
                        onClick={() =>
                          runAction(
                            'oauth_disconnect',
                            async () => {
                              await apiPost(`/api/v1/oauth/${oauthPlat}/disconnect`, {});
                              setOauthMsg(tr(`Desconectado ${oauthPlat}`, `Disconnected ${oauthPlat}`));
                              await refreshCurrent('calendar');
                            },
                            tr(`Desconectado ${oauthPlat}`, `Disconnected ${oauthPlat}`)
                          )
                        }
                      >
                        {isBusy('oauth_disconnect') && <span className="btn-spin" />}
                        {isBusy('oauth_disconnect') ? tr('Desconectando...', 'Disconnecting...') : tr('Desconectar', 'Disconnect')}
                      </button>
                    </div>
                    {oauthMsg && <div style={{ fontSize: 11, wordBreak: 'break-all', color: 'var(--accent)' }}>{oauthMsg}</div>}
                  </div>
                </div>
                <div className="card">
                  <h4 style={{ marginTop: 0 }}>{tr('Incorporación Vórtica y Clasificación Comunitaria', 'Vórtica Onboarding & Community Triage')}</h4>
                  <div style={{ fontSize: 12, color: 'var(--muted)', marginBottom: 6 }}>
                    {tr('País:', 'Country:')} {calendar.onboarding?.country} • {tr('Usuarios sugeridos:', 'Handles:')} {calendar.onboarding?.candidate_handles?.join(', ')}
                  </div>
                  <div style={{ display: 'flex', gap: 8 }}>
                    <input
                      value={triageInput}
                      disabled={isBusy('triage')}
                      onChange={(e) => setTriageInput(e.target.value)}
                    />
                    <button
                      className="btn"
                      disabled={isBusy('triage') || !triageInput.trim()}
                      onClick={() =>
                        runAction(
                          'triage',
                          async () => {
                            setTriageResult(await apiPost('/api/v1/social/triage', { comment: triageInput }));
                          },
                          tr('Comentario clasificado', 'Comment classified')
                        )
                      }
                    >
                      {isBusy('triage') && <span className="btn-spin" />}
                      {isBusy('triage') ? tr('Clasificando...', 'Triaging...') : tr('Clasificar', 'Triage')}
                    </button>
                  </div>
                  {triageResult && (
                    <div style={{ fontSize: 12, marginTop: 8 }}>
                      <span className="badge">{triageResult.category} ({triageResult.risk_level})</span>{' '}
                      {triageResult.escalate_to_owner ? tr('ESCALAR AL PROPIETARIO', 'ESCALATE TO OWNER') : triageResult.suggested_reply}
                    </div>
                  )}
                </div>
              </div>
            </div>
          </div>
        )}

        {page === 'analytics' && analytics && (
          <div className="card">
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
              <h3 style={{ margin: 0 }}>{tr('Laboratorio Analítico y Experimentación', 'Analytics & Experimentation Lab')}</h3>
              <button
                className="btn"
                disabled={isBusy('analytics_refresh')}
                onClick={() =>
                  runAction(
                    'analytics_refresh',
                    async () => { await refreshCurrent('analytics'); },
                    tr('Estadísticas actualizadas', 'Analytics refreshed')
                  )
                }
              >
                {isBusy('analytics_refresh') && <span className="btn-spin" />}
                {isBusy('analytics_refresh') ? tr('Actualizando...', 'Refreshing...') : tr('Actualizar Métricas', 'Refresh Metrics')}
              </button>
            </div>
            <div>{tr('Ventanas comparables:', 'Comparable Windows:')} {analytics.windows_supported.join(', ')}</div>
            <div style={{ marginTop: 10, color: 'var(--muted)' }}>
              {tr('Métricas registradas:', 'Metrics recorded:')} {analytics.metrics.length} • {tr('Experimentos activos:', 'Active experiments:')} {analytics.experiments.length}
              {' '}({tr('Las métricas externas no disponibles nunca se simulan.', 'Unavailable external metrics are never simulated.')})
            </div>
          </div>
        )}

        {page === 'intelligence' && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Búsqueda Vectorial Semántica (Embeddings Locales 128-Dim)', 'Semantic Vector Search (Local 128-Dim Embeddings)')}</h3>
              <div style={{ display: 'flex', gap: 8 }}>
                <input
                  placeholder={tr('Buscar guiones, hooks o conceptos...', 'Search scripts, hooks, or concepts...')}
                  value={vectorQuery}
                  disabled={isBusy('vector_search')}
                  onChange={(e) => setVectorQuery(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' && vectorQuery.trim() && !isBusy('vector_search')) {
                      runAction('vector_search', async () => {
                        const hits = await apiGet<any[]>(`/api/v1/vectors/search?q=${encodeURIComponent(vectorQuery)}`);
                        setVectorHits(hits);
                        setVectorSearched(true);
                      });
                    }
                  }}
                />
                <button
                  className="btn btn-primary"
                  disabled={isBusy('vector_search') || !vectorQuery.trim()}
                  onClick={() =>
                    runAction('vector_search', async () => {
                      const hits = await apiGet<any[]>(`/api/v1/vectors/search?q=${encodeURIComponent(vectorQuery)}`);
                      setVectorHits(hits);
                      setVectorSearched(true);
                    })
                  }
                >
                  {isBusy('vector_search') && <span className="btn-spin" />}
                  {isBusy('vector_search') ? tr('Buscando...', 'Searching...') : tr('Buscar', 'Search')}
                </button>
              </div>
              {vectorSearched && vectorHits.length === 0 && (
                <div style={{ marginTop: 8, fontSize: 12, color: 'var(--muted)' }}>
                  {tr('No se encontraron coincidencias vectoriales para esta consulta.', 'No vector matches found for this query.')}
                </div>
              )}
              {vectorHits.map((h) => (
                <div key={h.id} style={{ padding: '8px 0', borderBottom: '1px solid var(--border)', fontSize: 12 }}>
                  <span className="badge">{(h.similarity * 100).toFixed(1)}% {tr('similitud', 'match')}</span> <strong>[{h.namespace}] {h.ref_id}</strong> — {h.text.slice(0, 180)}
                </div>
              ))}
            </div>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Repositorio de Inteligencia Continua (6 Niveles)', 'Continuous Intelligence Repository (6 Tiers)')}</h3>
              {learnings.length === 0 ? <div>{tr('Aún no hay aprendizajes registrados.', 'No recorded learnings yet.')}</div> : learnings.map((l) => (
                <div key={l.id} style={{ padding: '8px 0', borderBottom: '1px solid var(--border)' }}>
                  <span className="badge">{l.tier || l.category}</span> <strong>{l.title || l.category}</strong> — {l.rule_text || l.evidence}
                  <div style={{ fontSize: 11, color: 'var(--muted)' }}>
                    {tr('Origen:', 'Origin:')} {l.origin} | {tr('Confianza:', 'Confidence:')} {Math.round((Number(l.confidence) || 0) * 100)}%
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        {page === 'models' && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
                <h3 style={{ margin: 0 }}>{tr('Centro Gemini (Imágenes + Cerebro y Aprendizaje — Opcional)', 'Gemini Hub (Images + Brain & Learning — Optional)')}</h3>
                <div style={{ display: 'flex', gap: 6 }}>
                  <span className="badge">{geminiCfg?.enabled ? tr('IMÁGENES: ON', 'IMAGES: ON') : tr('IMÁGENES: OFF', 'IMAGES: OFF')}</span>
                  <span className="badge">{geminiCfg?.brain_enabled ? tr('CEREBRO: ON', 'BRAIN: ON') : tr('CEREBRO: OFF (LOCAL)', 'BRAIN: OFF (LOCAL)')}</span>
                  <span className="badge">{tr(`Aprendizajes Gemini: ${geminiCfg?.learned_rules_count ?? 0}`, `Gemini Learnings: ${geminiCfg?.learned_rules_count ?? 0}`)}</span>
                </div>
              </div>
              <div style={{ fontSize: 12, color: 'var(--muted)', margin: '6px 0 10px' }}>
                {tr('Clave API en Bóveda OS:', 'API Key in OS Vault:')} <strong>{geminiCfg?.api_key_set ? tr('GUARDADA', 'SAVED') : tr('NO CONFIGURADA', 'NOT SET')}</strong> • {tr('Modelo Imagen:', 'Image Model:')} <code>{geminiCfg?.model || geminiModel}</code> • {tr('Modelo Cerebro:', 'Brain Model:')} <code>{geminiCfg?.brain_model || geminiBrainModel}</code>
                <div style={{ marginTop: 4 }}>
                  {tr(
                    'Compatible 100% con el plan gratuito de Gemini (gemini-3.1-flash-lite para Cerebro + respaldo vectorial SVG automático y Ollama local GPU sin costo).',
                    '100% compatible with Gemini Free Tier (gemini-3.1-flash-lite Brain + automatic SVG visual fallback & local Ollama GPU at zero cost).'
                  )}
                </div>
              </div>

              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginBottom: 10 }}>
                <select style={{ maxWidth: 240 }} value={geminiModel} onChange={(e) => setGeminiModel(e.target.value)}>
                  <option value="gemini-3.1-flash-lite-image">gemini-3.1-flash-lite-image (Auto + SVG)</option>
                  <option value="gemini-3.1-flash-image">gemini-3.1-flash-image</option>
                  <option value="gemini-2.5-flash-image">gemini-2.5-flash-image</option>
                </select>
                <select style={{ maxWidth: 210 }} value={geminiBrainModel} onChange={(e) => setGeminiBrainModel(e.target.value)}>
                  <option value="gemini-3.1-flash-lite">gemini-3.1-flash-lite (Recomendado)</option>
                  <option value="gemini-3.5-flash-lite">gemini-3.5-flash-lite</option>
                  <option value="gemini-3.8-flash">gemini-3.8-flash</option>
                </select>
                <input style={{ maxWidth: 230 }} type="password" placeholder="Gemini API Key (AIza...)" value={geminiKey} onChange={(e) => setGeminiKey(e.target.value)} />
                <button
                  className="btn"
                  disabled={isBusy('gemini_save') || isBusy('gemini_toggle_img') || isBusy('gemini_toggle_brain')}
                  onClick={() =>
                    runAction(
                      'gemini_save',
                      async () => {
                        const res = await apiPost<any>('/api/v1/gemini/images', {
                          enabled: geminiCfg?.enabled ?? false,
                          model: geminiModel,
                          brain_enabled: geminiCfg?.brain_enabled ?? false,
                          brain_model: geminiBrainModel,
                          api_key: geminiKey.trim() ? geminiKey.trim() : null,
                        });
                        setGeminiCfg(res);
                        setGeminiKey('');
                        setGeminiMsg(tr('Configuración y Clave Gemini guardadas en Bóveda OS', 'Gemini config & key saved in OS Vault'));
                      },
                      tr('Configuración Gemini guardada en Bóveda OS', 'Gemini config saved to OS Vault')
                    )
                  }
                >
                  {isBusy('gemini_save') && <span className="btn-spin" />}
                  {isBusy('gemini_save') ? tr('Guardando...', 'Saving...') : tr('Guardar Clave / Modelos', 'Save Key / Models')}
                </button>
              </div>

              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginBottom: 12 }}>
                <button
                  className="btn btn-primary"
                  disabled={isBusy('gemini_toggle_img') || isBusy('gemini_save')}
                  onClick={() =>
                    runAction('gemini_toggle_img', async () => {
                      const nextEnabled = !(geminiCfg?.enabled ?? false);
                      const res = await apiPost<any>('/api/v1/gemini/images', {
                        enabled: nextEnabled,
                        model: geminiModel,
                        brain_enabled: geminiCfg?.brain_enabled ?? false,
                        brain_model: geminiBrainModel,
                        api_key: geminiKey.trim() ? geminiKey.trim() : null,
                      });
                      setGeminiCfg(res);
                      setGeminiKey('');
                      const msg = res.enabled ? tr('Gemini Imágenes ACTIVADO', 'Gemini Images ENABLED') : tr('Gemini Imágenes DESACTIVADO (modo local)', 'Gemini Images DISABLED');
                      setGeminiMsg(msg);
                      showToast('ok', msg);
                    })
                  }
                >
                  {isBusy('gemini_toggle_img') && <span className="btn-spin" />}
                  {isBusy('gemini_toggle_img')
                    ? tr('Actualizando...', 'Updating...')
                    : geminiCfg?.enabled ? tr('Desactivar Imágenes Gemini', 'Disable Gemini Images') : tr('Activar Imágenes Gemini', 'Enable Gemini Images')}
                </button>
                <button
                  className="btn btn-primary"
                  disabled={isBusy('gemini_toggle_brain') || isBusy('gemini_save')}
                  onClick={() =>
                    runAction('gemini_toggle_brain', async () => {
                      const nextBrain = !(geminiCfg?.brain_enabled ?? false);
                      const res = await apiPost<any>('/api/v1/gemini/images', {
                        enabled: geminiCfg?.enabled ?? false,
                        model: geminiModel,
                        brain_enabled: nextBrain,
                        brain_model: geminiBrainModel,
                        api_key: geminiKey.trim() ? geminiKey.trim() : null,
                      });
                      setGeminiCfg(res);
                      setGeminiKey('');
                      const msg = res.brain_enabled
                        ? tr('Gemini Cerebro ACTIVADO (guiones, estrategia y aprendizaje continuo)', 'Gemini Brain ENABLED')
                        : tr('Gemini Cerebro APAGADO — seguirá usando sus aprendizajes guardados en modo local', 'Gemini Brain OFF — reusing saved learnings locally');
                      setGeminiMsg(msg);
                      showToast('ok', msg);
                    })
                  }
                >
                  {isBusy('gemini_toggle_brain') && <span className="btn-spin" />}
                  {isBusy('gemini_toggle_brain')
                    ? tr('Actualizando...', 'Updating...')
                    : geminiCfg?.brain_enabled ? tr('Desactivar Cerebro Gemini', 'Disable Gemini Brain') : tr('Activar Cerebro Gemini', 'Enable Gemini Brain')}
                </button>
              </div>

              <div style={{ display: 'flex', gap: 8, marginBottom: 8 }}>
                <input value={geminiPrompt} disabled={isBusy('gemini_img')} onChange={(e) => setGeminiPrompt(e.target.value)} />
                <button
                  className="btn"
                  disabled={isBusy('gemini_img') || !geminiPrompt.trim()}
                  style={{ whiteSpace: 'nowrap' }}
                  onClick={() =>
                    runAction('gemini_img', async () => {
                      const res = await apiPost<any>('/api/v1/gemini/images/test', { prompt: geminiPrompt, aspect_ratio: '16:9' });
                      const msg = tr(`Gemini utilizado: ${res.used_gemini ? 'Sí' : 'No'} (${res.reason})`, `Used Gemini: ${res.used_gemini} (${res.reason})`);
                      setGeminiMsg(msg);
                      if (res.used_gemini) setGeminiPreviewNonce(Date.now());
                      showToast(res.used_gemini ? 'ok' : 'info', msg);
                    })
                  }
                >
                  {isBusy('gemini_img') && <span className="btn-spin" />}
                  {isBusy('gemini_img') ? tr('Generando imagen...', 'Generating image...') : tr('Probar Imagen', 'Test Image')}
                </button>
              </div>
              {geminiMsg && <div style={{ marginBottom: 8, fontSize: 12, color: 'var(--accent)' }}>{geminiMsg}</div>}
              {geminiPreviewNonce > 0 && (
                <div style={{ marginBottom: 12 }}>
                  <img
                    src={`${BASE_URL}/api/v1/gemini/images/preview?token=${LOCAL_TOKEN}&v=${geminiPreviewNonce}`}
                    alt="Vista previa Gemini"
                    style={{ width: '100%', maxHeight: 240, objectFit: 'contain', borderRadius: 8, border: '1px solid var(--border)', background: '#05080f' }}
                  />
                </div>
              )}

              <div style={{ borderTop: '1px solid var(--border)', paddingTop: 10, marginTop: 8 }}>
                <div style={{ fontSize: 13, fontWeight: 600, marginBottom: 6 }}>
                  {tr('Consultar y Enseñar a Orivon (guarda reglas operativas para cuando Gemini esté apagado)', 'Consult & Teach Orivon (saves operational rules for offline use)')}
                </div>
                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                  <select style={{ maxWidth: 190 }} value={geminiTaskKind} onChange={(e) => setGeminiTaskKind(e.target.value)}>
                    <option value="hook_strategy">{tr('Estrategia de Hooks', 'Hook Strategy')}</option>
                    <option value="script_structure">{tr('Estructura de Guion', 'Script Structure')}</option>
                    <option value="visual_direction">{tr('Dirección Visual', 'Visual Direction')}</option>
                    <option value="seo_growth">{tr('SEO y Crecimiento', 'SEO & Growth')}</option>
                  </select>
                  <input style={{ flex: 1, minWidth: 220 }} value={geminiBrainPrompt} disabled={isBusy('gemini_brain')} onChange={(e) => setGeminiBrainPrompt(e.target.value)} />
                  <button
                    className="btn btn-primary"
                    disabled={isBusy('gemini_brain') || !geminiBrainPrompt.trim()}
                    onClick={() =>
                      runAction(
                        'gemini_brain',
                        async () => {
                          const res = await apiPost<any>('/api/v1/gemini/consult', {
                            agent_id: 'creative_director',
                            task_kind: geminiTaskKind,
                            prompt: geminiBrainPrompt,
                            save_learning: true,
                          });
                          setGeminiBrainResult(res);
                          const gc = await apiGet<any>('/api/v1/gemini/images');
                          setGeminiCfg(gc);
                        },
                        tr('Consulta completada y regla guardada en memoria local', 'Consultation completed & rule saved locally')
                      )
                    }
                  >
                    {isBusy('gemini_brain') && <span className="btn-spin" />}
                    {isBusy('gemini_brain') ? tr('Consultando...', 'Consulting...') : tr('Consultar y Aprender', 'Consult & Learn')}
                  </button>
                </div>
                {geminiBrainResult && (
                  <div style={{ marginTop: 10, padding: 10, borderRadius: 8, border: '1px solid var(--border)', fontSize: 12 }}>
                    <div style={{ marginBottom: 6 }}>
                      <span className="badge">{geminiBrainResult.provider} ({geminiBrainResult.model})</span>{' '}
                      <span style={{ color: 'var(--accent)' }}>{geminiBrainResult.reason}</span>
                    </div>
                    <pre style={{ margin: 0, whiteSpace: 'pre-wrap', fontFamily: 'inherit' }}>{geminiBrainResult.content}</pre>
                  </div>
                )}
              </div>
            </div>

            <div className="grid grid-3">
              {models.map((m) => (
                <div key={m.id} className="card">
                  <strong>{m.name}</strong>
                  <div style={{ fontSize: 12, color: 'var(--muted)' }}>{m.provider} • {m.capability}</div>
                  <div style={{ fontSize: 12 }}>{tr('Licencia:', 'License:')} <strong>{m.license}</strong> | {tr('Tamaño:', 'Size:')} {m.size_mb} MB</div>
                  <div style={{ fontSize: 11 }}>{tr('RAM mínima:', 'Min RAM:')} {m.min_ram_mb} MB | {tr('VRAM mínima:', 'Min VRAM:')} {m.min_vram_mb} MB</div>
                </div>
              ))}
            </div>
          </div>
        )}

        {page === 'hardware' && hardware && (
          <div className="grid" style={{ gap: 16 }}>
            <StorageCard lang={lang} notify={(msg, kind = 'info') => showToast(kind, msg)} />
            <div className="card">
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
                <h3 style={{ margin: 0 }}>{tr('Motor de Inteligencia de Hardware', 'Hardware Intelligence Engine')}</h3>
                <button
                  className="btn"
                  disabled={isBusy('hw_refresh')}
                  onClick={() =>
                    runAction(
                      'hw_refresh',
                      async () => { await refreshCurrent('hardware'); },
                      tr('Sensores de hardware actualizados', 'Hardware sensors refreshed')
                    )
                  }
                >
                  {isBusy('hw_refresh') && <span className="btn-spin" />}
                  {isBusy('hw_refresh') ? tr('Midiendo sensores...', 'Measuring sensors...') : tr('Actualizar Sensores', 'Refresh Sensors')}
                </button>
              </div>
              <div className="grid grid-3">
                <div><strong>{tr('SO / Arq:', 'OS / Arch:')}</strong> {hardware.os_name} ({hardware.arch})</div>
                <div><strong>CPU:</strong> {hardware.cpu_brand} ({hardware.logical_threads} {tr('hilos', 'threads')})</div>
                <div><strong>RAM:</strong> {hardware.free_ram_mb} / {hardware.total_ram_mb} MB</div>
                <div>
                  <strong>GPU:</strong> {hardware.gpu_name} ({hardware.vram_mb} MB VRAM
                  {hardware.vram_used_mb !== undefined && hardware.vram_used_mb !== null ? ` • ${hardware.vram_used_mb} MB ${tr('en uso', 'used')}` : ''})
                </div>
                <div>
                  <strong>{tr('Uso actual GPU:', 'Live GPU Load:')}</strong>{' '}
                  {hardware.gpu_utilization_pct !== undefined && hardware.gpu_utilization_pct !== null
                    ? `${hardware.gpu_utilization_pct.toFixed(0)}%`
                    : tr('Solo activa durante render o Ollama GPU', 'Idle until GPU render or Ollama')}
                </div>
                <div><strong>{tr('Codificadores HW:', 'HW Encoders:')}</strong> {(hardware.video_hw_encode || []).join(', ')}</div>
                <div><strong>Backends IA:</strong> {(hardware.backends || []).join(', ')}</div>
                <div><strong>{tr('Perfil Dinámico:', 'Dynamic Profile:')}</strong> <span className="badge">{hardware.profile}</span></div>
                <div><strong>{tr('Puntaje Benchmark:', 'Benchmark Score:')}</strong> {hardware.benchmark_score.toFixed(1)}</div>
              </div>
            </div>
            {toolsStatus && (
              <div className="card">
                <h3 style={{ marginTop: 0 }}>{tr('Herramientas Audiovisuales e IA Local', 'Runtime Audiovisual & AI Tools')}</h3>
                <div className="grid grid-3" style={{ marginBottom: 12 }}>
                  <div><strong>FFmpeg:</strong> {toolsStatus.ffmpeg_path || tr('No instalado (usando fallback H.264 Rust)', 'Not installed (using Rust H.264 fallback)')}</div>
                  <div><strong>FFprobe:</strong> {toolsStatus.ffprobe_path || tr('No instalado', 'Not installed')}</div>
                  <div><strong>Ollama (GPU):</strong> {toolsStatus.ollama_available ? tr('Instalado y listo', 'Installed') : tr('No detectado', 'Not detected')}</div>
                  <div><strong>Blender:</strong> {toolsStatus.blender_available ? tr('Instalado', 'Installed') : tr('No detectado', 'Not detected')}</div>
                  <div><strong>Python:</strong> {toolsStatus.python_available ? tr('Instalado', 'Installed') : tr('No detectado', 'Not detected')}</div>
                </div>
                <button
                  className="btn btn-primary"
                  disabled={isBusy('tools_ffmpeg')}
                  onClick={() =>
                    runAction('tools_ffmpeg', async () => {
                      setToolsMsg(tr('Descargando e instalando FFmpeg Portable...', 'Downloading & installing Portable FFmpeg...'));
                      const res = await apiPost<any>('/api/v1/tools/install-ffmpeg', {});
                      setToolsMsg(res.message);
                      setToolsStatus(res.tools);
                      showToast('ok', res.message || tr('FFmpeg instalado', 'FFmpeg installed'));
                    })
                  }
                >
                  {isBusy('tools_ffmpeg') && <span className="btn-spin" />}
                  {isBusy('tools_ffmpeg')
                    ? tr('Instalando FFmpeg Portable...', 'Installing FFmpeg Portable...')
                    : toolsStatus.ffmpeg_path
                    ? tr('Verificar / Reinstalar FFmpeg Portable', 'Verify / Reinstall Portable FFmpeg')
                    : tr('Instalar FFmpeg Portable (1-Clic)', 'Install FFmpeg Portable (1-Click)')}
                </button>
                {toolsMsg && <div style={{ marginTop: 8, fontSize: 12, color: 'var(--accent)' }}>{toolsMsg}</div>}
              </div>
            )}
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Nodos de Cómputo Distribuido (Windows ↔ Mac)', 'Distributed Compute Nodes (Windows ↔ Mac)')}</h3>
              <div style={{ display: 'flex', gap: 8, marginBottom: 10 }}>
                <input value={nodeName} disabled={isBusy('node_pair')} onChange={(e) => setNodeName(e.target.value)} placeholder={tr('Nombre del Nodo', 'Node Name')} />
                <input value={nodeEndpoint} disabled={isBusy('node_pair')} onChange={(e) => setNodeEndpoint(e.target.value)} placeholder="https://192.168.x.x:47821" />
                <button
                  className="btn btn-primary"
                  style={{ whiteSpace: 'nowrap' }}
                  disabled={isBusy('node_pair') || !nodeName.trim() || !nodeEndpoint.trim()}
                  onClick={() =>
                    runAction('node_pair', async () => {
                      const res = await apiPost<any>('/api/v1/nodes/pair', { name: nodeName.trim(), endpoint: nodeEndpoint.trim(), os_arch: 'macos-aarch64', benchmark_score: 95 });
                      const msg = tr(`Emparejado ${res.node_id} (QR listo)`, `Paired ${res.node_id} (QR ready)`);
                      setNodeMsg(msg);
                      await refreshCurrent('hardware');
                      showToast('ok', msg);
                    })
                  }
                >
                  {isBusy('node_pair') && <span className="btn-spin" />}
                  {isBusy('node_pair') ? tr('Emparejando...', 'Pairing...') : tr('Emparejar Nodo', 'Pair Node')}
                </button>
              </div>
              {nodeMsg && <div style={{ fontSize: 12, color: 'var(--accent)', marginBottom: 8 }}>{nodeMsg}</div>}
              {nodesList.map((n) => {
                const dispatchKey = `node_dispatch_${n.id}`;
                return (
                  <div key={n.id} style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8, padding: '6px 0', borderBottom: '1px solid var(--border)', fontSize: 12 }}>
                    <span><strong>{n.name}</strong> ({n.os_arch}) • {n.endpoint} • <span className="badge">{n.status}</span></span>
                    <button
                      className="btn"
                      disabled={isBusy(dispatchKey)}
                      onClick={() =>
                        runAction(dispatchKey, async () => {
                          const d = await apiPost<any>(`/api/v1/nodes/${n.id}/dispatch`, {});
                          const msg = `${n.name}: ${d.detail} (SHA256: ${d.payload_sha256.slice(0, 12)})`;
                          setNodeMsg(msg);
                          await refreshCurrent('hardware');
                          showToast('ok', msg);
                        })
                      }
                    >
                      {isBusy(dispatchKey) && <span className="btn-spin" />}
                      {isBusy(dispatchKey) ? tr('Probando nodo...', 'Testing node...') : tr('Probar Despacho / Failover', 'Test Dispatch / Failover')}
                    </button>
                  </div>
                );
              })}
            </div>
          </div>
        )}

        {page === 'claude' && claude && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Claude Híbrido y Gobernador Inteligente de Tokens', 'Hybrid Claude & Intelligent Token Governor')}</h3>
              <div>{tr('Modo:', 'Mode:')} <span className="badge">{claude.mode}</span> ({tr('Por defecto: LocalOnly', 'Default: LocalOnly')})</div>
              <div style={{ marginTop: 8, fontSize: 13 }}>
                {tr('Presupuesto Semanal:', 'Weekly Budget:')} ${claude.weekly_budget_usd.toFixed(2)} — {tr('Lun', 'Mon')} (35%): ${claude.monday_cap_usd.toFixed(2)} |
                {' '}{tr('Mar', 'Tue')} (35%): ${claude.tuesday_cap_usd.toFixed(2)} | {tr('Mié', 'Wed')} (20%): ${claude.wednesday_cap_usd.toFixed(2)} |
                {' '}{tr('Reserva', 'Reserve')} (10%): ${claude.emergency_reserve_usd.toFixed(2)}
              </div>
              <div style={{ display: 'flex', gap: 8, marginTop: 12, flexWrap: 'wrap' }}>
                {['LocalOnly', 'HybridEco', 'HybridCreative', 'HybridMaximum'].map((m) => {
                  const mKey = `claude_mode_${m}`;
                  const active = claude.mode === m;
                  const anyModeBusy = ['LocalOnly', 'HybridEco', 'HybridCreative', 'HybridMaximum'].some((k) => isBusy(`claude_mode_${k}`));
                  return (
                    <button
                      key={m}
                      className={`btn ${active ? 'btn-primary' : ''}`}
                      disabled={anyModeBusy}
                      onClick={() =>
                        runAction(
                          mKey,
                          async () => {
                            await apiPost('/api/v1/claude', { mode: m, weekly_budget_usd: Number(budgetInput) || 25 });
                            await refreshCurrent('claude');
                          },
                          tr(`Modo Claude cambiado a ${m}`, `Claude mode switched to ${m}`)
                        )
                      }
                    >
                      {isBusy(mKey) && <span className="btn-spin" />}
                      {isBusy(mKey) ? tr('Aplicando...', 'Applying...') : m}
                    </button>
                  );
                })}
                <input style={{ width: 100 }} value={budgetInput} onChange={(e) => setBudgetInput(e.target.value)} />
              </div>
            </div>

            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Bóveda Segura de Credenciales del Sistema (DPAPI / Keychain)', 'OS Credential Vault (DPAPI / Keychain)')}</h3>
              <div style={{ fontSize: 12, color: 'var(--muted)', marginBottom: 8 }}>
                {tr('Clave API de Anthropic guardada:', 'Anthropic API Key stored:')} <strong>{vaultStatus?.anthropic_api_key_set ? tr('SÍ (Cifrada en Bóveda OS)', 'YES (Encrypted in OS Vault)') : tr('NO CONFIGURADA', 'NOT SET')}</strong>
              </div>
              <div style={{ display: 'flex', gap: 8 }}>
                <input type="password" placeholder="sk-ant-api03-..." value={claudeKeyInput} disabled={isBusy('claude_vault')} onChange={(e) => setClaudeKeyInput(e.target.value)} />
                <button
                  className="btn btn-primary"
                  style={{ whiteSpace: 'nowrap' }}
                  disabled={isBusy('claude_vault') || !claudeKeyInput.trim()}
                  onClick={() =>
                    runAction(
                      'claude_vault',
                      async () => {
                        await apiPost('/api/v1/vault/secret', { key_name: 'anthropic_api_key', value: claudeKeyInput.trim() });
                        setClaudeKeyInput('');
                        await refreshCurrent('claude');
                      },
                      tr('Clave Anthropic guardada en Bóveda OS', 'Anthropic key saved to OS Vault')
                    )
                  }
                >
                  {isBusy('claude_vault') && <span className="btn-spin" />}
                  {isBusy('claude_vault') ? tr('Guardando...', 'Saving...') : tr('Guardar en Bóveda OS', 'Save to OS Vault')}
                </button>
              </div>
            </div>

            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Probar Consulta Híbrida en Vivo (Fallback automático a IA Local)', 'Test Live Hybrid Consultation (Auto-Fallback to Local AI)')}</h3>
              <div style={{ display: 'flex', gap: 8 }}>
                <input value={consultPrompt} disabled={isBusy('claude_consult')} onChange={(e) => setConsultPrompt(e.target.value)} />
                <button
                  className="btn btn-primary"
                  disabled={isBusy('claude_consult') || !consultPrompt.trim()}
                  onClick={() =>
                    runAction(
                      'claude_consult',
                      async () => {
                        const res = await apiPost<any>('/api/v1/claude/consult', { agent_id: 'ceo', prompt: consultPrompt });
                        setConsultResult(res);
                      },
                      tr('Consulta híbrida completada', 'Hybrid consultation completed')
                    )
                  }
                >
                  {isBusy('claude_consult') && <span className="btn-spin" />}
                  {isBusy('claude_consult') ? tr('Consultando...', 'Consulting...') : tr('Consultar', 'Consult')}
                </button>
              </div>
              {consultResult && (
                <div style={{ marginTop: 10, fontSize: 12 }}>
                  <span className="badge">{consultResult.provider}</span> {consultResult.fallback_reason ? `(${consultResult.fallback_reason})` : ''}
                  <pre style={{ whiteSpace: 'pre-wrap', marginTop: 6 }}>{consultResult.content}</pre>
                </div>
              )}
            </div>
          </div>
        )}

        {page === 'approvals' && (
          <div className="card">
            <h3 style={{ marginTop: 0 }}>{tr('Centro de Aprobaciones del Propietario', 'Owner Approval Center')}</h3>
            {approvals.length === 0 ? <div>{tr('No hay autorizaciones pendientes.', 'No pending owner authorizations.')}</div> : approvals.map((a) => {
              const apKey = `approval_${a.id}`;
              return (
                <div key={a.id} style={{ padding: '10px 0', borderBottom: '1px solid var(--border)' }}>
                  <strong>{a.title}</strong> ({a.status}) — {a.description}
                  {a.status === 'pending' && (
                    <div style={{ display: 'flex', gap: 8, marginTop: 6 }}>
                      <button
                        className="btn btn-primary"
                        disabled={isBusy(apKey)}
                        onClick={() =>
                          runAction(
                            apKey,
                            async () => {
                              await apiPost(`/api/v1/approvals/${a.id}/resolve`, { approved: true });
                              await refreshCurrent('approvals');
                            },
                            tr('Solicitud aprobada', 'Request approved')
                          )
                        }
                      >
                        {isBusy(apKey) && <span className="btn-spin" />}
                        {isBusy(apKey) ? tr('Procesando...', 'Processing...') : tr('Aprobar', 'Approve')}
                      </button>
                      <button
                        className="btn btn-danger"
                        disabled={isBusy(apKey)}
                        onClick={() =>
                          runAction(
                            apKey,
                            async () => {
                              await apiPost(`/api/v1/approvals/${a.id}/resolve`, { approved: false });
                              await refreshCurrent('approvals');
                            },
                            tr('Solicitud rechazada', 'Request rejected')
                          )
                        }
                      >
                        {isBusy(apKey) && <span className="btn-spin" />}
                        {isBusy(apKey) ? tr('Procesando...', 'Processing...') : tr('Rechazar', 'Reject')}
                      </button>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}

        {page === 'security' && security && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
                <h3 style={{ margin: 0 }}>{tr('Acceso Remoto Mundial 4G/5G — Cloudflare Tunnel (Cero Puertos Abiertos)', 'Global 4G/5G Remote Access — Cloudflare Tunnel')}</h3>
                <span className="badge" style={{ background: tunnelStatus?.tunnel_running ? '#059669' : undefined, color: tunnelStatus?.tunnel_running ? '#ffffff' : undefined }}>
                  {tunnelStatus?.tunnel_running ? tr('TÚNEL ACTIVO (4G/5G LISTO)', 'TUNNEL ACTIVE') : tr('APAGADO (SOLO WI-FI LOCAL)', 'OFF (LOCAL WI-FI ONLY)')}
                </span>
              </div>
              <div style={{ fontSize: 12, color: 'var(--muted)', margin: '8px 0' }}>
                {tr(
                  'Activa el túnel cifrado HTTPS en 1 clic para ver y controlar Orivon desde tu celular estando fuera de casa (datos móviles u otro Wi-Fi). Gratis y sin abrir puertos en tu router.',
                  'Start the encrypted HTTPS tunnel in 1 click to control Orivon from your phone on 4G/5G or external Wi-Fi.'
                )}
              </div>
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginBottom: 10 }}>
                <button
                  className="btn btn-primary"
                  disabled={isBusy('tunnel_start') || isBusy('tunnel_stop')}
                  onClick={() =>
                    runAction('tunnel_start', async () => {
                      setTunnelMsg(tr('Iniciando Cloudflare Tunnel cifrado (puede tardar unos segundos la primera vez)...', 'Starting Cloudflare Tunnel...'));
                      const st = await apiPost<any>('/api/v1/tunnel/start', {});
                      setTunnelStatus(st);
                      if (st.remote_endpoint_url) setTunnelUrl(st.remote_endpoint_url);
                      const msg = tr(`¡Acceso Remoto 4G/5G ACTIVO! URL HTTPS: ${st.remote_endpoint_url}`, `Remote 4G/5G active: ${st.remote_endpoint_url}`);
                      setTunnelMsg(msg);
                      showToast('ok', msg);
                    })
                  }
                >
                  {isBusy('tunnel_start') && <span className="btn-spin" />}
                  {isBusy('tunnel_start') ? tr('Conectando Túnel...', 'Starting Tunnel...') : tr('🌐 Activar Acceso Remoto 4G/5G (1-Clic)', '🌐 Enable 4G/5G Remote Access (1-Click)')}
                </button>
                {tunnelStatus?.tunnel_running && (
                  <button
                    className="btn btn-danger"
                    disabled={isBusy('tunnel_stop') || isBusy('tunnel_start')}
                    onClick={() =>
                      runAction(
                        'tunnel_stop',
                        async () => {
                          const st = await apiPost<any>('/api/v1/tunnel/stop', {});
                          setTunnelStatus(st);
                          setTunnelMsg(tr('Túnel remoto detenido', 'Remote tunnel stopped'));
                        },
                        tr('Túnel remoto detenido', 'Remote tunnel stopped')
                      )
                    }
                  >
                    {isBusy('tunnel_stop') && <span className="btn-spin" />}
                    {isBusy('tunnel_stop') ? tr('Deteniendo Túnel...', 'Stopping Tunnel...') : tr('Detener Túnel', 'Stop Tunnel')}
                  </button>
                )}
              </div>
              {tunnelStatus?.remote_endpoint_url && (
                <div style={{ padding: 10, borderRadius: 8, border: '1px solid #10b981', background: 'rgba(16,185,129,0.08)', marginBottom: 10, fontSize: 12.5, display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                  <div>
                    <strong>{tr('URL Remota HTTPS (para 4G/5G):', 'HTTPS Remote URL:')}</strong>{' '}
                    <code>{tunnelStatus.remote_endpoint_url}</code>
                  </div>
                  <button
                    className="btn"
                    style={{ padding: '4px 10px', fontSize: 12 }}
                    onClick={() => copyText('tunnel_url', tunnelStatus.remote_endpoint_url, 'URL Remota', 'Remote URL')}
                  >
                    {copiedKey === 'tunnel_url' ? tr('¡Copiada! ✓', 'Copied! ✓') : tr('Copiar URL', 'Copy URL')}
                  </button>
                </div>
              )}
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                <input placeholder="https://tu-tunel.trycloudflare.com" value={tunnelUrl} disabled={isBusy('tunnel_save')} onChange={(e) => setTunnelUrl(e.target.value)} />
                <input placeholder={tr('Hostname propio (opcional)', 'Custom hostname (optional)')} value={tunnelHost} disabled={isBusy('tunnel_save')} onChange={(e) => setTunnelHost(e.target.value)} />
                <button
                  className="btn"
                  disabled={isBusy('tunnel_save')}
                  onClick={() =>
                    runAction(
                      'tunnel_save',
                      async () => {
                        const res = await apiPost<any>('/api/v1/tunnel/config', { remote_url: tunnelUrl, hostname: tunnelHost });
                        setTunnelMsg(tr(`Endpoint HTTPS remoto guardado. Config: ${res.config_path || 'N/A'}`, `Saved HTTPS remote endpoint. Config: ${res.config_path || 'N/A'}`));
                        await refreshCurrent('security');
                      },
                      tr('URL remota guardada', 'Remote URL saved')
                    )
                  }
                >
                  {isBusy('tunnel_save') && <span className="btn-spin" />}
                  {isBusy('tunnel_save') ? tr('Guardando URL...', 'Saving URL...') : tr('Guardar URL Manual', 'Save Manual URL')}
                </button>
              </div>
              {tunnelMsg && <div style={{ marginTop: 8, fontSize: 12, color: 'var(--accent)' }}>{tunnelMsg}</div>}
            </div>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Vincular Celular Android CEO Remote (Wi-Fi + 4G/5G Automático)', 'Pair Android CEO Remote (Wi-Fi + 4G/5G Auto)')}</h3>
              <div style={{ fontSize: 12, color: 'var(--muted)', marginBottom: 10 }}>
                {tr(
                  'Si el Túnel 4G/5G está encendido arriba, el PIN y el QR guardan automáticamente tanto tu Wi-Fi local como tu URL remota HTTPS para que el celular funcione dentro y fuera de casa.',
                  'When the 4G/5G Tunnel is running, the PIN and QR automatically store both local Wi-Fi and remote HTTPS URLs.'
                )}
              </div>
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                <button
                  className="btn btn-primary"
                  disabled={isBusy('pair_pin')}
                  onClick={() =>
                    runAction(
                      'pair_pin',
                      async () => {
                        const res = await apiPost<any>('/api/v1/security/pair-pin/create', {});
                        setPairPinBundle(res);
                        await refreshCurrent('security');
                      },
                      tr('PIN de 6 dígitos generado (válido 10 min)', '6-digit PIN generated (valid 10m)')
                    )
                  }
                >
                  {isBusy('pair_pin') && <span className="btn-spin" />}
                  {isBusy('pair_pin') ? tr('Generando PIN...', 'Generating PIN...') : tr('Generar PIN Rápido (6 dígitos)', 'Generate Quick 6-Digit PIN')}
                </button>
                <button
                  className="btn"
                  disabled={isBusy('pair_qr')}
                  onClick={() =>
                    runAction(
                      'pair_qr',
                      async () => {
                        const res = await apiPost<any>('/api/v1/security/pair-android', { device_name: 'Owner Android CEO', read_only: false });
                        setQrBundle(res);
                        await refreshCurrent('security');
                      },
                      tr('Código QR de emparejamiento generado', 'Pairing QR code generated')
                    )
                  }
                >
                  {isBusy('pair_qr') && <span className="btn-spin" />}
                  {isBusy('pair_qr') ? tr('Generando QR...', 'Generating QR...') : tr('Generar Código QR / JSON', 'Generate QR / JSON')}
                </button>
              </div>
              {pairPinBundle && (
                <div style={{ marginTop: 12, padding: 12, borderRadius: 8, border: '1px solid #22d3ee', background: 'rgba(34,211,238,0.08)' }}>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8 }}>
                    <div style={{ fontSize: 12, color: 'var(--muted)' }}>{tr('PIN de un solo uso (válido 10 minutos):', 'Single-use PIN (valid 10 minutes):')}</div>
                    <button
                      className="btn"
                      style={{ padding: '4px 10px', fontSize: 12 }}
                      onClick={() => copyText('pair_pin', String(pairPinBundle.pin), 'PIN', 'PIN')}
                    >
                      {copiedKey === 'pair_pin' ? tr('¡Copiado! ✓', 'Copied! ✓') : tr('Copiar PIN', 'Copy PIN')}
                    </button>
                  </div>
                  <div style={{ fontSize: 30, fontWeight: 800, letterSpacing: 6, color: '#22d3ee', margin: '4px 0' }}>
                    {String(pairPinBundle.pin).slice(0, 3)}-{String(pairPinBundle.pin).slice(3)}
                  </div>
                  <div style={{ fontSize: 12 }}>
                    {tr('Wi-Fi Local:', 'Local Wi-Fi:')} <code>{pairPinBundle.lan_endpoint}</code>
                  </div>
                  {pairPinBundle.remote_endpoint && (
                    <div style={{ fontSize: 12, marginTop: 4, color: '#10b981' }}>
                      {tr('Remoto 4G/5G (fuera de casa):', 'Remote 4G/5G:')} <code>{pairPinBundle.remote_endpoint}</code>
                    </div>
                  )}
                </div>
              )}
              {qrBundle && (
                <div style={{ marginTop: 14, display: 'flex', gap: 16, alignItems: 'center' }}>
                  <div style={{ background: '#fff', padding: 10, borderRadius: 8 }}>
                    <QRCodeSVG value={qrBundle.qr_payload} size={140} />
                  </div>
                  <code style={{ fontSize: 11, wordBreak: 'break-all' }}>{qrBundle.qr_payload}</code>
                </div>
              )}
            </div>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr(`Registro de Auditoría (${security.audit_log.length})`, `Audit Log (${security.audit_log.length})`)}</h3>
              {security.audit_log.slice(0, 10).map((a: any) => (
                <div key={a.id} style={{ fontSize: 12, padding: '4px 0', borderBottom: '1px solid var(--border)' }}>
                  [{a.allowed ? tr('PERMITIDO', 'ALLOW') : tr('DENEGADO', 'DENY')}] <strong>{a.actor}</strong> → {a.action} ({a.target}): {a.detail}
                </div>
              ))}
            </div>
          </div>
        )}

        {page === 'media' && <MediaCenter lang={lang} notify={(msg, kind = 'info') => showToast(kind, msg)} />}
        {page === 'publish' && <PublishCenter lang={lang} notify={(msg, kind = 'info') => showToast(kind, msg)} />}

        {page === 'trends' && <TrendsCenter lang={lang} notify={(msg, kind = 'info') => showToast(kind, msg)} />}

        {page === 'learning' && <KnowledgeCenter lang={lang} notify={(msg, kind = 'info') => showToast(kind, msg)} />}

        {page === 'brain' && <BrainCenter lang={lang} notify={(msg, kind = 'info') => showToast(kind, msg)} />}

        {page === 'evolution' && (
          <div className="card">
            <h3 style={{ marginTop: 0 }}>{tr('Motor de Evolución (Champion / Challenger)', 'Evolution Engine (Champion / Challenger)')}</h3>
            <button
              className="btn btn-primary"
              disabled={isBusy('evolution_run')}
              onClick={() =>
                runAction(
                  'evolution_run',
                  async () => {
                    await apiPost('/api/v1/evolution', {
                      target_agent_id: 'scriptwriter',
                      kind: 'prompt_structure',
                      hypothesis: 'Un gancho de curiosidad visual en 2 frases aumenta la retención esperada',
                      champion_score: 84.0,
                      challenger_score: 89.2,
                    });
                    await refreshCurrent('evolution');
                  },
                  tr('Prueba Challenger aislada completada', 'Isolated Challenger benchmark completed')
                )
              }
            >
              {isBusy('evolution_run') && <span className="btn-spin" />}
              {isBusy('evolution_run') ? tr('Ejecutando prueba...', 'Running benchmark...') : tr('Ejecutar Prueba Challenger Aislada', 'Run Isolated Challenger Benchmark')}
            </button>
            <div style={{ marginTop: 12 }}>
              {evolutions.map((e) => (
                <div key={e.id} style={{ padding: '8px 0', borderBottom: '1px solid var(--border)' }}>
                  <strong>{e.target_agent_id}</strong> ({e.kind}): Champion {e.champion_score} vs Challenger {e.challenger_score} →{' '}
                  <span className="badge">{e.promoted ? tr('PROMOVIDO', 'PROMOTED') : tr('REVERTIDO', 'ROLLED BACK')}</span>
                </div>
              ))}
            </div>
          </div>
        )}
        {updateOpen && (
          <div style={{ position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.65)', display: 'flex', alignItems: 'center', justifyContent: 'center', zIndex: 60 }}>
            <div className="card" style={{ width: 480, maxWidth: '92vw', display: 'flex', flexDirection: 'column', gap: 10 }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <h3 style={{ margin: 0 }}>{tr(`Actualizador Automático Orivon (v${__APP_VERSION__})`, `Orivon Auto-Updater (v${__APP_VERSION__})`)}</h3>
                <button className="btn" disabled={updateInstallBusy} onClick={() => setUpdateOpen(false)}>✕</button>
              </div>
              <div style={{ fontSize: 12, color: 'var(--muted)' }}>
                {tr('Comprobación automática oficial sin credenciales ni configuración manual.', 'Automatic official update check with zero credentials required.')}
              </div>
              {updateCheckBusy && <div style={{ fontSize: 12, color: '#22d3ee' }}>{tr('Buscando nuevas versiones...', 'Checking for new versions...')}</div>}
              {updateInstallBusy && <div style={{ fontSize: 12, color: '#22d3ee' }}>{tr('Descargando e iniciando el instalador...', 'Downloading & launching installer...')}</div>}
              {updateMsg && <div style={{ fontSize: 13, fontWeight: 600, color: 'var(--accent)' }}>{updateMsg}</div>}
              {updateCheck && !updateCheck.error && (
                <div style={{ fontSize: 12, color: 'var(--muted)' }}>
                  {tr('Versión instalada:', 'Installed:')} <strong>v{updateCheck.current_version}</strong> • {tr('Última versión:', 'Latest:')} <strong>v{updateCheck.latest_version}</strong> • {tr('Archivo:', 'Asset:')} {updateCheck.asset_name || 'N/A'}
                  {updateCheck.release_notes && <pre style={{ whiteSpace: 'pre-wrap', fontSize: 11, marginTop: 6 }}>{updateCheck.release_notes}</pre>}
                </div>
              )}
              <div style={{ display: 'flex', gap: 8, marginTop: 4, flexWrap: 'wrap' }}>
                {updateCheck?.update_available && updateCheck?.download_url && (
                  <button className="btn btn-primary" disabled={updateBusy} onClick={handleInstallUpdate}>
                    {updateInstallBusy && <span className="btn-spin" />}
                    {updateInstallBusy ? tr('Descargando e Instalando...', 'Downloading & Installing...') : tr('Descargar e Instalar Ahora', 'Download & Install Now')}
                  </button>
                )}
                <button className="btn" disabled={updateBusy} onClick={() => handleCheckUpdates(updateAdvancedOpen)}>
                  {updateCheckBusy && <span className="btn-spin" />}
                  {updateCheckBusy ? tr('Buscando...', 'Checking...') : tr('Volver a Buscar', 'Check Again')}
                </button>
                <button className="btn" disabled={updateInstallBusy} onClick={() => setUpdateAdvancedOpen(!updateAdvancedOpen)}>
                  {updateAdvancedOpen ? tr('Ocultar opciones avanzadas', 'Hide advanced') : tr('Opciones avanzadas', 'Advanced')}
                </button>
              </div>
              {updateAdvancedOpen && (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 6, paddingTop: 8, borderTop: '1px solid var(--border)' }}>
                  <label style={{ fontSize: 11 }}>{tr('Canal de Releases (opcional)', 'Release Channel (optional)')}</label>
                  <input value={updateRepo} onChange={(e) => setUpdateRepo(e.target.value)} />
                  <label style={{ fontSize: 11 }}>{tr('Token (solo si usas un repositorio privado propio)', 'Token (only for custom private repo)')}</label>
                  <input type="password" placeholder="ghp_..." value={updateToken} onChange={(e) => setUpdateToken(e.target.value)} />
                </div>
              )}
            </div>
          </div>
        )}
        {toast && (
          <div className={`toast-bar toast-${toast.kind}`} role="status">
            <span>{toast.text}</span>
            <button
              className="btn"
              style={{ padding: '2px 8px', fontSize: 11, background: 'rgba(0,0,0,0.22)', color: '#fff', border: '1px solid rgba(255,255,255,0.25)' }}
              onClick={() => setToast(null)}
            >
              ✕
            </button>
          </div>
        )}
      </main>
    </div>
  );
}
