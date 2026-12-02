import React, { useEffect, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { STRINGS, type Lang } from '../i18n';
import {
  CloseIcon,
  LogoMark,
  MaximizeIcon,
  MinimizeIcon,
  RestoreIcon,
} from './Icons';

interface TitleBarProps {
  lang: Lang;
}

export const TitleBar: React.FC<TitleBarProps> = ({ lang }) => {
  const [maximized, setMaximized] = useState(false);
  const t = STRINGS[lang];

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    const syncMax = async () => {
      try {
        const win = getCurrentWindow();
        setMaximized(await win.isMaximized());
        unlisten = await win.onResized(async () => {
          setMaximized(await win.isMaximized());
        });
      } catch {
        // Standalone browser fallback
      }
    };
    void syncMax();
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const handleMinimize = async () => {
    try {
      await getCurrentWindow().minimize();
    } catch {
      // Ignore outside Tauri
    }
  };

  const handleToggleMaximize = async () => {
    try {
      const win = getCurrentWindow();
      await win.toggleMaximize();
      setMaximized(await win.isMaximized());
    } catch {
      // Ignore outside Tauri
    }
  };

  const handleClose = async () => {
    try {
      await getCurrentWindow().close();
    } catch {
      // Ignore outside Tauri
    }
  };

  return (
    <div className="window-titlebar">
      <div className="titlebar-left" data-tauri-drag-region>
        <span className="titlebar-brand-inner">
          <LogoMark size={16} />
          <span className="titlebar-name">VoiceMaster</span>
          <span className="titlebar-tag">{t.appTag}</span>
        </span>
      </div>

      <div className="titlebar-drag-spacer" data-tauri-drag-region />

      <div className="titlebar-actions">
        <button
          type="button"
          className="win-btn"
          aria-label={t.minimize}
          data-tip={t.minimize}
          onClick={() => void handleMinimize()}
        >
          <MinimizeIcon />
        </button>
        <button
          type="button"
          className="win-btn"
          aria-label={maximized ? t.restore : t.maximize}
          data-tip={maximized ? t.restore : t.maximize}
          onClick={() => void handleToggleMaximize()}
        >
          {maximized ? <RestoreIcon /> : <MaximizeIcon />}
        </button>
        <button
          type="button"
          className="win-btn win-btn-close"
          aria-label={t.close}
          data-tip={t.close}
          onClick={() => void handleClose()}
        >
          <CloseIcon />
        </button>
      </div>
    </div>
  );
};
