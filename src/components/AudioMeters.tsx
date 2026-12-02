import React, { useEffect, useRef } from 'react';
import { STRINGS, type Lang } from '../i18n';
import type { MetersDto } from '../types';

interface AudioMetersProps {
  lang: Lang;
  metersRef: React.MutableRefObject<MetersDto>;
}

const DB_MIN = -60;
const DB_MAX = 0;

function dbToNorm(db: number): number {
  return Math.min(1, Math.max(0, (db - DB_MIN) / (DB_MAX - DB_MIN)));
}

export const AudioMeters: React.FC<AudioMetersProps> = ({ lang, metersRef }) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const langRef = useRef<Lang>(lang);
  langRef.current = lang;

  useEffect(() => {
    let rafId = 0;
    const smooth = {
      inRms: -60,
      inPeak: -60,
      outRms: -60,
      outPeak: -60,
      gr: 0,
    };

    const draw = () => {
      const canvas = canvasRef.current;
      if (canvas) {
        const dpr = window.devicePixelRatio || 1;
        const w = canvas.clientWidth;
        const h = canvas.clientHeight;
        if (w > 0 && h > 0) {
          if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
            canvas.width = Math.round(w * dpr);
            canvas.height = Math.round(h * dpr);
          }
          const ctx = canvas.getContext('2d');
          if (ctx) {
            ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
            ctx.clearRect(0, 0, w, h);

            const t = STRINGS[langRef.current];
            const m = metersRef.current;
            smooth.inRms += (m.input_rms_db - smooth.inRms) * 0.35;
            smooth.inPeak += (m.input_peak_db - smooth.inPeak) * 0.45;
            smooth.outRms += (m.output_rms_db - smooth.outRms) * 0.35;
            smooth.outPeak += (m.output_peak_db - smooth.outPeak) * 0.45;
            smooth.gr += (m.comp_gr_db - smooth.gr) * 0.35;

            const labelW = 96;
            const valW = 58;
            const barW = Math.max(40, w - labelW - valW);
            const barH = 12;
            const rows = [
              {
                label: t.meterIn,
                rms: dbToNorm(smooth.inRms),
                peak: dbToNorm(smooth.inPeak),
                text: `${smooth.inPeak <= -59 ? '−∞' : smooth.inPeak.toFixed(1)} ${t.dbUnit}`,
                isGr: false,
              },
              {
                label: t.meterOut,
                rms: dbToNorm(smooth.outRms),
                peak: dbToNorm(smooth.outPeak),
                text: `${smooth.outPeak <= -59 ? '−∞' : smooth.outPeak.toFixed(1)} ${t.dbUnit}`,
                isGr: false,
              },
              {
                label: t.meterGr,
                rms: Math.min(1, Math.max(0, smooth.gr / 18)),
                peak: 0,
                text: `-${smooth.gr.toFixed(1)} ${t.dbUnit}`,
                isGr: true,
              },
            ];

            ctx.font = '12px "Golos Text", sans-serif';
            ctx.textBaseline = 'middle';

            rows.forEach((row, idx) => {
              const y = idx * 30 + 6;
              const midY = y + barH / 2;

              ctx.fillStyle = '#8E8B84';
              ctx.textAlign = 'left';
              ctx.fillText(row.label, 0, midY);

              ctx.fillStyle = '#121211';
              ctx.fillRect(labelW, y, barW, barH);
              ctx.strokeStyle = '#2A2A27';
              ctx.lineWidth = 1;
              ctx.strokeRect(labelW + 0.5, y + 0.5, barW - 1, barH - 1);

              if (row.isGr) {
                const fillW = Math.round(row.rms * (barW - 2));
                if (fillW > 0) {
                  ctx.fillStyle = '#C86D44';
                  ctx.fillRect(labelW + barW - 1 - fillW, y + 1, fillW, barH - 2);
                }
              } else {
                const fillW = Math.round(row.rms * (barW - 2));
                if (fillW > 0) {
                  ctx.fillStyle = '#EAE7E0';
                  ctx.fillRect(labelW + 1, y + 1, fillW, barH - 2);
                }
                const peakX = Math.round(row.peak * (barW - 3));
                if (peakX > 1) {
                  ctx.fillStyle = row.peak > 0.96 ? '#C86D44' : '#8E8B84';
                  ctx.fillRect(labelW + 1 + peakX, y + 1, 2, barH - 2);
                }
              }

              ctx.font = '11.5px "PT Mono", monospace';
              ctx.fillStyle = row.isGr && smooth.gr > 0.3 ? '#C86D44' : '#EAE7E0';
              ctx.textAlign = 'right';
              ctx.fillText(row.text, w, midY);
              ctx.font = '12px "Golos Text", sans-serif';
            });
          }
        }
      }
      rafId = requestAnimationFrame(draw);
    };

    rafId = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(rafId);
  }, [metersRef]);

  return (
    <div className="meters-canvas-wrap">
      <canvas ref={canvasRef} className="meters-canvas" />
    </div>
  );
};
