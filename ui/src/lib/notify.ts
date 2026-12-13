// Сигнал о новом запросе агента, когда окно не на виду (U-08): звук, уведомление браузера и точка на значке вкладки.
// Нативное уведомление Windows показывает сам демон, когда окно закрыто; здесь — случай, когда вкладка открыта,
// но человек в другом окне. Настройки хранятся в localStorage (это не секрет): две галочки на странице «Настройки».

const KEY = 'sb-signals';

export interface SignalPrefs {
  /** Уведомление браузера (нужно разрешение). */
  notification: boolean;
  /** Короткий звук. */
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
    /* хранилище недоступно: значения по умолчанию */
  }
  return { notification: false, sound: true };
}

export function savePrefs(p: SignalPrefs): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(p));
  } catch {
    /* не страшно */
  }
}

export function notificationState(): NotificationPermission | 'unsupported' {
  return typeof Notification === 'undefined' ? 'unsupported' : Notification.permission;
}

/** Просит разрешение на уведомления; вызывать из обработчика нажатия. */
export async function askNotificationPermission(): Promise<NotificationPermission | 'unsupported'> {
  if (typeof Notification === 'undefined') return 'unsupported';
  try {
    return await Notification.requestPermission();
  } catch {
    return Notification.permission;
  }
}

let audio: AudioContext | null = null;

/** Два коротких тона. Браузер может не дать играть, пока человек не нажал на странице: тогда звука нет, это нормально. */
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
    /* без звука */
  }
}

const ICON =
  '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#1aa3ad"/><rect x="9" y="14" width="14" height="10" rx="2" fill="#06232a"/><path d="M12 14v-3a4 4 0 0 1 8 0v3" fill="none" stroke="#06232a" stroke-width="2.4"/>';

/** Красная точка на значке вкладки, пока есть запросы без ответа. */
export function setFaviconDot(on: boolean): void {
  const link = document.querySelector<HTMLLinkElement>('link[rel="icon"]');
  if (!link) return;
  if (!link.dataset.plain) link.dataset.plain = link.getAttribute('href') ?? '/favicon.svg';
  link.href = on ? `data:image/svg+xml,${encodeURIComponent(`${ICON}<circle cx="25" cy="7" r="6.5" fill="#e5484d" stroke="#fff" stroke-width="2"/></svg>`)}` : link.dataset.plain;
}

/** Новый запрос: звук и (если вкладка не на виду и разрешено) уведомление. */
export function signalNewApproval(text: string, onClick?: () => void): void {
  const p = loadPrefs();
  if (p.sound) beep();
  if (p.notification && document.hidden && typeof Notification !== 'undefined' && Notification.permission === 'granted') {
    try {
      const n = new Notification('Агент ждёт вашего ответа', { body: text, tag: 'sb-approval', requireInteraction: true });
      n.onclick = () => {
        window.focus();
        onClick?.();
        n.close();
      };
    } catch {
      /* уведомление не показалось */
    }
  }
}
