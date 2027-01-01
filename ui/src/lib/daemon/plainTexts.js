// Words of lib/daemon/plain.js in the language of the app. Like i18n.svelte.js: English is always
// there (fallback), another language is downloaded only when it is the one in use.
import { getLanguage, loadDictionary } from '../i18n/index.js';
import en from './plain/en.js';

export const LOADERS = Object.freeze({
  fr: () => import('./plain/fr.js'),
  es: () => import('./plain/es.js'),
  de: () => import('./plain/de.js'),
  ru: () => import('./plain/ru.js'),
});

export default { ...en, ...(await loadDictionary(LOADERS, getLanguage())) };
