import { t } from '$lib/i18n/index.js';
import { api, getRunMode } from '$lib/api.js';
import {
  defaultPortFor,
  emptyProxyForm,
  errorText,
  formFromSettings,
  settingsFromForm,
  validateProxyForm,
} from '$lib/proxy.js';

// State of the Connection tab of the settings (proxy settings, server and desktop only)
export function createProxySettings() {
  let proxyForm = $state(emptyProxyForm());
  let proxySaving = $state(false);
  let proxyTesting = $state(false);
  let proxyMessage = $state('');
  let proxyError = $state('');

  const socksLookupAvailable = $derived(proxyForm.type === 'socks4' || proxyForm.type === 'socks5');

  function handleProxyTypeChange(type) {
    proxyForm.type = type;
    if (!proxyForm.port) {
      proxyForm.port = String(defaultPortFor(type));
    }
  }

  async function loadProxySettings() {
    if (getRunMode() === 'wasm') return;
    try {
      proxyForm = formFromSettings(await api.getProxySettings());
      proxyError = '';
    } catch (e) {
      proxyError = t('Failed to load proxy settings: {errorText}', { errorText: errorText(e) });
    }
  }

  async function saveProxySettings() {
    proxyMessage = '';
    proxyError = validateProxyForm(proxyForm) || '';
    if (proxyError) return;

    proxySaving = true;
    try {
      const payload = settingsFromForm(proxyForm);
      await api.setProxySettings(payload);
      proxyForm = formFromSettings(payload);
      proxyMessage = t('Proxy settings saved and applied to instances');
      window.dispatchEvent(new Event('rustatio:refresh-network-status'));
    } catch (e) {
      proxyError = t('Failed to save proxy settings: {errorText}', { errorText: errorText(e) });
    } finally {
      proxySaving = false;
    }
  }

  async function testProxySettings() {
    proxyMessage = '';
    proxyError = validateProxyForm(proxyForm) || '';
    if (proxyError) return;

    proxyTesting = true;
    try {
      const result = await api.testProxy(settingsFromForm(proxyForm));
      proxyMessage = result?.ip
        ? t('Proxy connected - egress IP: {ip}', { ip: result.ip })
        : t('Proxy connection succeeded');
    } catch (e) {
      proxyError = t('Proxy test failed: {errorText}', { errorText: errorText(e) });
    } finally {
      proxyTesting = false;
    }
  }

  return {
    get proxyForm() {
      return proxyForm;
    },
    set proxyForm(value) {
      proxyForm = value;
    },
    get proxySaving() {
      return proxySaving;
    },
    set proxySaving(value) {
      proxySaving = value;
    },
    get proxyTesting() {
      return proxyTesting;
    },
    set proxyTesting(value) {
      proxyTesting = value;
    },
    get proxyMessage() {
      return proxyMessage;
    },
    set proxyMessage(value) {
      proxyMessage = value;
    },
    get proxyError() {
      return proxyError;
    },
    set proxyError(value) {
      proxyError = value;
    },
    get socksLookupAvailable() {
      return socksLookupAvailable;
    },
    handleProxyTypeChange,
    loadProxySettings,
    saveProxySettings,
    testProxySettings,
  };
}
