import { useSyncExternalStore } from 'react';
import en from './en.json';
import hu from './hu.json';

export type Language = 'en' | 'hu';
export type MessageKey = keyof typeof en;
export type Values = Record<string, string | number>;
export interface Message { key: MessageKey; values?: Values }
type Entry = string | { one: string; other: string };
const catalogs: Record<Language, Record<MessageKey, Entry>> = { en, hu };
const locales: Record<Language, string> = { en: 'en-US', hu: 'hu-HU' };
const listeners = new Set<() => void>();
let language: Language = 'en';
export const localTimeZone = new Intl.DateTimeFormat().resolvedOptions().timeZone;

export function getLanguage(): Language { return language; }
export function setLanguage(value: Language) {
  if (typeof document !== 'undefined') document.documentElement.lang = value;
  if (value === language) return;
  language = value;
  for (const listener of listeners) listener();
  if (typeof document !== 'undefined') {
    for (const field of document.querySelectorAll<HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement>('input, textarea, select')) {
      if (field.validity.customError) { field.setCustomValidity(''); localizeValidation(field); }
    }
  }
}
export function useI18n(): Language {
  return useSyncExternalStore(listener => { listeners.add(listener); return () => { listeners.delete(listener); }; }, getLanguage, () => 'en');
}
export function translate(key: MessageKey, values: Values = {}, selected: Language = language): string {
  const entry = catalogs[selected][key];
  const template = typeof entry === 'string' ? entry : entry[new Intl.PluralRules(locales[selected]).select(Number(values.count)) === 'one' ? 'one' : 'other'];
  return template.replace(/\{(\w+)\}/g, (_match, name: string) => typeof values[name] === 'number' ? number(values[name], selected) : String(values[name] ?? `{${name}}`));
}
export const t = translate;
export function number(value: number, selected: Language = language): string { return new Intl.NumberFormat(locales[selected]).format(value); }
export function dateTime(seconds: number, options?: Intl.DateTimeFormatOptions, selected: Language = language): string {
  const value = new Date(seconds * 1000);
  return Number.isFinite(value.getTime()) ? new Intl.DateTimeFormat(locales[selected], options ?? { year: 'numeric', month: 'numeric', day: 'numeric', hour: 'numeric', minute: '2-digit', second: '2-digit' }).format(value) : translate('date.unavailable', {}, selected);
}

// Native/core messages remain stable English data; only their UI presentation changes.
const messageKeys = new Map<string, MessageKey>();
for (const key of Object.keys(en) as MessageKey[]) {
  for (const catalog of [en, hu]) { const value = catalog[key]; if (typeof value === 'string') messageKeys.set(value, key); }
}
export function localizeMessage(value: unknown): string {
  if (value && typeof value === 'object' && 'key' in value && typeof value.key === 'string' && Object.hasOwn(en, value.key)) {
    return t(value.key as MessageKey, 'values' in value ? value.values as Values : {});
  }
  const message = typeof value === 'string' ? value : value && typeof value === 'object' && 'message' in value && typeof value.message === 'string' ? value.message : '';
  const key = messageKeys.get(message);
  return key ? t(key) : language === 'en' && message ? message : t('error.generic');
}

function localizeValidation(field: HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement) {
  const validity = field.validity;
  let message = '';
  if (validity.valueMissing) message = t('validation.required');
  else if (validity.typeMismatch) message = t('validation.url');
  else if (validity.badInput) message = t('validation.number');
  else if (validity.rangeUnderflow && 'min' in field) message = t('validation.min', { min: number(Number(field.min)) });
  else if (validity.rangeOverflow && 'max' in field) message = t('validation.max', { max: number(Number(field.max)) });
  else if (validity.stepMismatch || validity.patternMismatch || validity.tooLong || validity.tooShort) message = t('validation.step');
  if (message) field.setCustomValidity(message);
}
export function initializeLocalization(): () => void {
  document.documentElement.lang = language;
  const isField = (value: EventTarget | null): value is HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement => value instanceof HTMLInputElement || value instanceof HTMLTextAreaElement || value instanceof HTMLSelectElement;
  const invalid = (event: Event) => { if (isField(event.target)) localizeValidation(event.target); };
  const input = (event: Event) => { if (isField(event.target)) event.target.setCustomValidity(''); };
  document.addEventListener('invalid', invalid, true); document.addEventListener('input', input, true);
  return () => { document.removeEventListener('invalid', invalid, true); document.removeEventListener('input', input, true); };
}
