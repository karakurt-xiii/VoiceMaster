import React, { useCallback, useEffect, useRef, useState } from 'react';
import { api } from './api';
import { AudioMeters } from './components/AudioMeters';
import { CalibrationDrawer } from './components/CalibrationDrawer';
import { DiagnosticsDrawer } from './components/DiagnosticsDrawer';
import {
  CableIcon,
  DiagnosticsIcon,
  EditIcon,
  HeadphonesIcon,
  MicIcon,
  PlayIcon,
  PlusIcon,
  SlidersIcon,
  StopIcon,
  TapeRecordIcon,
  TrashIcon,
  WaveIcon,
} from './components/Icons';
import { LanguageModal } from './components/LanguageModal';
import { PrecisionFader } from './components/PrecisionFader';
import { TitleBar } from './components/TitleBar';
import { STRINGS, type Lang } from './i18n';
import {
  DEFAULT_PARAMS,
  type AudioDeviceList,
  type AuditionStatus,
  type DiagnosticsSnapshot,
  type DspParams,
  type MetersDto,
  type Preset,
} from './types';

const DRAFT_ID = '__draft__';

const INITIAL_DIAGNOSTICS: DiagnosticsSnapshot = {
  engine_running: false,
  input_device: null,
  input_rate: 48000,
  input_resampling: false,
  input_channels: 1,
  primary_device: null,
  primary_rate: 48000,
  primary_resampling: false,
  primary_channels: 2,
  monitor_device: null,
  monitor_rate: 48000,
  monitor_resampling: false,
  monitor_channels: 2,
  monitor_enabled: false,
  internal_rate: 48000,
  latency_ms: 17.5,
  in_overruns: 0,
  in_underruns: 0,
  primary_overruns: 0,
  primary_underruns: 0,
  monitor_overruns: 0,
  monitor_underruns: 0,
  last_error: null,
};

const INITIAL_AUDITION: AuditionStatus = {
  mode: 'idle',
  wet: true,
  recorded_seconds: 0,
  max_seconds: 5,
  playback_progress: 0,
};

export const App: React.FC = () => {
  const [lang, setLang] = useState<Lang>('ru');
  const [showLangPicker, setShowLangPicker] = useState<boolean>(false);

  const [params, setParams] = useState<DspParams>(DEFAULT_PARAMS);
  const [presets, setPresets] = useState<Preset[]>([]);
  const [activePresetId, setActivePresetId] = useState<string | null>(null);
  const [draftName, setDraftName] = useState<string>('Новый пресет');
  const [renaming, setRenaming] = useState<boolean>(false);
  const [renameText, setRenameText] = useState<string>('');

  const [devices, setDevices] = useState<AudioDeviceList>({ inputs: [], outputs: [] });
  const [inputId, setInputId] = useState<string | null>(null);
  const [primaryId, setPrimaryId] = useState<string | null>(null);
  const [monitorId, setMonitorId] = useState<string | null>(null);
  const [monitorEnabled, setMonitorEnabled] = useState<boolean>(false);

  const [auditionDuration, setAuditionDuration] = useState<number>(5);
  const [audition, setAudition] = useState<AuditionStatus>(INITIAL_AUDITION);
  const [diagnostics, setDiagnostics] = useState<DiagnosticsSnapshot>(INITIAL_DIAGNOSTICS);
  const [gateOpen, setGateOpen] = useState<boolean>(false);

  const [drawer, setDrawer] = useState<'none' | 'calibration' | 'diagnostics'>('none');

  const metersRef = useRef<MetersDto>({
    input_rms_db: -90,
    input_peak_db: -90,
    output_rms_db: -90,
    output_peak_db: -90,
    comp_gr_db: 0,
    gate_open: false,
  });

  const saveTimerRef = useRef<number | null>(null);
  const renameCancelledRef = useRef<boolean>(false);
  const langPickedRef = useRef<Lang | null>(null);

  const t = STRINGS[lang];

  const refreshDevices = useCallback(async () => {
    try {
      const list = await api.getDevices();
      setDevices(list);
      return list;
    } catch {
      return null;
    }
  }, []);

  // Initial load from Tauri backend
  useEffect(() => {
    let mounted = true;
    const init = async () => {
      try {
        const [ws, loadedPresets, snap] = await Promise.all([
          api.getWorkspaceState(),
          api.getPresets(),
          api.getTelemetry(),
        ]);
        const devList = await refreshDevices();
        if (!mounted) return;

        if (ws.language === 'ru' || ws.language === 'en') {
          setLang(ws.language);
          langPickedRef.current = ws.language;
        } else {
          setShowLangPicker(true);
        }

        setPresets(loadedPresets);
        const validPreset = loadedPresets.find((p) => p.id === ws.active_preset_id);
        setActivePresetId(validPreset ? validPreset.id : null);
        const initialParams = ws.params ?? DEFAULT_PARAMS;
        setParams(initialParams);
        void api.setParams(initialParams);

        setDiagnostics(snap.diagnostics);
        setAudition(snap.audition);
        setMonitorEnabled(snap.diagnostics.monitor_enabled);

        if (snap.diagnostics.input_device) setInputId(snap.diagnostics.input_device);
        else if (devList?.inputs[0]) setInputId(devList.inputs[0].id);

        if (snap.diagnostics.primary_device) setPrimaryId(snap.diagnostics.primary_device);
        else {
          const vb = devList?.outputs.find((d) => d.is_vb_cable);
          if (vb) setPrimaryId(vb.id);
        }

        if (snap.diagnostics.monitor_device) setMonitorId(snap.diagnostics.monitor_device);
        else {
          const mon = devList?.outputs.find((d) => !d.is_vb_cable);
          if (mon) setMonitorId(mon.id);
        }
      } catch {
        // Standalone preview fallback
      }
    };
    void init();
    return () => {
      mounted = false;
    };
  }, [refreshDevices]);

  const refreshTelemetryNow = useCallback(async () => {
    try {
      const snap = await api.getTelemetry();
      metersRef.current = snap.meters;
      setGateOpen(snap.meters.gate_open);
      setDiagnostics(snap.diagnostics);
      setAudition(snap.audition);
    } catch {
      // Ignore outside Tauri
    }
  }, []);

  // Telemetry polling (30 FPS canvas update, 10 Hz metadata sync)
  useEffect(() => {
    let alive = true;
    let tick = 0;
    const timer = window.setInterval(async () => {
      try {
        const snap = await api.getTelemetry();
        if (!alive) return;
        metersRef.current = snap.meters;
        tick += 1;
        if (tick % 3 === 0) {
          setGateOpen(snap.meters.gate_open);
          setDiagnostics(snap.diagnostics);
          setAudition(snap.audition);
        }
      } catch {
        // Ignore outside Tauri
      }
    }, 33);

    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, []);

  const persistWorkspaceDebounced = useCallback(
    (presetId: string | null, nextLang: Lang | null, nextParams: DspParams) => {
      if (saveTimerRef.current) window.clearTimeout(saveTimerRef.current);
      saveTimerRef.current = window.setTimeout(() => {
        const realId = presetId === DRAFT_ID ? null : presetId;
        void api.saveWorkspace(realId, nextLang, nextParams).catch(() => {});
        if (realId) {
          void api
            .updatePreset(realId, nextParams)
            .then((updated) => setPresets(updated))
            .catch(() => {});
        }
      }, 250);
    },
    [],
  );

  const handleSelectLanguage = useCallback(
    (nextLang: Lang) => {
      setLang(nextLang);
      langPickedRef.current = nextLang;
      setShowLangPicker(false);
      const realId = activePresetId === DRAFT_ID ? null : activePresetId;
      void api.saveWorkspace(realId, nextLang, params).catch(() => {});
    },
    [activePresetId, params],
  );

  const materializeDraftIfNeeded = useCallback(
    async (nameToUse: string, nextParams: DspParams) => {
      try {
        const [created, list] = await api.createPreset(nameToUse, nextParams);
        setPresets(list);
        setActivePresetId(created.id);
        void api.saveWorkspace(created.id, langPickedRef.current, nextParams).catch(() => {});
      } catch {
        // Ignore outside Tauri
      }
    },
    [],
  );

  const updateParam = useCallback(
    <K extends keyof DspParams>(key: K, value: DspParams[K]) => {
      setParams((prev) => {
        const next = { ...prev, [key]: value };
        void api.setParams(next).catch(() => {});
        if (activePresetId === DRAFT_ID) {
          void materializeDraftIfNeeded(draftName, next);
        } else {
          persistWorkspaceDebounced(activePresetId, langPickedRef.current, next);
        }
        return next;
      });
    },
    [activePresetId, draftName, materializeDraftIfNeeded, persistWorkspaceDebounced],
  );

  const handleSelectPreset = useCallback(
    (idValue: string) => {
      setRenaming(false);
      if (!idValue) {
        setActivePresetId(null);
        void api.saveWorkspace(null, langPickedRef.current, params).catch(() => {});
        return;
      }
      if (idValue === DRAFT_ID) return;
      const found = presets.find((p) => p.id === idValue);
      if (!found) return;
      setActivePresetId(found.id);
      const next: DspParams = { ...found.params, bypass: params.bypass };
      setParams(next);
      void api.setParams(next).catch(() => {});
      void api.saveWorkspace(found.id, langPickedRef.current, next).catch(() => {});
    },
    [presets, params],
  );

  const handleNewPreset = useCallback(() => {
    const idx = presets.length + 1;
    const defaultName = `${t.newPresetDefault} ${idx}`;
    setDraftName(defaultName);
    setActivePresetId(DRAFT_ID);
    setRenameText(defaultName);
    setRenaming(false);
  }, [presets.length, t.newPresetDefault]);

  const startRename = useCallback(() => {
    renameCancelledRef.current = false;
    if (activePresetId === DRAFT_ID) {
      setRenameText(draftName);
      setRenaming(true);
      return;
    }
    const found = presets.find((p) => p.id === activePresetId);
    if (!found) return;
    setRenameText(found.name);
    setRenaming(true);
  }, [activePresetId, draftName, presets]);

  const commitRename = useCallback(async () => {
    if (renameCancelledRef.current) {
      renameCancelledRef.current = false;
      setRenaming(false);
      return;
    }
    const clean = renameText.trim();
    setRenaming(false);
    if (!clean) return;

    if (activePresetId === DRAFT_ID) {
      setDraftName(clean);
      await materializeDraftIfNeeded(clean, params);
    } else if (activePresetId) {
      try {
        const updated = await api.renamePreset(activePresetId, clean);
        setPresets(updated);
      } catch {
        // Ignore outside Tauri
      }
    }
  }, [activePresetId, materializeDraftIfNeeded, params, renameText]);

  const handleDeleteActivePreset = useCallback(async () => {
    setRenaming(false);
    if (!activePresetId) return;
    if (activePresetId === DRAFT_ID) {
      setActivePresetId(null);
      return;
    }
    try {
      const updated = await api.deletePreset(activePresetId);
      setPresets(updated);
      setActivePresetId(null);
      void api.saveWorkspace(null, langPickedRef.current, params).catch(() => {});
    } catch {
      // Ignore outside Tauri
    }
  }, [activePresetId, params]);

  const handleResetNeutral = useCallback(() => {
    const next = { ...DEFAULT_PARAMS, bypass: params.bypass };
    setParams(next);
    void api.setParams(next).catch(() => {});
    if (activePresetId === DRAFT_ID) {
      setActivePresetId(null);
      void api.saveWorkspace(null, langPickedRef.current, next).catch(() => {});
    } else {
      persistWorkspaceDebounced(activePresetId, langPickedRef.current, next);
    }
  }, [activePresetId, params.bypass, persistWorkspaceDebounced]);

  const handleRoutingChange = useCallback(
    (nextIn: string | null, nextPri: string | null, nextMon: string | null) => {
      setInputId(nextIn);
      setPrimaryId(nextPri);
      setMonitorId(nextMon);
      void api.setRouting(nextIn, nextPri, nextMon).catch(() => {});
    },
    [],
  );

  const toggleMonitor = useCallback(() => {
    setMonitorEnabled((prev) => {
      const next = !prev;
      void api.setMonitorEnabled(next).catch(() => {});
      return next;
    });
  }, []);

  const baselineParams =
    presets.find((p) => p.id === activePresetId)?.params ?? DEFAULT_PARAMS;

  const isRecording = audition.mode === 'recording';
  const isPlaying = audition.mode === 'playing';
  const hasRecording = audition.recorded_seconds >= 0.2;

  return (
    <div className="app-shell">
      <TitleBar lang={lang} />

      <header className="top-bar">
        <div className="preset-toolbar">
          {renaming ? (
            <>
              <input
                type="text"
                className="text-input"
                autoFocus
                value={renameText}
                placeholder={t.presetNamePlaceholder}
                onChange={(e) => setRenameText(e.target.value)}
                onBlur={() => void commitRename()}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') void commitRename();
                  if (e.key === 'Escape') {
                    renameCancelledRef.current = true;
                    setRenaming(false);
                  }
                }}
              />
              <button type="button" className="btn btn-accent" onClick={() => void commitRename()}>
                {t.done}
              </button>
            </>
          ) : (
            <>
              <select
                aria-label={t.presetAria}
                className="select-field"
                value={activePresetId ?? ''}
                onChange={(e) => handleSelectPreset(e.target.value)}
              >
                <option value="">{t.noPreset}</option>
                {activePresetId === DRAFT_ID && (
                  <option value={DRAFT_ID}>
                    {draftName} {t.draftSuffix}
                  </option>
                )}
                {presets.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))}
              </select>

              <button
                type="button"
                className="btn"
                data-tip={t.newPresetTip}
                onClick={handleNewPreset}
              >
                <PlusIcon />
                <span>{t.newPreset}</span>
              </button>

              {activePresetId && (
                <>
                  <button
                    type="button"
                    className="btn btn-icon"
                    data-tip={t.renameTip}
                    aria-label={t.renameTip}
                    onClick={startRename}
                  >
                    <EditIcon />
                  </button>
                  <button
                    type="button"
                    className="btn btn-icon"
                    data-tip={t.deleteTip}
                    aria-label={t.deleteTip}
                    onClick={() => void handleDeleteActivePreset()}
                  >
                    <TrashIcon />
                  </button>
                </>
              )}

              {activePresetId === DRAFT_ID && (
                <span className="draft-badge">{t.draftBadge}</span>
              )}
            </>
          )}
        </div>

        <div className="top-controls">
          <div className="status-readout">
            <span className={`status-dot ${diagnostics.engine_running ? 'active' : ''}`} />
            <span>
              48 {t.khz} · ~{diagnostics.latency_ms.toFixed(0)} {t.ms}
            </span>
          </div>

          <button
            type="button"
            className="btn"
            onClick={() => setDrawer('calibration')}
          >
            <SlidersIcon />
            <span>{t.calibrationBtn}</span>
          </button>

          <button
            type="button"
            className="btn"
            onClick={() => setDrawer('diagnostics')}
          >
            <DiagnosticsIcon />
            <span>{t.diagnosticsBtn}</span>
          </button>
        </div>
      </header>

      <main className="main-workspace">
        <section className="transport-grid">
          <div className="field-col">
            <label className="field-label" htmlFor="input-select">
              <MicIcon />
              {t.micLabel}
            </label>
            <select
              id="input-select"
              className="select-field"
              value={inputId ?? ''}
              onChange={(e) =>
                handleRoutingChange(e.target.value || null, primaryId, monitorId)
              }
            >
              <option value="">{t.notSelected}</option>
              {devices.inputs.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.name}
                </option>
              ))}
            </select>
          </div>

          <div className="field-col">
            <label className="field-label" htmlFor="primary-select">
              <CableIcon />
              {t.virtualOutLabel}
            </label>
            <select
              id="primary-select"
              className="select-field"
              value={primaryId ?? ''}
              onChange={(e) =>
                handleRoutingChange(inputId, e.target.value || null, monitorId)
              }
            >
              <option value="">{t.notSelected}</option>
              {devices.outputs.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.name}
                </option>
              ))}
            </select>
          </div>

          <button
            type="button"
            className={`btn master-toggle ${!params.bypass ? 'btn-solid-accent' : ''}`}
            onClick={() => updateParam('bypass', !params.bypass)}
          >
            <WaveIcon />
            <span>{params.bypass ? t.bypassOn : t.processingOn}</span>
          </button>
        </section>

        <section className="monitoring-row">
          <div className="panel-box">
            <div className="panel-header">
              <span className="panel-title-icon">
                <WaveIcon />
                {t.levelsTitle}
              </span>
              <span style={{ fontFamily: 'var(--font-mono)', fontSize: 11.5 }}>
                {t.gateLabel}: {gateOpen ? t.gateOpen : t.gateClosed}
              </span>
            </div>
            <AudioMeters lang={lang} metersRef={metersRef} />
          </div>

          <div className="panel-box">
            <div className="panel-header">
              <span className="panel-title-icon">
                <HeadphonesIcon />
                {t.verifyTitle}
              </span>
              <span style={{ fontSize: 11.5 }}>
                {monitorId ? monitorId : t.monitorNotSelected}
              </span>
            </div>

            <div className="verification-actions">
              <button
                type="button"
                className={`btn btn-sm ${monitorEnabled ? 'btn-accent' : ''}`}
                onClick={toggleMonitor}
              >
                <HeadphonesIcon size={13} />
                <span>{monitorEnabled ? t.monitorOn : t.monitorOff}</span>
              </button>

              {!isRecording ? (
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() => {
                    void api
                      .startAuditionRecord(auditionDuration)
                      .then(() => refreshTelemetryNow());
                  }}
                >
                  <TapeRecordIcon size={13} />
                  <span>{t.testRecBtn(auditionDuration)}</span>
                </button>
              ) : (
                <button
                  type="button"
                  className="btn btn-sm btn-solid-accent"
                  onClick={() => {
                    void api.stopAudition().then(() => refreshTelemetryNow());
                  }}
                >
                  <StopIcon size={12} />
                  <span>
                    {t.recordingProgress(
                      audition.recorded_seconds.toFixed(1),
                      audition.max_seconds.toFixed(0),
                    )}
                  </span>
                </button>
              )}

              {!isPlaying ? (
                <button
                  type="button"
                  className="btn btn-sm"
                  disabled={!hasRecording || isRecording}
                  onClick={() => {
                    void api
                      .playAudition(audition.wet)
                      .then(() => refreshTelemetryNow());
                  }}
                >
                  <PlayIcon size={12} />
                  <span>{t.listenBtn}</span>
                </button>
              ) : (
                <button
                  type="button"
                  className="btn btn-sm btn-accent"
                  onClick={() => {
                    void api.stopAudition().then(() => refreshTelemetryNow());
                  }}
                >
                  <StopIcon size={12} />
                  <span>{t.stopPct(Math.round(audition.playback_progress * 100))}</span>
                </button>
              )}

              <div className="segmented" aria-label="A/B">
                <button
                  type="button"
                  className={`seg-btn ${!audition.wet ? 'active' : ''}`}
                  onClick={() => {
                    void api.setAuditionWet(false).then(() => refreshTelemetryNow());
                  }}
                >
                  {t.dryBtn}
                </button>
                <button
                  type="button"
                  className={`seg-btn ${audition.wet ? 'active' : ''}`}
                  onClick={() => {
                    void api.setAuditionWet(true).then(() => refreshTelemetryNow());
                  }}
                >
                  {t.wetBtn}
                </button>
              </div>
            </div>

            <div className="caution-note">{t.cautionNote}</div>
          </div>
        </section>

        <section className="macro-section">
          <div className="macro-header">
            <span className="macro-title">{t.voiceShapingTitle}</span>
            <span className="macro-hint">{t.macroHint}</span>
          </div>

          <div className="macro-faders">
            <PrecisionFader
              orientation="vertical"
              label={t.pitchLabel}
              subtitle={t.pitchSub}
              value={params.pitch_semitones}
              defaultValue={baselineParams.pitch_semitones}
              min={-12.0}
              max={12.0}
              step={0.1}
              decimals={1}
              unit={t.stUnit}
              bipolarZero={0}
              onChange={(v) => updateParam('pitch_semitones', v)}
            />

            <PrecisionFader
              orientation="vertical"
              label={t.formantLabel}
              subtitle={t.formantSub}
              value={params.formant_semitones}
              defaultValue={baselineParams.formant_semitones}
              min={-12.0}
              max={12.0}
              step={0.1}
              decimals={1}
              unit={t.stUnit}
              bipolarZero={0}
              onChange={(v) => updateParam('formant_semitones', v)}
            />

            <PrecisionFader
              orientation="vertical"
              label={t.bodyLabel}
              subtitle={t.bodySub(Math.round(params.eq_body_freq))}
              value={params.eq_body_gain_db}
              defaultValue={baselineParams.eq_body_gain_db}
              min={-12.0}
              max={18.0}
              step={0.1}
              decimals={1}
              unit={t.dbUnit}
              bipolarZero={0}
              onChange={(v) => updateParam('eq_body_gain_db', v)}
            />

            <PrecisionFader
              orientation="vertical"
              label={t.warmthLabel}
              subtitle={t.warmthSub}
              value={params.warmth * 100}
              defaultValue={baselineParams.warmth * 100}
              min={0}
              max={100}
              step={1}
              decimals={0}
              unit="%"
              formatValue={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateParam('warmth', Number((v / 100).toFixed(3)))}
            />

            <PrecisionFader
              orientation="vertical"
              label={t.compLabel}
              subtitle={t.compSub}
              value={params.comp_ratio}
              defaultValue={baselineParams.comp_ratio}
              min={1.0}
              max={12.0}
              step={0.1}
              decimals={1}
              formatValue={(v) => `${v.toFixed(1)}:1`}
              onChange={(v) => updateParam('comp_ratio', v)}
            />
          </div>
        </section>
      </main>

      <CalibrationDrawer
        open={drawer === 'calibration'}
        lang={lang}
        params={params}
        onChangeLang={handleSelectLanguage}
        onChangeParam={updateParam}
        onResetNeutral={handleResetNeutral}
        onClose={() => setDrawer('none')}
      />

      <DiagnosticsDrawer
        open={drawer === 'diagnostics'}
        lang={lang}
        devices={devices}
        monitorId={monitorId}
        auditionDuration={auditionDuration}
        diagnostics={diagnostics}
        onChangeLang={handleSelectLanguage}
        onSelectMonitor={(mon) => handleRoutingChange(inputId, primaryId, mon)}
        onChangeAuditionDuration={setAuditionDuration}
        onRefreshDevices={() => void refreshDevices()}
        onClose={() => setDrawer('none')}
      />

      <LanguageModal open={showLangPicker} onSelect={handleSelectLanguage} />
    </div>
  );
};

export default App;
