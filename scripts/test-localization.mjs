// Catalog and UI-message coverage, without a browser, build, or provider access.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const read = path => readFileSync(path, 'utf8');
const en = JSON.parse(read('src/i18n/en.json'));
const hu = JSON.parse(read('src/i18n/hu.json'));
assert.deepEqual(Object.keys(en).sort(), Object.keys(hu).sort(), 'Languages must have identical keys');
const placeholders = text => [...text.matchAll(/\{(\w+)\}/g)].map(match => match[1]).sort();
for (const key of Object.keys(en)) {
  assert.equal(typeof en[key], typeof hu[key], `${key}: matching entry types`);
  const english = typeof en[key] === 'string' ? { value: en[key] } : en[key];
  const hungarian = typeof hu[key] === 'string' ? { value: hu[key] } : hu[key];
  assert.deepEqual(Object.keys(english).sort(), Object.keys(hungarian).sort(), `${key}: matching plural forms`);
  if (typeof en[key] !== 'string') assert.deepEqual(Object.keys(en[key]).sort(), ['one', 'other']);
  for (const form of Object.keys(english)) {
    assert(english[form].trim() && hungarian[form].trim(), `${key}: nonempty translations`);
    assert.deepEqual(placeholders(english[form]), placeholders(hungarian[form]), `${key}/${form}: matching interpolation variables`);
    assert(!hungarian[form].includes('\ufffd'), `${key}: valid Unicode`);
    // Lossy text writes can replace accents with literal '?' while remaining valid UTF-8.
    assert(!/\?[\p{L}\p{M}]/u.test(hungarian[form]), `${key}: possible lost accented character`);
  }
}
function files(directory, extension) {
  return readdirSync(directory, { withFileTypes: true }).flatMap(item => item.isDirectory() ? files(join(directory, item.name), extension) : item.name.endsWith(extension) ? [join(directory, item.name)] : []);
}
for (const path of [...files('src', '.tsx'), ...files('src', '.ts')]) {
  const source = read(path);
  for (const [, key] of source.matchAll(/\bt\('([^']+)'/g)) assert(Object.hasOwn(en, key), `${path}: unknown key ${key}`);
  // Visible JSX copy and accessibility labels belong in the catalogs. Product
  // branding, symbols and technical/user/AI data are deliberately left intact.
  for (const [, text] of source.matchAll(/>([\p{L}][\p{L}\s,.?!:–—/-]*)</gu)) {
    if (/[a-z]{2}/i.test(text)) {
      assert.equal(text.trim(), 'Wardlight', `${path}: uncatalogued JSX text: ${text.trim()}`);
    }
  }
  for (const [, attribute, text] of source.matchAll(/\b(aria-label|title|placeholder)="([^"]+)"/g)) {
    assert(!/[a-z]{2}/i.test(text), `${path}: uncatalogued ${attribute}: ${text}`);
  }
}
// Core errors/statuses are stable wire data. Ensure every natural-language
// message has an English catalog entry (the Hungarian match is checked above).
const englishMessages = new Set(Object.values(en).filter(value => typeof value === 'string'));
for (const path of [...files('crates/wardlight-core/src', '.rs'), 'src-tauri/src/lib.rs']) {
  const source = read(path);
  const messages = [...source.matchAll(/AppError::new\("[^"]+",\s*"([^"]+)"/g), ...source.matchAll(/cli_error\("([^"]+)"/g)];
  // Conditional error/status messages need coverage too.
  for (const [, message] of source.matchAll(/"([^"\n]*(?:\. |\.)[^"\n]*)"/g)) {
    if (/^[A-Z][a-z].*[.!]$/.test(message) && !message.includes('{') && !message.includes('Core instructions take precedence') && !message.startsWith('Apply Testing Guidelines')) messages.push([null, message]);
  }
  for (const [, message] of messages) {
    if (!message.includes('\\')) assert(englishMessages.has(message), `${path}: untranslated native message: ${message}`);
  }
}
console.log(`Localization: ${Object.keys(en).length} matching English/Hungarian entries; UI and native message coverage passed.`);
