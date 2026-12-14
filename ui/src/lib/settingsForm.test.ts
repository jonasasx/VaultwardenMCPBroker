import { describe, expect, it } from 'vitest';
import { normalizeServer, validateEmail, validateServer } from './settingsForm';

describe('the "Vault" form', () => {
  it('an address without a scheme gets https://, spaces and the trailing slash are removed', () => {
    expect(normalizeServer('  vault.example.com/ ')).toBe('https://vault.example.com');
    expect(normalizeServer('https://a.ru')).toBe('https://a.ru');
    expect(normalizeServer('')).toBe('');
  });
  it('address check', () => {
    expect(validateServer('https://vault.example.com')).toBeNull();
    expect(validateServer('http://localhost:8080')).toBeNull();
    expect(validateServer('http://vault.example.com')).toBe('The server address must start with https://');
    expect(validateServer('ftp://x.ru')).toBe('The server address is not valid');
    expect(validateServer('')).toBe('Enter the vault address');
  });
  it('email check', () => {
    expect(validateEmail('user@example.com')).toBeNull();
    expect(validateEmail(' user@example.com ')).toBeNull();
    expect(validateEmail('user')).toBe('The email address is not valid');
    expect(validateEmail('')).toBe('Enter your email');
  });
});
