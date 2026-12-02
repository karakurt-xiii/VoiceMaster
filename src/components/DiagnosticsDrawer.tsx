import React, { useEffect, useState } from 'react';
import { api } from '../api';
import { STRINGS, type Lang } from '../i18n';
import type { AudioDeviceList, DiagnosticsSnapshot } from '../types';
import { DiagnosticsIcon } from './Icons';

interface DiagnosticsDrawerProps {
  open: boolean;
  lang: Lang;
  devices: AudioDeviceList;
  monitorId: string | null;
  auditionDuration: number;
  diagnostics: DiagnosticsSnapshot;
  onChangeLang: (lang: Lang) => void;
  onSelectMonitor: (id: string | null) => void;
  onChangeAuditionDuration: (secs: number) => void;
  onRefreshDevices: () => void;
  onClose: () => void;
}

export const DiagnosticsDrawer: React.FC<DiagnosticsDrawerProps> = ({
  open,
  lang,
  devices,
  monitorId,
  auditionDuration,
  diagnostics,
  onChangeLang,
  onSelectMonitor,
  onChangeAuditionDuration,
  onRefreshDevices,
  onClose,
}) => {
  const [vbMsg, setVbMsg] = useState<string | null>(null);
  const t = STRINGS[lang];

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!open) return null;

  const hasVbCable = devices.outputs.some((d) => d.is_vb_cable);

  const formatRate = (rate: number, resampling: boolean, active: boolean) => {
    if (!active) return t.rateInactive;
    return resampling ? t.rateResampled(rate) : t.rateDirect(rate);
  };

  const handleOpenVbInstaller = async () => {
    setVbMsg(null);
    try {
      await api.openVbcableFolder();
      setVbMsg(t.vbOpenedMsg);
    } catch (err) {
      setVbMsg(String(err));
    }
  };

  return (
    <div
      className="drawer-backdrop"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <aside className="drawer-panel" aria-label={t.diagnosticsBtn}>
        <div className="drawer-header">
          <span className="drawer-title">
            <DiagnosticsIcon />
            {t.diagnosticsBtn}
          </span>
          <button type="button" className="btn btn-sm" onClick={onClose}>
            {t.close}
          </button>
        </div>

        <div className="drawer-body">
          {!hasVbCable && (
            <section className="drawer-section">
              <div className="error-banner">
                <span>{t.vbMissingText}</span>
                <div>
                  <button
                    type="button"
                    className="btn btn-sm btn-accent"
                    onClick={() => void handleOpenVbInstaller()}
                  >
                    {t.vbOpenBtn}
                  </button>
                </div>
                {vbMsg && <span style={{ color: 'var(--ink-secondary)' }}>{vbMsg}</span>}
              </div>
            </section>
          )}

          <section className="drawer-section">
            <div className="drawer-section-title">{t.languageSection}</div>
            <div className="toggle-row">
              <span className="h-slider-label">Русский / English</span>
              <div className="segmented">
                <button
                  type="button"
                  className={`seg-btn ${lang === 'ru' ? 'active' : ''}`}
                  onClick={() => onChangeLang('ru')}
                >
                  Русский
                </button>
                <button
                  type="button"
                  className={`seg-btn ${lang === 'en' ? 'active' : ''}`}
                  onClick={() => onChangeLang('en')}
                >
                  English
                </button>
              </div>
            </div>
          </section>

          <section className="drawer-section">
            <div className="drawer-section-title">{t.secMonitor}</div>
            <div className="field-col">
              <span className="field-label">{t.monitorSelectLabel}</span>
              <select
                className="select-field"
                value={monitorId ?? ''}
                onChange={(e) => onSelectMonitor(e.target.value || null)}
                style={{ width: '100%', maxWidth: 'none', height: 34 }}
              >
                <option value="">{t.notSelectedFemale}</option>
                {devices.outputs.map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.name} ({d.default_sample_rate} {t.hzUnit})
                  </option>
                ))}
              </select>
            </div>

            <div className="toggle-row" style={{ marginTop: 4 }}>
              <span className="h-slider-label">{t.auditionLenLabel}</span>
              <div className="segmented">
                {[5, 8, 10].map((sec) => (
                  <button
                    key={sec}
                    type="button"
                    className={`seg-btn ${auditionDuration === sec ? 'active' : ''}`}
                    onClick={() => onChangeAuditionDuration(sec)}
                  >
                    {sec} {t.secUnit}
                  </button>
                ))}
              </div>
            </div>

            <div style={{ display: 'flex', justifyContent: 'flex-start', marginTop: 4 }}>
              <button type="button" className="btn btn-sm" onClick={onRefreshDevices}>
                {t.refreshDevices}
              </button>
            </div>
          </section>

          <section className="drawer-section">
            <div className="drawer-section-title">{t.secStreams}</div>
            <div className="diag-table">
              <span className="diag-key">{t.engineStatus}</span>
              <span className={`diag-val ${diagnostics.engine_running ? '' : 'warn'}`}>
                {diagnostics.engine_running ? t.engineActive : t.engineStopped}
              </span>

              <span className="diag-key">{t.internalRateLabel}</span>
              <span className="diag-val">{t.internalRateVal(diagnostics.internal_rate)}</span>

              <span className="diag-key">{t.algoLatency}</span>
              <span className="diag-val">
                {diagnostics.latency_ms.toFixed(1)} {t.ms}
              </span>

              <span className="diag-key">{t.micInRow}</span>
              <span className={`diag-val ${diagnostics.input_resampling ? 'warn' : ''}`}>
                {formatRate(
                  diagnostics.input_rate,
                  diagnostics.input_resampling,
                  Boolean(diagnostics.input_device),
                )}
              </span>

              <span className="diag-key">{t.virtualOutRow}</span>
              <span className={`diag-val ${diagnostics.primary_resampling ? 'warn' : ''}`}>
                {formatRate(
                  diagnostics.primary_rate,
                  diagnostics.primary_resampling,
                  Boolean(diagnostics.primary_device),
                )}
              </span>

              <span className="diag-key">{t.monitorOutRow}</span>
              <span className={`diag-val ${diagnostics.monitor_resampling ? 'warn' : ''}`}>
                {formatRate(
                  diagnostics.monitor_rate,
                  diagnostics.monitor_resampling,
                  Boolean(diagnostics.monitor_device),
                )}
              </span>
            </div>
          </section>

          <section className="drawer-section">
            <div className="drawer-section-title">{t.secBuffers}</div>
            <div className="diag-table">
              <span className="diag-key">{t.bufIn}</span>
              <span className="diag-val">
                {diagnostics.in_overruns} / {diagnostics.in_underruns}
              </span>

              <span className="diag-key">{t.bufPri}</span>
              <span className="diag-val">
                {diagnostics.primary_overruns} / {diagnostics.primary_underruns}
              </span>

              <span className="diag-key">{t.bufMon}</span>
              <span className="diag-val">
                {diagnostics.monitor_overruns} / {diagnostics.monitor_underruns}
              </span>
            </div>
          </section>

          {diagnostics.last_error && (
            <section className="drawer-section">
              <div className="drawer-section-title">{t.secLastErr}</div>
              <div className="error-banner">{diagnostics.last_error}</div>
            </section>
          )}
        </div>
      </aside>
    </div>
  );
};
