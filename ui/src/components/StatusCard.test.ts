import { describe, expect, it } from 'vitest';
import { shorterChoices, unlockedMessage, untilText, weakenedParts } from './StatusCard';

const policy = { max_retention_days: 30, choices: [0, 1, 3, 7, 14, 30], invalid: false };

describe('status card', () => {
  it('shows the period as text', () => {
    expect(untilText({ expires_at: new Date(2026, 11, 19, 10).toISOString(), memory_only: false })).toBe('until 19 December 2026');
    expect(untilText({ expires_at: null, memory_only: true })).toBe('until the broker restarts');
  });
  it('can only be shortened to a shorter period', () => {
    expect(shorterChoices({ retention_days: 14, policy, memory_only: false })).toEqual([0, 1, 3, 7]);
    expect(shorterChoices({ retention_days: 1, policy, memory_only: false })).toEqual([0]);
    expect(shorterChoices({ retention_days: 0, policy, memory_only: true })).toEqual([]);
  });
  it('the message at the end of unlocking names the date', () => {
    expect(unlockedMessage({ expires_at: new Date(2026, 11, 19, 10).toISOString(), memory_only: false })).toBe(
      'Done: the vault is unlocked until 19 December 2026. After that, the broker will ask for the vault password again.',
    );
  });
  it('the "Protection weakened" label says what exactly is weakened', () => {
    expect(weakenedParts(undefined)).toEqual([]);
    expect(weakenedParts({ ask_on_first_use: true, bind_host: true })).toEqual([]);
    expect(weakenedParts({ ask_on_first_use: false, bind_host: true })).toHaveLength(1);
    expect(weakenedParts({ ask_on_first_use: false, bind_host: false })).toHaveLength(2);
  });
});
