// Вход в окно: токен из фрагмента адреса сразу стирается и обменивается на сессию: её значение остаётся только в памяти вкладки и уходит в заголовке X-Broker-Session.
// Токен одноразовый, поэтому обмен делается ровно один раз, а не в эффекте React (StrictMode запускает эффекты дважды).
import { api, asApiError, type ApiError } from './api';

export type InitialView = 'status' | 'unlock' | 'approvals';

export interface Boot {
  view: InitialView;
  /** Завершается, когда обмен закончен; ошибка обмена — в значении, а не исключением. */
  ready: Promise<ApiError | null>;
}

let boot: Boot | null = null;

export function parseHash(hash: string): { token: string | null; view: InitialView } {
  const p = new URLSearchParams(hash.replace(/^#/, ''));
  const v = p.get('view');
  return { token: p.get('token'), view: v === 'unlock' || v === 'approvals' ? v : 'status' };
}

export function bootstrapSession(): Boot {
  if (boot) return boot;
  const { token, view } = parseHash(window.location.hash);
  if (window.location.hash) {
    // адрес без токена попадает в историю и в строку браузера
    window.history.replaceState(null, '', window.location.pathname + window.location.search);
  }
  const ready = token
    ? api
        .session(token)
        .then(() => null)
        .catch((e: unknown) => asApiError(e))
    : Promise.resolve(null);
  boot = { view, ready };
  return boot;
}

/** Только для тестов. */
export function resetBootstrapForTests(): void {
  boot = null;
}
