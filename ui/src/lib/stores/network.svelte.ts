/** Whether the machine has a network connection (SPEC 6.12 offline state). */
class NetworkStore {
  online = $state(true);
  offline = $derived(!this.online);

  constructor() {
    if (typeof window === 'undefined') return;
    this.online = navigator.onLine;
    window.addEventListener('online', () => (this.online = true));
    window.addEventListener('offline', () => (this.online = false));
  }

  /** Test hook. */
  set(online: boolean) {
    this.online = online;
  }
}

export const network = new NetworkStore();
