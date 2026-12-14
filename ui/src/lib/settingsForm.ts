// Checks of the "Vault" fields before they are sent: the address and the email. The texts agree with the daemon answers.
import { t } from '@/i18n/runtime';

/** An address without a scheme gets `https://` (a person writes `vault.example.com`). Spaces at the ends and a trailing `/` are removed. */
export function normalizeServer(v: string): string {
  const trimmed = v.trim().replace(/\/+$/, '');
  if (!trimmed) return '';
  return /^[a-z][a-z0-9+.-]*:\/\//i.test(trimmed) ? trimmed : `https://${trimmed}`;
}

export function validateServer(v: string): string | null {
  if (!v) return t('errors.form.serverRequired');
  let u: URL;
  try {
    u = new URL(v);
  } catch {
    return t('errors.form.serverInvalid');
  }
  const local = u.hostname === 'localhost' || u.hostname === '127.0.0.1' || u.hostname === '[::1]';
  if (u.protocol === 'http:' && !local) return t('errors.form.serverHttps');
  if (u.protocol !== 'https:' && u.protocol !== 'http:') return t('errors.form.serverInvalid');
  if (!u.hostname) return t('errors.form.serverInvalid');
  return null;
}

export function validateEmail(v: string): string | null {
  const trimmed = v.trim();
  if (!trimmed) return t('errors.form.emailRequired');
  return /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(trimmed) ? null : t('errors.form.emailInvalid');
}
