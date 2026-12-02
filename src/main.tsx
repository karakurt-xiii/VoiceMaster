import React from 'react';
import ReactDOM from 'react-dom/client';
import App from './App';
import './styles/app.css';

// Disable browser right-click context menu & web-style navigation shortcuts
window.addEventListener('contextmenu', (e) => {
  e.preventDefault();
});

window.addEventListener('keydown', (e) => {
  if (
    e.key === 'F5' ||
    e.key === 'F7' ||
    ((e.ctrlKey || e.metaKey) && ['r', 'R', 'p', 'P', 'f', 'F', 'g', 'G'].includes(e.key))
  ) {
    e.preventDefault();
  }
});

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
