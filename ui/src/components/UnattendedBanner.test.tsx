import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { api } from '@/lib/api';
import { StatusProvider } from '@/lib/StatusContext';
import { decisionLabel } from '@/lib/texts';
import type { Status } from '@/lib/types';
import { GlobalBanners } from './GlobalBanners';
import { RiskDialog, RISK_KEYS } from './RiskDialog';

const BASE: Status = {
  state: 'unlocked',
  lock_reason: null,
  expires_at: null,
  retention_days: 7,
  memory_only: false,
  restore_pending: false,
  server: 'https://vault.example.test',
  email: 'me@example.test',
  configured: true,
  version: '0.1.0',
  pending_approvals: 0,
  clients: 1,
  agents: [],
  policy: { max_retention_days: 30, choices: [0, 1, 3, 7], invalid: false },
  window: { port: 1 },
  language: 'auto',
  language_effective: 'en',
  approval: { mode: 'ask', until: null },
};

const ON_FOREVER: Status = { ...BASE, approval: { mode: 'allow_all', until: null } };
const ON_TIMED: Status = { ...BASE, approval: { mode: 'allow_all', until: '2026-12-19T10:00:00Z' } };

function page() {
  return render(
    <MemoryRouter>
      <StatusProvider>
        <GlobalBanners />
      </StatusProvider>
    </MemoryRouter>,
  );
}

describe('the unattended mode banner', () => {
  afterEach(() => vi.restoreAllMocks());

  it('is not there while the questions are on', async () => {
    vi.spyOn(api, 'status').mockResolvedValue(BASE);
    vi.spyOn(api, 'approvals').mockResolvedValue([]);
    page();
    await waitFor(() => expect(api.status).toHaveBeenCalled());
    expect(await screen.findByTestId('approval-announcer')).toBeInTheDocument();
    expect(screen.queryByTestId('unattended-banner')).toBeNull();
  });

  it('says what is going on and that it has no end', async () => {
    vi.spyOn(api, 'status').mockResolvedValue(ON_FOREVER);
    vi.spyOn(api, 'approvals').mockResolvedValue([]);
    page();
    const b = await screen.findByTestId('unattended-banner');
    expect(b).toHaveTextContent('Unattended mode is on: agents get secrets without asking you');
    expect(screen.getByTestId('unattended-until')).toHaveTextContent('Until you turn it off.');
    expect(screen.getByRole('button', { name: 'Turn questions back on' })).toBeEnabled();
  });

  it('names the end of a timed mode', async () => {
    vi.spyOn(api, 'status').mockResolvedValue(ON_TIMED);
    vi.spyOn(api, 'approvals').mockResolvedValue([]);
    page();
    await screen.findByTestId('unattended-banner');
    expect(screen.getByTestId('unattended-until')).toHaveTextContent(/^Until .*2026.*\.$/);
  });

  it('one click turns the questions back on, with no code, and the banner goes', async () => {
    const user = userEvent.setup();
    vi.spyOn(api, 'status').mockResolvedValueOnce(ON_FOREVER).mockResolvedValue(BASE);
    vi.spyOn(api, 'approvals').mockResolvedValue([]);
    const save = vi.spyOn(api, 'saveSettings').mockResolvedValue({
      settings: { server: '', email: '', retention_days: 7, ask_on_first_use: true, bind_host: true, idle_lock_minutes: 0, language: 'auto', approval_mode: 'ask' },
      policy: BASE.policy,
      retention_choices: [0, 1, 3, 7],
    });
    page();
    await user.click(await screen.findByRole('button', { name: 'Turn questions back on' }));
    expect(save).toHaveBeenCalledWith({ approval_mode: 'ask' });
    await waitFor(() => expect(screen.queryByTestId('unattended-banner')).toBeNull());
  });
});

describe('the risk dialog of the unattended mode', () => {
  afterEach(() => vi.restoreAllMocks());

  it('has its own texts for the title, the risk, the confirmation and the cancel button', async () => {
    vi.spyOn(api, 'settingsConfirm').mockResolvedValue({ code: '482917', expires_in: 120 });
    const apply = vi.fn().mockResolvedValue(null);
    const user = userEvent.setup();
    render(<RiskDialog kind="approval_mode" onCancel={() => {}} apply={apply} />);
    expect(await screen.findByText('Turn on unattended mode?')).toBeInTheDocument();
    expect(screen.getByText(/prompt injection/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Keep asking me' })).toBeInTheDocument();
    const confirm = screen.getByRole('button', { name: 'Turn on unattended mode' });
    expect(confirm).toBeDisabled();
    await user.type(await screen.findByLabelText('Enter the code'), '482917');
    expect(confirm).toBeEnabled();
    await user.click(confirm);
    expect(apply).toHaveBeenCalledWith('482917');
    expect(Object.keys(RISK_KEYS)).toContain('approval_mode');
  });
});

describe('the log text of an unattended decision', () => {
  it('reads for a person', () => {
    expect(decisionLabel('allowed_auto')).toBe('allowed without asking (unattended mode)');
  });
});
