// Сведения для поддержки (U-34): что скопировать, когда окно показывает ошибку без понятного следующего шага.
// В текст не попадают пароли, коды, тела запросов и значения записей: только версия, время, код и запрос.
import type { ApiError } from './api';

/** Ошибке нечем помочь пользователю самому: показываем кнопку «Скопировать сведения для поддержки». */
export function needsSupport(e: Pick<ApiError, 'code' | 'status'>): boolean {
  return e.code === 'internal' || e.status === 0 || e.status >= 500;
}

export function supportDetails(e: Pick<ApiError, 'code' | 'status' | 'message' | 'request'>, version?: string): string {
  return [
    `Vaultwarden MCP Broker${version ? ` ${version}` : ''}`,
    `Время: ${new Date().toISOString()}`,
    `Код: ${e.code}`,
    `HTTP: ${e.status || 'нет ответа'}`,
    e.request ? `Запрос: ${e.request}` : null,
    `Сообщение: ${e.message}`,
  ]
    .filter(Boolean)
    .join('\n');
}
