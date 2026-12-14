// A signal about a new agent request when the window is not in view (U-08): a sound, a browser notification and a dot on the tab icon.
// The native Windows notification is shown by the daemon itself when the window is closed; this covers the case when the tab is open
// but the person is in another window. The preferences are kept in localStorage (they are not a secret): two checkboxes on the Settings page.

import { t } from '@/i18n/runtime';

const KEY = 'sb-signals';

export interface SignalPrefs {
  /** A browser notification (needs a permission). */
  notification: boolean;
  /** A short sound. */
  sound: boolean;
}

export function loadPrefs(): SignalPrefs {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) {
      const p = JSON.parse(raw) as Partial<SignalPrefs>;
      return { notification: p.notification === true, sound: p.sound !== false };
    }
  } catch {
    /* storage is unavailable: the defaults */
  }
  return { notification: false, sound: true };
}

export function savePrefs(p: SignalPrefs): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(p));
  } catch {
    /* not critical */
  }
}

export function notificationState(): NotificationPermission | 'unsupported' {
  return typeof Notification === 'undefined' ? 'unsupported' : Notification.permission;
}

/** Asks for the permission to notify; call it from a click handler. */
export async function askNotificationPermission(): Promise<NotificationPermission | 'unsupported'> {
  if (typeof Notification === 'undefined') return 'unsupported';
  try {
    return await Notification.requestPermission();
  } catch {
    return Notification.permission;
  }
}

let audio: AudioContext | null = null;

/** Two short tones. The browser may refuse to play until the person has clicked on the page: then there is no sound, and that is fine. */
export function beep(): void {
  try {
    const Ctx = window.AudioContext ?? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!Ctx) return;
    audio ??= new Ctx();
    const ctx = audio;
    void ctx.resume();
    const t0 = ctx.currentTime;
    [660, 880].forEach((freq, i) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.frequency.value = freq;
      gain.gain.setValueAtTime(0.0001, t0 + i * 0.18);
      gain.gain.exponentialRampToValueAtTime(0.18, t0 + i * 0.18 + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.0001, t0 + i * 0.18 + 0.16);
      osc.connect(gain).connect(ctx.destination);
      osc.start(t0 + i * 0.18);
      osc.stop(t0 + i * 0.18 + 0.17);
    });
  } catch {
    /* no sound */
  }
}

const ICON =
  '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#1aa3ad"/><rect x="9" y="14" width="14" height="10" rx="2" fill="#06232a"/><path d="M12 14v-3a4 4 0 0 1 8 0v3" fill="none" stroke="#06232a" stroke-width="2.4"/>';

/** A red dot on the tab icon while there are unanswered requests. */
export function setFaviconDot(on: boolean): void {
  const link = document.querySelector<HTMLLinkElement>('link[rel="icon"]');
  if (!link) return;
  if (!link.dataset.plain) link.dataset.plain = link.getAttribute('href') ?? '/favicon.svg';
  link.href = on ? `data:image/svg+xml,${encodeURIComponent(`${ICON}<circle cx="25" cy="7" r="6.5" fill="#e5484d" stroke="#fff" stroke-width="2"/></svg>`)}` : link.dataset.plain;
}

/** A new request: a sound and, if the tab is hidden and it is allowed, a notification. */
export function signalNewApproval(text: string, onClick?: () => void): void {
  const p = loadPrefs();
  if (p.sound) beep();
  if (p.notification && document.hidden && typeof Notification !== 'undefined' && Notification.permission === 'granted') {
    try {
      const n = new Notification(t('shell.notify.title'), { body: text, tag: 'sb-approval', requireInteraction: true });
      n.onclick = () => {
        window.focus();
        onClick?.();
        n.close();
      };
    } catch {
      /* the notification was not shown */
    }
  }
}
