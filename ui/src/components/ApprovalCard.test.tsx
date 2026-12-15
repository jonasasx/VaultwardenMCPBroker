import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApiError, api } from '@/lib/api';
import type { Approval } from '@/lib/types';
import { ApprovalCard, URGENT_SECONDS } from './ApprovalCard';

const A: Approval = {
  id: 'ap1',
  client: 'claude-code',
  agent: 'claude-code',
  item: 'Tracker PAT',
  fields: ['password'],
  host: 'tracker.example.test',
  action: 'http_request',
  scope: 'http:tracker.example.test',
  method: 'GET',
  path: '/api/v1/issue/{{vw:Tracker PAT:field:issue}}',
  command_preview: null,
  file_path: null,
  template_preview: null,
  always_allowed: true,
  host_mismatch: false,
  record_hosts: ['tracker.example.test'],
  created: '2026-12-12T18:10:03Z',
  expires_at: '2026-12-12T18:15:03Z',
  seconds_left: 297,
  total_seconds: 300,
};

const card = (a: Partial<Approval> = {}, secondsLeft = 297) => render(<ApprovalCard approval={{ ...A, ...a }} secondsLeft={secondsLeft} onAnswered={() => {}} />);

describe('ApprovalCard', () => {
  afterEach(() => vi.restoreAllMocks());

  it('heading from the review, the note and a countdown from 5 minutes', () => {
    card();
    expect(screen.getByTestId('approval-heading')).toHaveTextContent('Claude Code asks to send a request to tracker.example.test with your password "Tracker PAT"');
    expect(screen.getByText('The broker fills in the value itself. The agent never sees it.')).toBeInTheDocument();
    expect(screen.getByTestId('countdown')).toHaveTextContent('4:57 left');
    expect(screen.getByText(/Did you ask the agent to do this\? If not, choose "Deny"/)).toBeInTheDocument();
  });

  it('"What exactly": the request with the method and path as the agent typed it', () => {
    card();
    const what = screen.getByTestId('approval-what');
    expect(within(what).getByRole('group', { name: 'Request' })).toHaveTextContent('GET tracker.example.test/api/v1/issue/{{vw:Tracker PAT:field:issue}}');
  });

  it('the command is a monospace scrolling line (max-h-24) reachable from the keyboard', () => {
    card({ action: 'exec', scope: 'exec', host: '', method: null, path: null, command_preview: 'curl -H "Authorization: Bearer {{vw:Tracker PAT:password}}" https://x', always_allowed: false });
    const box = screen.getByRole('group', { name: 'Command' });
    expect(box).toHaveTextContent('curl -H');
    expect(box.className).toMatch(/max-h-24/);
    expect(box.className).toMatch(/font-mono/);
    expect(box.className).toMatch(/overflow-auto/);
    expect(box).toHaveAttribute('tabindex', '0');
  });

  it('file write: the path and the start of the template', () => {
    card({ action: 'write_file', scope: 'write_file', host: '', method: null, path: null, file_path: 'C:\\work\\.env', template_preview: 'TOKEN={{vw:Tracker PAT:password}}', always_allowed: false });
    expect(screen.getByRole('group', { name: 'File' })).toHaveTextContent('C:\\work\\.env');
    expect(screen.getByRole('group', { name: 'Start of the content' })).toHaveTextContent('TOKEN={{vw:Tracker PAT:password}}');
  });

  it('"Always allow" appears only with always_allowed, as a quiet button below the main pair', () => {
    card();
    const always = screen.getByRole('button', { name: /Always allow/ });
    expect(always).toHaveAttribute('data-slot', 'button');
    expect(always.className).toMatch(/hover:bg-muted/); // the ghost variant
    expect(always).toHaveTextContent('Always allow for tracker.example.test');
    const once = screen.getByRole('button', { name: 'Allow once' });
    expect(once.compareDocumentPosition(always) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Deny' }).className.split(' ')).not.toContain('text-destructive');
  });

  it.each([
    ['command', { action: 'exec', scope: 'exec', always_allowed: false }],
    ['file write', { action: 'write_file', scope: 'write_file', always_allowed: false }],
    ['tool', { action: 'mcp_tool', scope: 'mcp:search', always_allowed: false }],
  ])('for "%s" there is no "Always allow" button', (_n, over) => {
    card(over as Partial<Approval>);
    expect(screen.queryByRole('button', { name: /Always allow/ })).toBeNull();
    expect(screen.getByRole('button', { name: 'Allow once' })).toBeInTheDocument();
  });

  it('unverified agent (agent: null): warning notice and no "Always allow"', () => {
    card({ agent: null });
    expect(screen.getByTestId('trust-note')).toHaveTextContent('The agent called itself "Claude Code", but the broker could not verify this');
    expect(screen.queryByRole('button', { name: /Always allow/ })).toBeNull();
  });

  it('the name and the found agent differ: notice and no "Always allow"', () => {
    card({ client: 'my-script', agent: 'codex' });
    expect(screen.getByTestId('trust-note')).toHaveTextContent('found "Codex" running');
    expect(screen.queryByRole('button', { name: /Always allow/ })).toBeNull();
  });

  it('address differs from the item: notice with the addresses and no "Always allow"', () => {
    card({ host: 'evil.example', scope: 'http:evil.example', host_mismatch: true });
    expect(screen.getByTestId('host-note')).toHaveTextContent('The request address evil.example does not match the item address: tracker.example.test');
    expect(screen.queryByRole('button', { name: /Always allow/ })).toBeNull();
  });

  it('without details there is no "What exactly" block', () => {
    card({ action: 'exec', scope: 'exec', host: '', method: null, path: null, command_preview: null, always_allowed: false });
    expect(screen.queryByTestId('approval-what')).toBeNull();
  });

  it('the last 30 seconds are red', () => {
    const { unmount } = card({}, URGENT_SECONDS + 1);
    expect(screen.getByTestId('countdown').parentElement).not.toHaveAttribute('data-urgent');
    unmount();
    card({}, URGENT_SECONDS);
    expect(screen.getByTestId('countdown').parentElement).toHaveAttribute('data-urgent', 'true');
    expect(screen.getByTestId('countdown').parentElement?.className).toMatch(/text-destructive/);
    expect(screen.getByTestId('countdown')).toHaveTextContent('0:30 left: answer now');
  });

  it.each([
    ['Allow once', 'allow_once'],
    ['Always allow', 'allow_always'],
    ['Deny', 'deny'],
  ])('the "%s" button sends %s once', async (label, decision) => {
    let release: (v: unknown) => void = () => {};
    const spy = vi.spyOn(api, 'decide').mockImplementation(() => new Promise((r) => (release = r)) as never);
    const onAnswered = vi.fn();
    const user = userEvent.setup();
    render(<ApprovalCard approval={A} secondsLeft={50} onAnswered={onAnswered} />);
    const btn = screen.getByRole('button', { name: new RegExp(label) });
    await user.dblClick(btn);
    expect(spy).toHaveBeenCalledTimes(1);
    // an answer that lets an agent in carries the proof slot (empty until the daemon asks for a code); a refusal carries none
    expect(spy).toHaveBeenCalledWith(...(decision === 'deny' ? ['ap1', decision] : ['ap1', decision, undefined]));
    // the buttons are disabled while the request runs
    for (const b of screen.getAllByRole('button')) expect(b).toBeDisabled();
    release({ result: 'ok' });
    await waitFor(() => expect(onAnswered).toHaveBeenCalledTimes(1));
  });

  it('time is up: the buttons are disabled', () => {
    card({}, 0.4);
    expect(screen.getByTestId('countdown')).toHaveTextContent('Time is up. The agent will be refused.');
    expect(screen.getByRole('button', { name: 'Allow once' })).toBeDisabled();
  });

  it('"Request already handled" shows the daemon text and refreshes the list', async () => {
    vi.spyOn(api, 'decide').mockRejectedValue(new ApiError(404, 'not_found', 'The request was already handled or has expired'));
    const onAnswered = vi.fn();
    const user = userEvent.setup();
    render(<ApprovalCard approval={A} secondsLeft={50} onAnswered={onAnswered} />);
    await user.click(screen.getByRole('button', { name: 'Deny' }));
    expect(await screen.findByText('The request was already handled or has expired')).toBeInTheDocument();
    expect(onAnswered).toHaveBeenCalled();
  });

  it('a connection error stays on the card with the "Copy details for support" button, the buttons are enabled again', async () => {
    vi.spyOn(api, 'decide').mockRejectedValue(new ApiError(0, 'network', 'Cannot reach the broker on this computer', null, null, 'POST /approvals/ap1'));
    const user = userEvent.setup();
    render(<ApprovalCard approval={A} secondsLeft={50} onAnswered={() => {}} />);
    await user.click(screen.getByRole('button', { name: 'Allow once' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Cannot reach the broker');
    expect(screen.getByRole('button', { name: 'Copy details for support' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Allow once' })).toBeEnabled();
  });

  it('an error with a clear next step does not ask to copy details', async () => {
    vi.spyOn(api, 'decide').mockRejectedValue(new ApiError(400, 'invalid_field', 'The decision must be allow_once, allow_always or deny', 'decision'));
    const user = userEvent.setup();
    render(<ApprovalCard approval={A} secondsLeft={50} onAnswered={() => {}} />);
    await user.click(screen.getByRole('button', { name: 'Deny' }));
    expect(await screen.findByRole('alert')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Copy details for support' })).toBeNull();
  });
});
