import { StrictMode } from 'react';
import { CSPProvider } from '@base-ui/react/csp-provider';
import { createRoot } from 'react-dom/client';
import App from './App';
import './index.css';
import './project.css';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    {/* CSP окна запрещает inline-стили: Base UI не вставляет свои <style> (script-src/style-src 'self') */}
    <CSPProvider disableStyleElements>
      <App />
    </CSPProvider>
  </StrictMode>,
);
