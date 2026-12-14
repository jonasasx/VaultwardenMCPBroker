// The theme without a flash: the .dark class is set synchronously before the first paint.
// stored: 'light' | 'dark' | absent (= system, as in ThemeToggle.tsx).
// A separate file and not an inline script: the CSP script-src 'self' (nginx.conf) does not allow inline scripts.
(function () {
  var stored = null;
  try { stored = localStorage.getItem('theme'); } catch (e) {}
  var prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;
  if (stored === 'dark' || (stored !== 'light' && prefersDark)) {
    document.documentElement.classList.add('dark');
  }
})();
