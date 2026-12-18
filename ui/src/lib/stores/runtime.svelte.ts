export type RuntimeView =
  { kind: 'idle' } | { kind: 'loading'; model: string } | { kind: 'ready'; model: string };

/** Runtime status shown in the sidebar footer. Wired to the real runtime in milestone 0.5. */
class RuntimeStore {
  state = $state<RuntimeView>({ kind: 'idle' });
  activeModel = $derived(this.state.kind === 'idle' ? null : this.state.model);
  isReady = $derived(this.state.kind === 'ready');
}

export const runtime = new RuntimeStore();
