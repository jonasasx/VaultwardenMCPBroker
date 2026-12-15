import { StrictMode } from 'react';
import { CSPProvider } from '@base-ui/react/csp-provider';
import { createRoot } from 'react-dom/client';
import { initLocale, t } from '@/i18n/runtime';
import App from './App';
import './index.css';
import './project.css';

async function start() {
  // The language is chosen before the first render, so a non-English choice does not flash in English first.
  await initLocale();
  document.title = t('shell.pageTitle');
  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      {/* The CSP of the window forbids inline styles: Base UI does not insert its own <style> elements (script-src/style-src 'self') */}
      <CSPProvider disableStyleElements>
        <App />
      </CSPProvider>
    </StrictMode>,
  );
}

void start();
