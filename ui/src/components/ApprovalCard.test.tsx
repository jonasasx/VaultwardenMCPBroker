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

  it('заголовок по ревью, пояснение и отсчёт от 5 минут', () => {
    card();
    expect(screen.getByTestId('approval-heading')).toHaveTextContent('Claude Code просит отправить запрос на tracker.example.test с вашим паролем «Tracker PAT»');
    expect(screen.getByText('Брокер подставит значение сам, агент его не увидит.')).toBeInTheDocument();
    expect(screen.getByTestId('countdown')).toHaveTextContent('Осталось 4:57');
    expect(screen.getByText(/Вы просили агента это сделать\? Если нет, нажмите «Запретить»/)).toBeInTheDocument();
  });

  it('«Что именно»: запрос с методом и путём как набрал агент', () => {
    card();
    const what = screen.getByTestId('approval-what');
    expect(within(what).getByRole('group', { name: 'Запрос' })).toHaveTextContent('GET tracker.example.test/api/v1/issue/{{vw:Tracker PAT:field:issue}}');
  });

  it('команда — моноширинной строкой с прокруткой (max-h-24), которую можно достать с клавиатуры', () => {
    card({ action: 'exec', scope: 'exec', host: '', method: null, path: null, command_preview: 'curl -H "Authorization: Bearer {{vw:Tracker PAT:password}}" https://x', always_allowed: false });
    const box = screen.getByRole('group', { name: 'Команда' });
    expect(box).toHaveTextContent('curl -H');
    expect(box.className).toMatch(/max-h-24/);
    expect(box.className).toMatch(/font-mono/);
    expect(box.className).toMatch(/overflow-auto/);
    expect(box).toHaveAttribute('tabindex', '0');
  });

  it('запись файла: путь и начало шаблона', () => {
    card({ action: 'write_file', scope: 'write_file', host: '', method: null, path: null, file_path: 'C:\\work\\.env', template_preview: 'TOKEN={{vw:Tracker PAT:password}}', always_allowed: false });
    expect(screen.getByRole('group', { name: 'Файл' })).toHaveTextContent('C:\\work\\.env');
    expect(screen.getByRole('group', { name: 'Начало содержимого' })).toHaveTextContent('TOKEN={{vw:Tracker PAT:password}}');
  });

  it('«Разрешать всегда» — только при always_allowed, тихой кнопкой ниже основной пары', () => {
    card();
    const always = screen.getByRole('button', { name: /Разрешать всегда/ });
    expect(always).toHaveAttribute('data-slot', 'button');
    expect(always.className).toMatch(/hover:bg-muted/); // вариант ghost
    expect(always).toHaveTextContent('Разрешать всегда для tracker.example.test');
    const once = screen.getByRole('button', { name: 'Разрешить один раз' });
    expect(once.compareDocumentPosition(always) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Запретить' }).className.split(' ')).not.toContain('text-destructive');
  });

  it.each([
    ['команда', { action: 'exec', scope: 'exec', always_allowed: false }],
    ['запись файла', { action: 'write_file', scope: 'write_file', always_allowed: false }],
    ['инструмент', { action: 'mcp_tool', scope: 'mcp:search', always_allowed: false }],
  ])('для «%s» кнопки «Разрешать всегда» нет', (_n, over) => {
    card(over as Partial<Approval>);
    expect(screen.queryByRole('button', { name: /Разрешать всегда/ })).toBeNull();
    expect(screen.getByRole('button', { name: 'Разрешить один раз' })).toBeInTheDocument();
  });

  it('агент не подтверждён (agent: null): жёлтая плашка и без «Всегда»', () => {
    card({ agent: null });
    expect(screen.getByTestId('trust-note')).toHaveTextContent('Агент назвался «Claude Code», но брокер не смог это проверить');
    expect(screen.queryByRole('button', { name: /Разрешать всегда/ })).toBeNull();
  });

  it('имя и найденный агент расходятся: плашка и без «Всегда»', () => {
    card({ client: 'my-script', agent: 'codex' });
    expect(screen.getByTestId('trust-note')).toHaveTextContent('нашёл запущенным «Codex»');
    expect(screen.queryByRole('button', { name: /Разрешать всегда/ })).toBeNull();
  });

  it('адрес не совпал с записью: плашка с адресами и без «Всегда»', () => {
    card({ host: 'evil.example', scope: 'http:evil.example', host_mismatch: true });
    expect(screen.getByTestId('host-note')).toHaveTextContent('evil.example не совпадает с адресом записи: tracker.example.test');
    expect(screen.queryByRole('button', { name: /Разрешать всегда/ })).toBeNull();
  });

  it('без «Что именно» блока нет', () => {
    card({ action: 'exec', scope: 'exec', host: '', method: null, path: null, command_preview: null, always_allowed: false });
    expect(screen.queryByTestId('approval-what')).toBeNull();
  });

  it('последние 30 секунд — красным', () => {
    const { unmount } = card({}, URGENT_SECONDS + 1);
    expect(screen.getByTestId('countdown').parentElement).not.toHaveAttribute('data-urgent');
    unmount();
    card({}, URGENT_SECONDS);
    expect(screen.getByTestId('countdown').parentElement).toHaveAttribute('data-urgent', 'true');
    expect(screen.getByTestId('countdown').parentElement?.className).toMatch(/text-destructive/);
    expect(screen.getByTestId('countdown')).toHaveTextContent('Осталось 0:30: ответьте сейчас');
  });

  it.each([
    ['Разрешить один раз', 'allow_once'],
    ['Разрешать всегда', 'allow_always'],
    ['Запретить', 'deny'],
  ])('кнопка «%s» отправляет %s один раз', async (label, decision) => {
    let release: (v: unknown) => void = () => {};
    const spy = vi.spyOn(api, 'decide').mockImplementation(() => new Promise((r) => (release = r)) as never);
    const onAnswered = vi.fn();
    const user = userEvent.setup();
    render(<ApprovalCard approval={A} secondsLeft={50} onAnswered={onAnswered} />);
    const btn = screen.getByRole('button', { name: new RegExp(label) });
    await user.dblClick(btn);
    expect(spy).toHaveBeenCalledTimes(1);
    expect(spy).toHaveBeenCalledWith('ap1', decision);
    // на время запроса кнопки заблокированы
    for (const b of screen.getAllByRole('button')) expect(b).toBeDisabled();
    release({ result: 'ok' });
    await waitFor(() => expect(onAnswered).toHaveBeenCalledTimes(1));
  });

  it('время вышло: кнопки недоступны', () => {
    card({}, 0.4);
    expect(screen.getByTestId('countdown')).toHaveTextContent('Время вышло, агент получит отказ');
    expect(screen.getByRole('button', { name: 'Разрешить один раз' })).toBeDisabled();
  });

  it('«Запрос уже обработан» показывается текстом демона и обновляет список', async () => {
    vi.spyOn(api, 'decide').mockRejectedValue(new ApiError(404, 'not_found', 'Запрос уже обработан или истёк'));
    const onAnswered = vi.fn();
    const user = userEvent.setup();
    render(<ApprovalCard approval={A} secondsLeft={50} onAnswered={onAnswered} />);
    await user.click(screen.getByRole('button', { name: 'Запретить' }));
    expect(await screen.findByText('Запрос уже обработан или истёк')).toBeInTheDocument();
    expect(onAnswered).toHaveBeenCalled();
  });

  it('ошибка связи остаётся на карточке с кнопкой «Скопировать сведения для поддержки», кнопки снова доступны', async () => {
    vi.spyOn(api, 'decide').mockRejectedValue(new ApiError(0, 'network', 'Нет связи с брокером на этом компьютере', null, null, 'POST /approvals/ap1'));
    const user = userEvent.setup();
    render(<ApprovalCard approval={A} secondsLeft={50} onAnswered={() => {}} />);
    await user.click(screen.getByRole('button', { name: 'Разрешить один раз' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Нет связи с брокером');
    expect(screen.getByRole('button', { name: 'Скопировать сведения для поддержки' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Разрешить один раз' })).toBeEnabled();
  });

  it('ошибка с понятным следующим шагом не просит копировать сведения', async () => {
    vi.spyOn(api, 'decide').mockRejectedValue(new ApiError(400, 'invalid_field', 'Решение: allow_once, allow_always или deny', 'decision'));
    const user = userEvent.setup();
    render(<ApprovalCard approval={A} secondsLeft={50} onAnswered={() => {}} />);
    await user.click(screen.getByRole('button', { name: 'Запретить' }));
    expect(await screen.findByRole('alert')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Скопировать сведения для поддержки' })).toBeNull();
  });
});
