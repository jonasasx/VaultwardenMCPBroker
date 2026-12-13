import { describe, expect, it } from 'vitest';
import { createT, englishMessages, LOCALES, loadMessages, matchLocale, placeholders, type Dict } from './index';

describe('matchLocale', () => {
  it('takes the first supported tag, exact or by the base subtag', () => {
    expect(matchLocale(['de-DE', 'en'])).toBe('de');
    expect(matchLocale(['pt-PT'])).toBe('pt-BR');
    expect(matchLocale(['zh-HK'])).toBe('zh-CN');
    expect(matchLocale(['en-GB'])).toBe('en');
    expect(matchLocale(['pt-br'])).toBe('pt-BR');
    expect(matchLocale(['pl', 'ja-JP'])).toBe('ja');
    expect(matchLocale(['th-TH', 'en'])).toBe('th');
    expect(matchLocale(['ru-RU'])).toBe('ru');
  });

  it('falls back to English', () => {
    expect(matchLocale(['pl'])).toBe('en');
    expect(matchLocale([])).toBe('en');
  });
});

describe('createT', () => {
  const dict: Dict = {
    'x.hello': 'Привет, {name}',
    'x.sessions': { one: '{count} запись', few: '{count} записи', many: '{count} записей', other: '{count} записи' },
  };

  it('interpolates and picks the plural form of the language', () => {
    const t = createT('ru', dict);
    expect(t.text('x.hello', { name: 'Иван' })).toBe('Привет, Иван');
    expect(t.text('x.sessions', { count: 1 })).toBe('1 запись');
    expect(t.text('x.sessions', { count: 3 })).toBe('3 записи');
    expect(t.text('x.sessions', { count: 5 })).toBe('5 записей');
    expect(t.text('x.sessions', { count: 21 })).toBe('21 запись');
  });

  it('leaves placeholders like {{vw:item}} untouched', () => {
    const t = createT('en', { 'x.ph': 'Write {{vw:item}} for {name}' });
    expect(t.text('x.ph', { name: 'a' })).toBe('Write {{vw:item}} for a');
  });

  it('a missing key falls back to English, then to the key', () => {
    const key = Object.keys(englishMessages)[0];
    const t = createT('ru', {});
    if (key) expect(t.text(key)).toBe(createT('en', englishMessages).text(key));
    expect(t.text('no.such.key')).toBe('no.such.key');
  });
});

describe('dictionaries', () => {
  const enKeys = Object.keys(englishMessages).sort();

  it('English is the source and is not empty', () => {
    expect(enKeys.length).toBeGreaterThan(100);
  });

  it.each(LOCALES.map((l) => l.id))('%s has every English key with the same placeholders', async (locale) => {
    const dict = await loadMessages(locale);
    expect(Object.keys(dict).sort()).toEqual(enKeys);
    for (const key of enKeys) expect({ key, p: placeholders(dict[key]!) }).toEqual({ key, p: placeholders(englishMessages[key]!) });
  });

  it('a plural message is plural in every language and has the forms its language needs', async () => {
    for (const { id } of LOCALES) {
      const dict = await loadMessages(id);
      const needed = new Intl.PluralRules(id).resolvedOptions().pluralCategories;
      for (const key of enKeys) {
        const msg = dict[key]!;
        expect({ id, key, plural: typeof msg !== 'string' }).toEqual({ id, key, plural: typeof englishMessages[key] !== 'string' });
        if (typeof msg === 'string') continue;
        for (const cat of needed) expect({ id, key, has: cat in msg }).toEqual({ id, key, has: true });
      }
    }
  });

  it('English has no Cyrillic and no other language is empty', async () => {
    for (const { id } of LOCALES) {
      const dict = await loadMessages(id);
      for (const [key, msg] of Object.entries(dict)) {
        const forms = typeof msg === 'string' ? [msg] : Object.values(msg);
        for (const f of forms) {
          expect({ id, key, empty: f.trim() === '' }).toEqual({ id, key, empty: false });
          if (id === 'en') expect({ key, cyrillic: /[А-Яа-яЁё]/.test(f) }).toEqual({ key, cyrillic: false });
        }
      }
    }
  });
});
