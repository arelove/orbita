import messages from './messages.json';

export const languages = {
  en: 'English',
  ru: 'Русский',
  ar: 'العربية',
  'zh-CN': '简体中文',
} as const;
type Language = keyof typeof languages;
function initialLanguage(): Language {
  try {
    const lang = localStorage.getItem('orbita.language');
    if (lang && Object.hasOwn(languages, lang)) return lang as Language;
  } catch {
    /* Storage may be unavailable. */
  }
  return 'en';
}

export const i18n = $state({ lang: initialLanguage() });

export function t(key: keyof typeof messages) {
  return messages[key][i18n.lang] || messages[key].en;
}

/** Native reports use stable message keys so an open report can change language. */
export function reportLabel(value: string) {
  if (value.startsWith('matchGroup ')) return t('matchGroup') + ' ' + value.slice(11);
  return Object.hasOwn(messages, value) ? t(value as keyof typeof messages) : value;
}
