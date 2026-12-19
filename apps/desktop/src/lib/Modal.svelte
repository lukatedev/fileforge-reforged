<script lang="ts">
  import type { Snippet } from 'svelte';

  let { title, onclose, children }: { title: string; onclose: () => void; children: Snippet } = $props();
  const id = $props.id();

  // The native dialog traps focus and closes with Escape. It is removed by the parent,
  // so focus has to be given back here.
  function open(dialog: HTMLDialogElement) {
    const before = document.activeElement as HTMLElement | null;
    dialog.showModal();
    return () => {
      dialog.close();
      queueMicrotask(() => before?.focus());
    };
  }
</script>

<dialog {@attach open} aria-labelledby={id} oncancel={onclose}>
  <h1 {id}>{title}</h1>
  {@render children()}
</dialog>
