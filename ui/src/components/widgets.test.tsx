import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApiError, api } from '@/lib/api';
import { filterRows, presetRange, toCsv, type Row } from '@/pages/JournalPage';
import { describeEvent } from '@/lib/format';
import { lockedRefusals } from '@/lib/locked';
import { loadPrefs, savePrefs } from '@/lib/notify';
import { needsSupport, supportDetails } from '@/lib/support';
import { RadioGroup } from './RadioGroup';
import { requestsWord } from './GlobalBanners';
import { RiskDialog, spacedCode } from './RiskDialog';

function Radios() {
  const [v, setV] = useState<'authenticator' | 'email'>('authenticator');
  return (
    <RadioGroup
      ariaLabel="Способ подтверждения"
      value={v}
      onChange={setV}
      options={[
        { value: 'authenticator', label: 'Приложение-аутентификатор' },
        { value: 'email', label: 'Код по почте' },
      ]}
    />
  );
}

describe('RadioGroup', () => {
  it('у каждого radio есть aria-checked, Tab берёт только выбранный, стрелки переключают', async () => {
    const user = userEvent.setup();
    render(<Radios />);
    const [a, b] = screen.getAllByRole('radio');
    expect(a).toHaveAttribute('aria-checked', 'true');
    expect(b).toHaveAttribute('aria-checked', 'false');
    expect(a).toHaveAttribute('tabindex', '0');
    expect(b).toHaveAttribute('tabindex', '-1');
    a?.focus();
    await user.keyboard('{ArrowRight}');
    expect(b).toHaveFocus();
    expect(b).toHaveAttribute('aria-checked', 'true');
    expect(a).toHaveAttribute('aria-checked', 'false');
    await user.keyboard('{ArrowRight}');
    expect(a).toHaveFocus();
    await user.keyboard('{ArrowUp}');
    expect(b).toHaveFocus();
  });
});

describe('RiskDialog', () => {
  afterEach(() => vi.restoreAllMocks());

  it('показывает код из демона, без правильного ввода кнопка недоступна, затем отправляет код', async () => {
    vi.spyOn(api, 'settingsConfirm').mockResolvedValue({ code: '482917', expires_in: 120 });
    const apply = vi.fn().mockResolvedValue(null);
    const user = userEvent.setup();
    render(<RiskDialog kind="bind_host" onCancel={() => {}} apply={apply} />);
    expect(await screen.findByTestId('risk-code')).toHaveTextContent('482 917');
    const confirm = screen.getByRole('button', { name: 'Всё равно отключить' });
    expect(confirm).toBeDisabled();
    await user.type(screen.getByLabelText('Введите код'), '482 916');
    expect(confirm).toBeDisabled();
    await user.clear(screen.getByLabelText('Введите код'));
    await user.type(screen.getByLabelText('Введите код'), '482 917');
    expect(confirm).toBeEnabled();
    await user.click(confirm);
    await waitFor(() => expect(apply).toHaveBeenCalledWith('482917'));
  });

  it('демон отказал в коде (окно открыл агент): текст демона, подтвердить нельзя', async () => {
    vi.spyOn(api, 'settingsConfirm').mockRejectedValue(new ApiError(403, 'session_opened_by_agent', 'Это окно открыл агент, а не вы'));
    render(<RiskDialog kind="ask_on_first_use" onCancel={() => {}} apply={vi.fn()} />);
    expect(await screen.findByText('Это окно открыл агент, а не вы')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Всё равно отключить' })).toBeDisabled();
  });

  it('неверный или просроченный код: запрашивается новый и сообщается об этом', async () => {
    const spy = vi.spyOn(api, 'settingsConfirm').mockResolvedValueOnce({ code: '111111', expires_in: 120 }).mockResolvedValueOnce({ code: '222222', expires_in: 120 });
    const apply = vi.fn().mockResolvedValue(new ApiError(403, 'invalid_confirm_code', 'Код подтверждения неверный или истёк. Запросите новый'));
    const user = userEvent.setup();
    render(<RiskDialog kind="bind_host" onCancel={() => {}} apply={apply} />);
    await screen.findByText('111 111');
    await user.type(screen.getByLabelText('Введите код'), '111111');
    await user.click(screen.getByRole('button', { name: 'Всё равно отключить' }));
    expect(await screen.findByText('222 222')).toBeInTheDocument();
    expect(screen.getByText(/Прежний код устарел или введён неверно/)).toBeInTheDocument();
    expect(spy).toHaveBeenCalledTimes(2);
  });

  it('код читается блоками', () => {
    expect(spacedCode('482917')).toBe('482 917');
    expect(spacedCode('12')).toBe('12');
  });
});

describe('журнал: фильтры, пресеты, CSV', () => {
  const ev = (over: Record<string, unknown>) => ({ t: '2026-12-12T10:00:00Z', tool: 'http_request', client: 'claude-code', ...over });
  const rows: Row[] = [
    ev({ host: 'tracker.example.test', path: '/a', placeholders: ['Tracker:password'], decision: 'uri_match', status: 'ok', http_status: 200 }),
    ev({ client: 'codex', host: 'evil.example', decision: 'deny', status: 'denied' }),
    ev({ status: 'error', error: 'secret locked', ref: 'Git:token' }),
  ].map((e) => ({ e: e as never, v: describeEvent(e as never) }));
  const f = { agent: '__all__', toDay: '', outcome: '__all__', query: '' };

  it('по агенту, результату и словам поиска', () => {
    expect(filterRows(rows, f)).toHaveLength(3);
    expect(filterRows(rows, { ...f, agent: 'Codex' })).toHaveLength(1);
    expect(filterRows(rows, { ...f, outcome: 'denied' })).toHaveLength(1);
    expect(filterRows(rows, { ...f, outcome: 'locked' })).toHaveLength(1);
    expect(filterRows(rows, { ...f, query: 'TRACKER 200' })).toHaveLength(1);
    expect(filterRows(rows, { ...f, query: 'нет такого' })).toHaveLength(0);
  });
  it('пресеты по местным суткам', () => {
    const now = new Date(2026, 11, 13, 15, 0);
    expect(presetRange('today', now)).toEqual(['2026-12-13', '2026-12-13']);
    expect(presetRange('yesterday', now)).toEqual(['2026-12-12', '2026-12-12']);
    expect(presetRange('week', now)).toEqual(['2026-12-07', '2026-12-13']);
    expect(presetRange('month', now)).toEqual(['2026-11-14', '2026-12-13']);
  });
  it('CSV: заголовок, экранирование кавычек, BOM, статус сайта', () => {
    const csv = toCsv(rows);
    expect(csv.charCodeAt(0)).toBe(0xfeff);
    expect(csv).toContain('"Время","Агент","Запись","Адрес","Действие","Результат","HTTP","Подробности"');
    expect(csv).toContain('"200"');
    expect(csv.split('\r\n').filter(Boolean)).toHaveLength(4);
  });
});

describe('мелкие помощники', () => {
  it('отказы «хранилище заблокировано»: свежие, без повторов', () => {
    const now = Date.parse('2026-12-12T10:10:00Z');
    const e = (t: string, ref: string, client = 'claude-code') => ({ t, tool: 'http_request', client, status: 'error', error: 'secret locked', ref });
    const out = lockedRefusals([e('2026-12-12T10:09:00Z', 'Tracker PAT:password'), e('2026-12-12T10:08:00Z', 'Tracker PAT:password'), e('2026-12-12T09:50:00Z', 'Old:password'), e('2026-12-12T10:07:00Z', 'Git token:token', 'codex')], now);
    expect(out.map((r) => `${r.agent}/${r.item}`)).toEqual(['Claude Code/Tracker PAT', 'Codex/Git token']);
  });
  it('сведения для поддержки без секретов, кнопка только когда нечем помочь', () => {
    const e = new ApiError(500, 'internal', 'Внутренняя ошибка брокера. Повторите действие', null, null, 'POST /unlock');
    expect(needsSupport(e)).toBe(true);
    expect(needsSupport(new ApiError(0, 'network', 'x'))).toBe(true);
    expect(needsSupport(new ApiError(400, 'invalid_field', 'x'))).toBe(false);
    const text = supportDetails(e, '0.1.0');
    expect(text).toContain('Vaultwarden MCP Broker 0.1.0');
    expect(text).toContain('Код: internal');
    expect(text).toContain('Запрос: POST /unlock');
  });
  it('склонение «запрос»', () => {
    expect([1, 2, 5, 11, 21, 22].map(requestsWord)).toEqual(['1 запрос', '2 запроса', '5 запросов', '11 запросов', '21 запрос', '22 запроса']);
  });
  it('настройки сигналов: звук включён по умолчанию, уведомления нет, значения сохраняются', () => {
    localStorage.removeItem('sb-signals');
    expect(loadPrefs()).toEqual({ notification: false, sound: true });
    savePrefs({ notification: true, sound: false });
    expect(loadPrefs()).toEqual({ notification: true, sound: false });
    localStorage.removeItem('sb-signals');
  });
});
