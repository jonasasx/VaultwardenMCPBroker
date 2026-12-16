// Types of the window API responses. The contract: docs/daemon-api.md.

export type LockReason =
  | 'not_unlocked'
  | 'manual'
  | 'expired'
  | 'auth_failed'
  | 'idle'
  | 'tampered'
  | 'server_unreachable'
  | 'restoring';

export interface AgentInfo {
  id: string;
  name: string;
  found: boolean;
}

export type ClientState = 'connected' | 'not_connected' | 'repair' | 'not_installed' | 'manual' | 'unavailable';

/** An agent in the connection list (GET /api/clients, stage R3c). */
export interface ClientView {
  id: string;
  name: string;
  installed: boolean;
  connected: boolean;
  version: string | null;
  /** Why it cannot be connected, in the daemon language. */
  reason: string | null;
  state: ClientState;
  /** The text for a manual connection (for an agent that cannot be connected automatically). */
  manual: { title: string; text: string } | null;
}

export interface WrapServer {
  id: string;
  agent: string;
  agent_name: string;
  name: string;
  label: string;
  command: string;
  wrapped: boolean;
  supported: boolean;
  reason: string | null;
}

export interface ClientAction {
  result: string;
  message: string;
  client: ClientView;
}

export interface Policy {
  max_retention_days: number;
  choices: number[];
  invalid: boolean;
  /** The vault address that the administrator offers in the connection form (empty: not set). */
  default_server?: string;
}

/** The protection state from the settings: `false` means the protection is weakened. */
export interface Protection {
  ask_on_first_use: boolean;
  bind_host: boolean;
}

/** The approval mode: `ask` (a person answers) or `allow_all` (unattended: no questions). `until` is the end of a timed mode. */
export type ApprovalMode = 'ask' | 'allow_all';

export interface ApprovalState {
  mode: ApprovalMode;
  until: string | null;
}

/** How long the unattended mode stays on, as `PUT /api/settings` takes it. */
export type AllowAllFor = '1h' | '24h' | '7d' | 'forever';

export interface Status {
  state: 'unlocked' | 'locked';
  lock_reason: LockReason | null;
  expires_at: string | null;
  retention_days: number | null;
  memory_only: boolean;
  restore_pending: boolean;
  server: string;
  email: string;
  configured: boolean;
  version: string;
  pending_approvals: number;
  clients: number;
  agents: AgentInfo[];
  policy: Policy;
  window: { port: number };
  /** What this daemon build can do: `clients` connects agents (stage R3c), `wrap` wraps other MCP servers. */
  capabilities?: { clients?: boolean; wrap?: boolean; updates?: boolean };
  /** The agent that opened the window of this session; `null` if a person opened it. Not `null`: show the warning. */
  window_opened_by_agent?: string | null;
  /** The settings or decisions files were changed outside the daemon and were reset; the text for the user (in the daemon language). */
  tamper_notice?: string | null;
  protection?: Protection;
  /** The unattended mode: on while `mode` is `allow_all`; the end, if it has one. */
  approval?: ApprovalState;
  /** What the product starts with and the first-run step preselects. */
  approval_default?: ApprovalMode;
  /** The strict mode (docs/user-verification.md): `mode` says how the person is asked, `off` while the strict mode is not on. */
  verification?: Verification;
  /** The setting `language`: `auto` (follow the system) or a locale id. */
  language: string;
  /** The language id the daemon actually uses. */
  language_effective: string;
}

export interface Approval {
  id: string;
  client: string;
  /** The agent the daemon found among the processes; `null` if it was not recognized. */
  agent: string | null;
  item: string;
  fields: string[];
  host?: string;
  action: 'http_request' | 'exec' | 'write_file' | 'mcp_tool' | string;
  scope: string;
  /** http_request: the method. */
  method?: string | null;
  /** http_request: the path as the agent typed it (placeholders not expanded), without the query. */
  path?: string | null;
  /** exec: the command as typed (up to 300 characters); mcp_tool: the tool and the arguments. */
  command_preview?: string | null;
  /** write_file: the file. */
  file_path?: string | null;
  /** write_file: the start of the template (up to 300 characters). */
  template_preview?: string | null;
  /** "Always" can be answered only for an http_request to a host. */
  always_allowed?: boolean;
  /** http_request: the item has addresses and none of them matched the address of the request. */
  host_mismatch?: boolean;
  /** The hosts from the item addresses (up to three). */
  record_hosts?: string[];
  created: string;
  expires_at: string;
  seconds_left: number;
  /** How long the request waits in total (300 s). */
  total_seconds?: number;
}

/** The answer of POST /api/server/check. */
export interface ServerCheck {
  result: string;
  reachable: boolean;
  kind: 'vaultwarden' | 'bitwarden' | 'unknown' | null;
  version: string | null;
  message: string;
}

export type DecisionChoice = 'allow_once' | 'allow_always' | 'deny';

export interface AuditEvent {
  t: string;
  tool: string;
  client?: string;
  agent?: string | null;
  method?: string;
  host?: string;
  path?: string;
  placeholders?: string[];
  /** http_request: the item whose address admitted the call; no value of it was substituted. */
  destination_item?: string;
  decision?: string;
  status?: string;
  http_status?: number;
  error?: string;
  /** The item and the field as the agent wrote them (on refusals: the item was not found, the vault was locked, ...). */
  ref?: string;
  /** A refused call: the stable code of the reason (`item_not_found`, `field_not_found`, `field_empty`, `item_ambiguous`, `host_not_allowed`, `vault_locked`, ...). */
  code?: string;
  /** A refused call: the advice the agent got, in English. The window words the reason from `code`, `ref` and `options`. */
  hint?: string;
  /** A refused call: the names that go with the code (the closest items, the items that share a name, the fields of the item, the addresses it allows). */
  options?: string[];
  /** `find_items`: the query as the agent wrote it. */
  query?: string;
  action?: string;
  note?: string;
  ms?: number;
}

export interface Settings {
  server: string;
  email: string;
  retention_days: number;
  ask_on_first_use: boolean;
  bind_host: boolean;
  idle_lock_minutes: number;
  /** The interface language: `auto` (follow the system) or a locale id. */
  language: string;
  /** How the broker updates: `auto` by itself, `notify` only tells, `off` does not check. */
  update_policy?: UpdatePolicy;
  /** `ask` (default) or `allow_all` (unattended). */
  approval_mode?: ApprovalMode;
  /** The end of a timed unattended mode (RFC 3339), `null` for none. Read only: the end is set by `allow_all_for`. */
  allow_all_until?: string | null;
  /** Confirmation by the operating system: `off` (default, the trusted same-user model) or `ask` (the strict mode). */
  user_verification?: UserVerification;
}

/**
 * The service fields of `PUT /api/settings` (docs/daemon-api.md): the answer to a verification of the person and the confirmation of a
 * server change.
 */
export interface SettingsConfirm {
  /** With `approval_mode: 'allow_all'`: how long it stays on. */
  allow_all_for?: AllowAllFor;
  /** The code that the dialog on the screen of the computer showed (only when the system has nothing to ask with). */
  verify?: VerifyProof;
  confirm_server_change?: boolean;
}

/** How the person is asked before the protection is weakened: the operating system, a dialog with a code, not at all, or the administrator turned it off. */
export type VerifyMode = 'system' | 'challenge' | 'unavailable' | 'off';

/** The setting `user_verification`: `off` is the default, `ask` turns the strict mode on. */
export type UserVerification = 'off' | 'ask';

/** The state of the strict mode as the status and the settings report it. */
export interface Verification {
  /** `off` unless the strict mode is on; then how the person is asked. */
  mode: VerifyMode;
  strict: boolean;
  setting: UserVerification;
  /** The administrator requires the strict mode: it cannot be turned off. */
  pinned: boolean;
}

/** The challenge of a refused verification (`error.verify` of the answer) and its answer. */
export interface VerifyChallenge {
  id: string;
  mode: 'challenge';
  /** Tries left after a wrong code. */
  left?: number;
}
export interface VerifyProof {
  id: string;
  code: string;
}

export interface SettingsResponse {
  settings: Settings;
  verification?: Verification;
  approval?: ApprovalState;
  policy: Policy;
  retention_choices: number[];
}

export interface StoredDecision {
  id: string;
  client: string;
  item: string;
  scope: string;
  decision: string;
  created: string;
}

export type UnlockResponse =
  | { result: 'unlocked'; warning: string | null; status: Status }
  | { result: 'twofactor_required'; providers: string[]; attempt: number; retry: boolean; message: string };

export type TwoFactorProvider = 'authenticator' | 'email';

export type UpdatePolicy = 'auto' | 'notify' | 'off';

export type UpdateState = 'unchecked' | 'up_to_date' | 'available' | 'applying' | 'error';

/** The result of the last update: `applied` is done, `rolled_back` failed and the previous version was restored. */
export interface UpdateResult {
  at: string;
  from: string;
  to: string;
  outcome: 'applied' | 'rolled_back' | 'failed';
  detail: string;
}

/** A check or an install that the window started: the request answers at once, the progress is read from `GET /api/update`. */
export interface UpdateJob {
  id: number;
  kind: 'check' | 'apply';
  phase: 'running' | 'done' | 'failed';
  started_at: string;
  finished_at: string | null;
  error: { code: string; message: string } | null;
}

/** The answer of GET /api/update (docs/daemon-api.md). */
export interface UpdateInfo {
  enabled: boolean;
  current: string;
  policy: UpdatePolicy;
  state: UpdateState;
  latest: string | null;
  /** The version is mandatory: the old one is no longer supported. */
  forced: boolean;
  notes: string | null;
  checked_at: string | null;
  error: string | null;
  /** Why it cannot be updated now: there are unanswered agent requests or the consent to lock the vault is needed. */
  blocked: null | 'approvals_pending' | 'consent_required';
  blocked_text: string | null;
  last_apply: UpdateResult | null;
  can_rollback: boolean;
  /** The check or install that is running now, or the last one that ended. */
  job: UpdateJob | null;
}
