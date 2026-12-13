import { describe, expect, it } from 'vitest';
import { normalizeServer, validateEmail, validateServer } from './settingsForm';

describe('форма «Хранилище»', () => {
  it('адрес без схемы дополняется https://, пробелы и косая черта убираются', () => {
    expect(normalizeServer('  vault.example.com/ ')).toBe('https://vault.example.com');
    expect(normalizeServer('https://a.ru')).toBe('https://a.ru');
    expect(normalizeServer('')).toBe('');
  });
  it('проверка адреса', () => {
    expect(validateServer('https://vault.example.com')).toBeNull();
    expect(validateServer('http://localhost:8080')).toBeNull();
    expect(validateServer('http://vault.example.com')).toBe('Адрес сервера должен начинаться с https://');
    expect(validateServer('ftp://x.ru')).toBe('Адрес сервера записан неверно');
    expect(validateServer('')).toBe('Введите адрес хранилища');
  });
  it('проверка почты', () => {
    expect(validateEmail('user@example.com')).toBeNull();
    expect(validateEmail(' user@example.com ')).toBeNull();
    expect(validateEmail('user')).toBe('Почта записана неверно');
    expect(validateEmail('')).toBe('Введите почту');
  });
});
