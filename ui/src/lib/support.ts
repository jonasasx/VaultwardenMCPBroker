// Details for support (U-34): what to copy when the window shows an error without a clear next step.
// The text holds no passwords, codes, request bodies or item values: only the version, the time, the code and the request.
// It is a diagnostic block that a person pastes to support, so its field labels are English in every language.
import type { ApiError } from './api';

/** The user cannot fix this error alone: we show the "Copy details for support" button. */
export function needsSupport(e: Pick<ApiError, 'code' | 'status'>): boolean {
  return e.code === 'internal' || e.status === 0 || e.status >= 500;
}

export function supportDetails(e: Pick<ApiError, 'code' | 'status' | 'message' | 'request'>, version?: string): string {
  return [
    `Vaultwarden MCP Broker${version ? ` ${version}` : ''}`,
    `Time: ${new Date().toISOString()}`,
    `Code: ${e.code}`,
    `HTTP: ${e.status || 'no response'}`,
    e.request ? `Request: ${e.request}` : null,
    `Message: ${e.message}`,
  ]
    .filter(Boolean)
    .join('\n');
}
