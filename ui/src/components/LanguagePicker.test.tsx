import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { LOCALES } from '@/i18n';
import { chooseLocale, getLocaleState, initLocale } from '@/i18n/runtime';
import { ApiError, api } from '@/lib/api';
import { LanguagePicker } from './LanguagePicker';

describe('LanguagePicker', () => {
  beforeEach(async () => {
    await initLocale('en');
    await chooseLocale('en');
  });
  afterEach(async () => {
    vi.restoreAllMocks();
    await chooseLocale('en');
  });

  it('lists "System default" and the ten languages by their own names', () => {
    render(<LanguagePicker />);
    const group = screen.getByTestId('language-picker');
    expect(group).toHaveAttribute('role', 'radiogroup');
    expect(group).toHaveAccessibleName('Interface language');
    const radios = within(group).getAllByRole('radio');
    expect(radios).toHaveLength(LOCALES.length + 1);
    expect(within(group).getByRole('radio', { name: /System default/ })).not.toBeChecked();
    expect(within(group).getByRole('radio', { name: 'English' })).toBeChecked();
    expect(screen.getByText('Deutsch')).toHaveAttribute('lang', 'de');
  });

  it('choosing Deutsch switches the texts and saves the setting in the daemon', async () => {
    const spy = vi.spyOn(api, 'saveSettings').mockResolvedValue({} as never);
    const user = userEvent.setup();
    render(<LanguagePicker />);
    await user.click(screen.getByRole('radio', { name: 'Deutsch' }));
    await waitFor(() => expect(spy).toHaveBeenCalledWith({ language: 'de' }));
    await waitFor(() => expect(getLocaleState().locale).toBe('de'));
    expect(screen.getByRole('radio', { name: 'Deutsch' })).toBeChecked();
  });

  it('"System default" saves auto', async () => {
    const spy = vi.spyOn(api, 'saveSettings').mockResolvedValue({} as never);
    const user = userEvent.setup();
    render(<LanguagePicker />);
    await user.click(screen.getByRole('radio', { name: /System default/ }));
    await waitFor(() => expect(spy).toHaveBeenCalledWith({ language: 'auto' }));
    await waitFor(() => expect(getLocaleState().chosen).toBeNull());
  });

  it('a failed save reverts the choice and shows the error', async () => {
    vi.spyOn(api, 'saveSettings').mockRejectedValue(new ApiError(400, 'invalid_field', 'Language is not supported', 'language'));
    const user = userEvent.setup();
    render(<LanguagePicker />);
    await user.click(screen.getByRole('radio', { name: 'Deutsch' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Language is not supported');
    await waitFor(() => expect(getLocaleState().locale).toBe('en'));
    expect(screen.getByRole('radio', { name: 'English' })).toBeChecked();
    expect(screen.getByRole('radio', { name: 'Deutsch' })).not.toBeChecked();
  });
});
