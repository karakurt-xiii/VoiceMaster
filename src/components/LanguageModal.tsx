import React from 'react';
import type { Lang } from '../i18n';
import { LogoMark } from './Icons';

interface LanguageModalProps {
  open: boolean;
  onSelect: (lang: Lang) => void;
}

export const LanguageModal: React.FC<LanguageModalProps> = ({ open, onSelect }) => {
  if (!open) return null;

  return (
    <div className="lang-modal-backdrop">
      <div className="lang-modal-card" role="dialog" aria-modal="true" aria-label="Language">
        <div className="lang-modal-head">
          <LogoMark size={18} />
          <span>VoiceMaster</span>
        </div>
        <div className="lang-modal-prompt">
          Выберите язык интерфейса · Choose interface language
        </div>
        <div className="lang-modal-actions">
          <button
            type="button"
            className="btn lang-choice-btn"
            onClick={() => onSelect('ru')}
          >
            Русский
          </button>
          <button
            type="button"
            className="btn lang-choice-btn"
            onClick={() => onSelect('en')}
          >
            English
          </button>
        </div>
      </div>
    </div>
  );
};
