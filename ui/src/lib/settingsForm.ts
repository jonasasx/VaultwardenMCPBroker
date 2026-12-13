// Проверка полей «Хранилище» до отправки: адрес и почта. Тексты согласованы с ответами демона.

/** Адрес без схемы дополняется `https://` (человек пишет `vault.example.com`). Пробелы по краям и лишний `/` убираются. */
export function normalizeServer(v: string): string {
  const t = v.trim().replace(/\/+$/, '');
  if (!t) return '';
  return /^[a-z][a-z0-9+.-]*:\/\//i.test(t) ? t : `https://${t}`;
}

export function validateServer(v: string): string | null {
  if (!v) return 'Введите адрес хранилища';
  let u: URL;
  try {
    u = new URL(v);
  } catch {
    return 'Адрес сервера записан неверно';
  }
  const local = u.hostname === 'localhost' || u.hostname === '127.0.0.1' || u.hostname === '[::1]';
  if (u.protocol === 'http:' && !local) return 'Адрес сервера должен начинаться с https://';
  if (u.protocol !== 'https:' && u.protocol !== 'http:') return 'Адрес сервера записан неверно';
  if (!u.hostname) return 'Адрес сервера записан неверно';
  return null;
}

export function validateEmail(v: string): string | null {
  const t = v.trim();
  if (!t) return 'Введите почту';
  return /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(t) ? null : 'Почта записана неверно';
}
