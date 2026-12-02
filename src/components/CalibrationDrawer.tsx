import React, { useEffect } from 'react';
import { STRINGS, type Lang } from '../i18n';
import { DEFAULT_PARAMS, type DspParams } from '../types';
import { SlidersIcon } from './Icons';
import { PrecisionFader } from './PrecisionFader';

interface CalibrationDrawerProps {
  open: boolean;
  lang: Lang;
  params: DspParams;
  onChangeLang: (lang: Lang) => void;
  onChangeParam: <K extends keyof DspParams>(key: K, val: DspParams[K]) => void;
  onResetNeutral: () => void;
  onClose: () => void;
}

export const CalibrationDrawer: React.FC<CalibrationDrawerProps> = ({
  open,
  lang,
  params,
  onChangeLang,
  onChangeParam,
  onResetNeutral,
  onClose,
}) => {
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

  return (
    <div
      className="drawer-backdrop"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <aside className="drawer-panel" aria-label={t.calibrationBtn}>
        <div className="drawer-header">
          <span className="drawer-title">
            <SlidersIcon />
            {t.calibrationBtn}
          </span>
          <div style={{ display: 'flex', gap: 8 }}>
            <button type="button" className="btn btn-sm" onClick={onResetNeutral}>
              {t.resetDefault}
            </button>
            <button type="button" className="btn btn-sm" onClick={onClose}>
              {t.close}
            </button>
          </div>
        </div>

        <div className="drawer-body">
          {/* Язык интерфейса */}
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

          {/* Вход и шумоподавление */}
          <section className="drawer-section">
            <div className="drawer-section-title">{t.secInputGate}</div>
            <PrecisionFader
              label={t.inputGain}
              value={params.input_gain_db}
              defaultValue={DEFAULT_PARAMS.input_gain_db}
              min={-24}
              max={30}
              step={0.5}
              decimals={1}
              unit={t.dbUnit}
              bipolarZero={0}
              onChange={(v) => onChangeParam('input_gain_db', v)}
            />
            <PrecisionFader
              label={t.hpfFreq}
              value={params.hpf_freq}
              defaultValue={DEFAULT_PARAMS.hpf_freq}
              min={20}
              max={300}
              step={1}
              decimals={0}
              unit={t.hzUnit}
              onChange={(v) => onChangeParam('hpf_freq', v)}
            />
            <PrecisionFader
              label={t.gateThresh}
              value={params.gate_threshold_db}
              defaultValue={DEFAULT_PARAMS.gate_threshold_db}
              min={-80}
              max={-10}
              step={0.5}
              decimals={1}
              unit={t.dbUnit}
              onChange={(v) => onChangeParam('gate_threshold_db', v)}
            />
            <PrecisionFader
              label={t.gateRatio}
              value={params.gate_ratio}
              defaultValue={DEFAULT_PARAMS.gate_ratio}
              min={1.0}
              max={16.0}
              step={0.2}
              decimals={1}
              formatValue={(v) => `1:${v.toFixed(1)}`}
              onChange={(v) => onChangeParam('gate_ratio', v)}
            />
            <PrecisionFader
              label={t.gateRange}
              value={params.gate_range_db}
              defaultValue={DEFAULT_PARAMS.gate_range_db}
              min={0}
              max={60}
              step={1}
              decimals={0}
              unit={t.dbUnit}
              onChange={(v) => onChangeParam('gate_range_db', v)}
            />
          </section>

          {/* Тембр и согласные */}
          <section className="drawer-section">
            <div className="drawer-section-title">{t.secVocoder}</div>
            <PrecisionFader
              label={t.crossoverFreq}
              value={params.crossover_freq}
              defaultValue={DEFAULT_PARAMS.crossover_freq}
              min={1500}
              max={12000}
              step={50}
              decimals={0}
              unit={t.hzUnit}
              onChange={(v) => onChangeParam('crossover_freq', v)}
            />
            <PrecisionFader
              label={t.cepstralLifter}
              value={params.cepstral_lifter}
              defaultValue={DEFAULT_PARAMS.cepstral_lifter}
              min={24}
              max={160}
              step={1}
              decimals={0}
              unit={t.samplesUnit}
              onChange={(v) => onChangeParam('cepstral_lifter', Math.round(v))}
            />
            <div className="toggle-row">
              <span className="h-slider-label">{t.stftHop}</span>
              <div className="segmented">
                <button
                  type="button"
                  className={`seg-btn ${!params.low_latency_hop ? 'active' : ''}`}
                  onClick={() => onChangeParam('low_latency_hop', false)}
                >
                  {t.hop256}
                </button>
                <button
                  type="button"
                  className={`seg-btn ${params.low_latency_hop ? 'active' : ''}`}
                  onClick={() => onChangeParam('low_latency_hop', true)}
                >
                  {t.hop128}
                </button>
              </div>
            </div>
          </section>

          {/* 4-полосный параметрический эквалайзер */}
          <section className="drawer-section">
            <div className="drawer-section-title">{t.secEq}</div>
            <PrecisionFader
              label={t.eq1Freq}
              value={params.eq_body_freq}
              defaultValue={DEFAULT_PARAMS.eq_body_freq}
              min={40}
              max={400}
              step={5}
              decimals={0}
              unit={t.hzUnit}
              onChange={(v) => onChangeParam('eq_body_freq', v)}
            />
            <PrecisionFader
              label={t.eq1Gain}
              value={params.eq_body_gain_db}
              defaultValue={DEFAULT_PARAMS.eq_body_gain_db}
              min={-12}
              max={18}
              step={0.1}
              decimals={1}
              unit={t.dbUnit}
              bipolarZero={0}
              onChange={(v) => onChangeParam('eq_body_gain_db', v)}
            />
            <PrecisionFader
              label={t.eq1Q}
              value={params.eq_body_q}
              defaultValue={DEFAULT_PARAMS.eq_body_q}
              min={0.3}
              max={4.0}
              step={0.05}
              decimals={2}
              onChange={(v) => onChangeParam('eq_body_q', v)}
            />

            <PrecisionFader
              label={t.eq2Freq}
              value={params.eq_mud_freq}
              defaultValue={DEFAULT_PARAMS.eq_mud_freq}
              min={150}
              max={1000}
              step={5}
              decimals={0}
              unit={t.hzUnit}
              onChange={(v) => onChangeParam('eq_mud_freq', v)}
            />
            <PrecisionFader
              label={t.eq2Gain}
              value={params.eq_mud_gain_db}
              defaultValue={DEFAULT_PARAMS.eq_mud_gain_db}
              min={-18}
              max={12}
              step={0.1}
              decimals={1}
              unit={t.dbUnit}
              bipolarZero={0}
              onChange={(v) => onChangeParam('eq_mud_gain_db', v)}
            />
            <PrecisionFader
              label={t.eq2Q}
              value={params.eq_mud_q}
              defaultValue={DEFAULT_PARAMS.eq_mud_q}
              min={0.3}
              max={6.0}
              step={0.05}
              decimals={2}
              onChange={(v) => onChangeParam('eq_mud_q', v)}
            />

            <PrecisionFader
              label={t.eq3Freq}
              value={params.eq_presence_freq}
              defaultValue={DEFAULT_PARAMS.eq_presence_freq}
              min={800}
              max={6000}
              step={50}
              decimals={0}
              unit={t.hzUnit}
              onChange={(v) => onChangeParam('eq_presence_freq', v)}
            />
            <PrecisionFader
              label={t.eq3Gain}
              value={params.eq_presence_gain_db}
              defaultValue={DEFAULT_PARAMS.eq_presence_gain_db}
              min={-18}
              max={15}
              step={0.1}
              decimals={1}
              unit={t.dbUnit}
              bipolarZero={0}
              onChange={(v) => onChangeParam('eq_presence_gain_db', v)}
            />
            <PrecisionFader
              label={t.eq3Q}
              value={params.eq_presence_q}
              defaultValue={DEFAULT_PARAMS.eq_presence_q}
              min={0.3}
              max={6.0}
              step={0.05}
              decimals={2}
              onChange={(v) => onChangeParam('eq_presence_q', v)}
            />

            <PrecisionFader
              label={t.eq4Freq}
              value={params.eq_air_freq}
              defaultValue={DEFAULT_PARAMS.eq_air_freq}
              min={3000}
              max={18000}
              step={100}
              decimals={0}
              unit={t.hzUnit}
              onChange={(v) => onChangeParam('eq_air_freq', v)}
            />
            <PrecisionFader
              label={t.eq4Gain}
              value={params.eq_air_gain_db}
              defaultValue={DEFAULT_PARAMS.eq_air_gain_db}
              min={-12}
              max={15}
              step={0.1}
              decimals={1}
              unit={t.dbUnit}
              bipolarZero={0}
              onChange={(v) => onChangeParam('eq_air_gain_db', v)}
            />
            <PrecisionFader
              label={t.eq4Q}
              value={params.eq_air_q}
              defaultValue={DEFAULT_PARAMS.eq_air_q}
              min={0.3}
              max={4.0}
              step={0.05}
              decimals={2}
              onChange={(v) => onChangeParam('eq_air_q', v)}
            />
          </section>

          {/* Де-эссер, компрессор, выход и лимитер */}
          <section className="drawer-section">
            <div className="drawer-section-title">{t.secDynamics}</div>
            <PrecisionFader
              label={t.deesserThresh}
              value={params.deesser_threshold_db}
              defaultValue={DEFAULT_PARAMS.deesser_threshold_db}
              min={-60}
              max={0}
              step={0.5}
              decimals={1}
              unit={t.dbUnit}
              onChange={(v) => onChangeParam('deesser_threshold_db', v)}
            />
            <PrecisionFader
              label={t.deesserMaxRed}
              value={params.deesser_max_reduction_db}
              defaultValue={DEFAULT_PARAMS.deesser_max_reduction_db}
              min={0}
              max={24}
              step={0.5}
              decimals={1}
              unit={t.dbUnit}
              onChange={(v) => onChangeParam('deesser_max_reduction_db', v)}
            />
            <PrecisionFader
              label={t.compThresh}
              value={params.comp_threshold_db}
              defaultValue={DEFAULT_PARAMS.comp_threshold_db}
              min={-60}
              max={0}
              step={0.5}
              decimals={1}
              unit={t.dbUnit}
              onChange={(v) => onChangeParam('comp_threshold_db', v)}
            />
            <PrecisionFader
              label={t.compAtk}
              value={params.comp_attack_ms}
              defaultValue={DEFAULT_PARAMS.comp_attack_ms}
              min={0.5}
              max={100}
              step={0.5}
              decimals={1}
              unit={t.ms}
              onChange={(v) => onChangeParam('comp_attack_ms', v)}
            />
            <PrecisionFader
              label={t.compRel}
              value={params.comp_release_ms}
              defaultValue={DEFAULT_PARAMS.comp_release_ms}
              min={10}
              max={1000}
              step={5}
              decimals={0}
              unit={t.ms}
              onChange={(v) => onChangeParam('comp_release_ms', v)}
            />
            <PrecisionFader
              label={t.compMakeup}
              value={params.comp_makeup_db}
              defaultValue={DEFAULT_PARAMS.comp_makeup_db}
              min={-12}
              max={24}
              step={0.5}
              decimals={1}
              unit={t.dbUnit}
              bipolarZero={0}
              onChange={(v) => onChangeParam('comp_makeup_db', v)}
            />
            <PrecisionFader
              label={t.outGain}
              value={params.output_gain_db}
              defaultValue={DEFAULT_PARAMS.output_gain_db}
              min={-24}
              max={24}
              step={0.5}
              decimals={1}
              unit={t.dbUnit}
              bipolarZero={0}
              onChange={(v) => onChangeParam('output_gain_db', v)}
            />
            <PrecisionFader
              label={t.limiterCeiling}
              value={params.limiter_ceiling_db}
              defaultValue={DEFAULT_PARAMS.limiter_ceiling_db}
              min={-12}
              max={-0.1}
              step={0.1}
              decimals={1}
              unit="dBFS"
              onChange={(v) => onChangeParam('limiter_ceiling_db', v)}
            />
          </section>
        </div>
      </aside>
    </div>
  );
};
