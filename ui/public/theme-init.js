// Тема без мигания: класс .dark ставится синхронно до первой отрисовки.
// stored: 'light' | 'dark' | отсутствует (= системная, как в ThemeToggle.tsx).
// Отдельный файл, а не инлайн-скрипт: CSP script-src 'self' (nginx.conf) инлайн не пропускает.
(function () {
  var stored = null;
  try { stored = localStorage.getItem('theme'); } catch (e) {}
  var prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;
  if (stored === 'dark' || (stored !== 'light' && prefersDark)) {
    document.documentElement.classList.add('dark');
  }
})();
