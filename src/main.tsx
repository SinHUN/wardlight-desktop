import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import './styles.css';
import { initializeLocalization } from './i18n';

initializeLocalization();
createRoot(document.getElementById('root')!).render(<StrictMode><App /></StrictMode>);
