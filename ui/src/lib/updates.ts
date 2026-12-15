// Texts and rules of the "Updates" section: pure functions, no requests.
import { t } from '@/i18n/runtime';
import { formatDateTime } from './format';
import type { UpdateInfo, UpdatePolicy, UpdateResult } from './types';

/** The ways to update, in the language of the window at the moment of the call. */
export function policyOptions(): { value: UpdatePolicy; label: string }[] {
  return [
    { value: 'notify', label: t('updates.policy.notify') },
    { value: 'auto', label: t('updates.policy.auto') },
    { value: 'off', label: t('updates.policy.off') },
  ];
}

export function policyHelp(policy: UpdatePolicy): string {
  switch (policy) {
    case 'auto':
      return t('updates.policy.autoHelp');
    case 'notify':
      return t('updates.policy.notifyHelp');
    case 'off':
      return t('updates.policy.offHelp');
  }
}

/** A check or an install that the window started is still running (the daemon answers the request at once and works on). */
export function jobRunning(u: UpdateInfo | null | undefined, kind?: 'check' | 'apply'): boolean {
  return Boolean(u?.job && u.job.phase === 'running' && (!kind || u.job.kind === kind));
}

/** How often the window asks the daemon while a job runs, in milliseconds. */
export const JOB_POLL_MS = 1000;

/** The state line under the section heading. */
export function statusLine(u: UpdateInfo): string {
  if (jobRunning(u, 'check')) return t('updates.checking');
  if (jobRunning(u, 'apply')) return t('updates.downloading', { version: u.latest ?? '' });
  const date = u.checked_at ? formatDateTime(u.checked_at) : null;
  const version = u.latest ?? '';
  switch (u.state) {
    case 'unchecked':
      return t('updates.status.unchecked');
    case 'up_to_date':
      return date ? t('updates.status.upToDateChecked', { date }) : t('updates.status.upToDate');
    case 'available':
      if (u.forced) return t('updates.status.availableForced', { version });
      return date ? t('updates.status.availableChecked', { version, date }) : t('updates.status.available', { version });
    case 'applying':
      return t('updates.status.applying', { version });
    case 'error':
      return date ? t('updates.status.errorChecked', { date }) : t('updates.status.error');
  }
}

/** The result of the last update in one sentence. The `detail` comes from the daemon in its language and is shown as is. */
export function resultLine(r: UpdateResult): string {
  const date = formatDateTime(r.at);
  const detail = r.detail ? ` ${r.detail}` : '';
  if (r.outcome === 'applied') return t('updates.result.applied', { date, from: r.from, to: r.to });
  if (r.outcome === 'rolled_back') return `${t('updates.result.rolledBack', { date, from: r.from, to: r.to })}${detail}`;
  return `${t('updates.result.failed', { date, to: r.to })}${detail}`;
}

/** Whether the "Update now" button can be offered. */
export function canApply(u: UpdateInfo): boolean {
  return u.state === 'available' && u.blocked !== 'approvals_pending';
}

/** Whether the home page needs the banner: a version exists and the broker will not install it by itself. */
export function needsBanner(u: UpdateInfo | null): boolean {
  return Boolean(u && u.enabled && u.state === 'available' && (u.policy === 'notify' || u.forced));
}
