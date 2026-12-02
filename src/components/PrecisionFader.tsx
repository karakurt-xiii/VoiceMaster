import React, { useCallback, useRef, useState } from 'react';

interface PrecisionFaderProps {
  label: string;
  subtitle?: string;
  value: number;
  defaultValue: number;
  min: number;
  max: number;
  step?: number;
  decimals?: number;
  unit?: string;
  bipolarZero?: number;
  orientation?: 'vertical' | 'horizontal';
  formatValue?: (val: number) => string;
  onChange: (next: number) => void;
}

export const PrecisionFader: React.FC<PrecisionFaderProps> = ({
  label,
  subtitle,
  value,
  defaultValue,
  min,
  max,
  step = 0.1,
  decimals = 1,
  unit = '',
  bipolarZero,
  orientation = 'horizontal',
  formatValue,
  onChange,
}) => {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const dragStateRef = useRef<{
    startCoord: number;
    startValue: number;
    trackSpan: number;
  } | null>(null);

  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState('');

  const clampAndStep = useCallback(
    (raw: number) => {
      const clamped = Math.min(max, Math.max(min, raw));
      const inv = 1 / step;
      const snapped = Math.round(clamped * inv) / inv;
      return Number(snapped.toFixed(Math.max(decimals, 2)));
    },
    [min, max, step, decimals],
  );

  const norm = (val: number) => {
    if (max <= min) return 0;
    return Math.min(1, Math.max(0, (val - min) / (max - min)));
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || !trackRef.current) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    const rect = trackRef.current.getBoundingClientRect();

    if (orientation === 'vertical') {
      const ratio = 1 - Math.min(1, Math.max(0, (e.clientY - rect.top) / rect.height));
      const jumped = clampAndStep(min + ratio * (max - min));
      onChange(jumped);
      dragStateRef.current = {
        startCoord: e.clientY,
        startValue: jumped,
        trackSpan: Math.max(rect.height, 40),
      };
    } else {
      const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
      const jumped = clampAndStep(min + ratio * (max - min));
      onChange(jumped);
      dragStateRef.current = {
        startCoord: e.clientX,
        startValue: jumped,
        trackSpan: Math.max(rect.width, 40),
      };
    }
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const st = dragStateRef.current;
    if (!st) return;
    const fineFactor = e.shiftKey ? 0.15 : 1.0;
    const deltaPx =
      orientation === 'vertical' ? st.startCoord - e.clientY : e.clientX - st.startCoord;
    const deltaVal = (deltaPx / st.trackSpan) * (max - min) * fineFactor;
    onChange(clampAndStep(st.startValue + deltaVal));
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (dragStateRef.current) {
      dragStateRef.current = null;
      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId);
      }
    }
  };

  const handleWheel = (e: React.WheelEvent<HTMLDivElement>) => {
    e.preventDefault();
    const dir = e.deltaY < 0 ? 1 : -1;
    const mult = e.shiftKey ? 1 : 2;
    onChange(clampAndStep(value + dir * step * mult));
  };

  const handleDoubleClick = () => {
    onChange(clampAndStep(defaultValue));
  };

  const startEditing = () => {
    setDraft(value.toFixed(decimals));
    setEditing(true);
  };

  const commitDraft = () => {
    const parsed = Number(draft.replace(',', '.').trim());
    if (Number.isFinite(parsed)) {
      onChange(clampAndStep(parsed));
    }
    setEditing(false);
  };

  const displayText = formatValue
    ? formatValue(value)
    : `${value > 0 && bipolarZero === 0 ? '+' : ''}${value.toFixed(decimals)}${unit ? ' ' + unit : ''}`;

  const ratio = norm(value);
  const zeroRatio = bipolarZero !== undefined ? norm(bipolarZero) : null;

  if (orientation === 'vertical') {
    const pct = ratio * 100;
    const fillStyle: React.CSSProperties =
      zeroRatio !== null
        ? {
            bottom: `${Math.min(ratio, zeroRatio) * 100}%`,
            height: `${Math.abs(ratio - zeroRatio) * 100}%`,
          }
        : {
            bottom: '0%',
            height: `${pct}%`,
          };

    return (
      <div className="macro-fader-card">
        <div className="fader-head">
          <span className="fader-title">{label}</span>
          {subtitle && <span className="fader-sub">{subtitle}</span>}
        </div>
        <div className="vertical-track-area">
          <div
            ref={trackRef}
            className="vertical-track"
            onPointerDown={handlePointerDown}
            onPointerMove={handlePointerMove}
            onPointerUp={handlePointerUp}
            onWheel={handleWheel}
            onDoubleClick={handleDoubleClick}
          >
            <div className="vertical-fill" style={fillStyle} />
            {zeroRatio !== null && (
              <div className="vertical-zero-tick" style={{ bottom: `${zeroRatio * 100}%` }} />
            )}
            <div className="vertical-thumb" style={{ top: `${100 - pct}%` }} />
          </div>
        </div>
        <div style={{ display: 'flex', justifyContent: 'center' }}>
          {editing ? (
            <input
              className="value-input"
              autoFocus
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onBlur={commitDraft}
              onKeyDown={(e) => {
                if (e.key === 'Enter') commitDraft();
                if (e.key === 'Escape') setEditing(false);
              }}
            />
          ) : (
            <button
              type="button"
              className="value-readout"
              onClick={startEditing}
            >
              {displayText}
            </button>
          )}
        </div>
      </div>
    );
  }

  const pct = ratio * 100;
  const hFillStyle: React.CSSProperties =
    zeroRatio !== null
      ? {
          left: `${Math.min(ratio, zeroRatio) * 100}%`,
          width: `${Math.abs(ratio - zeroRatio) * 100}%`,
        }
      : {
          left: '0%',
          width: `${pct}%`,
        };

  return (
    <div className="h-slider-row">
      <div className="h-slider-meta">
        <span className="h-slider-label">
          {label}
          {subtitle ? ` · ${subtitle}` : ''}
        </span>
        {editing ? (
          <input
            className="value-input"
            autoFocus
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onBlur={commitDraft}
            onKeyDown={(e) => {
              if (e.key === 'Enter') commitDraft();
              if (e.key === 'Escape') setEditing(false);
            }}
          />
        ) : (
          <button
            type="button"
            className="value-readout"
            onClick={startEditing}
          >
            {displayText}
          </button>
        )}
      </div>
      <div
        ref={trackRef}
        className="h-slider-track"
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onWheel={handleWheel}
        onDoubleClick={handleDoubleClick}
      >
        <div className="h-slider-fill" style={hFillStyle} />
        {zeroRatio !== null && (
          <div className="h-slider-zero" style={{ left: `${zeroRatio * 100}%` }} />
        )}
        <div className="h-slider-thumb" style={{ left: `${pct}%` }} />
      </div>
    </div>
  );
};
