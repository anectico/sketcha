import init from './pkg/ex-concept.js';

const isLocalDevServer = location.hostname === 'localhost';

function enableOffline() {
  if (!('serviceWorker' in navigator) || isLocalDevServer) return;
  navigator.serviceWorker.register('sw.js').catch((e) => console.warn('Offline mode is unavailable:', e));
}

const loading = document.getElementById('loading');
try {
  await init();
  loading?.remove();
  enableOffline();
} catch (e) {
  console.error(e);
  if (loading) loading.textContent = 'Failed to load: ' + (e && e.message ? e.message : e);
}
