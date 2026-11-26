import { useLayoutEffect, useRef, type ReactNode } from "react";

/**
 * Native modal dialog: the page behind it is inert, Escape dismisses it unless a save is
 * in flight, and focus returns to the element that opened it.
 */
export function Modal({
  title,
  subtitle,
  busy,
  onDismiss,
  children,
}: {
  title: string;
  subtitle?: string;
  busy: boolean;
  onDismiss: () => void;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const busyRef = useRef(busy);
  busyRef.current = busy;

  useLayoutEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    dialog.showModal();
    dialog.querySelector<HTMLElement>("[data-autofocus]")?.focus();
    return () => {
      if (dialog.open) dialog.close();
      if (opener?.isConnected) opener.focus();
    };
  }, []);

  return (
    <dialog
      ref={ref}
      className="modal"
      aria-labelledby="modal-title"
      onCancel={(event) => {
        if (busyRef.current) event.preventDefault();
      }}
      onClose={() => {
        // A close queued before a remount arrives while the dialog is open again; ignore it.
        const dialog = ref.current;
        if (!dialog || dialog.open) return;
        if (busyRef.current) dialog.showModal();
        else onDismiss();
      }}
    >
      <header className="modal-header">
        <h2 id="modal-title">{title}</h2>
        {subtitle && <p className="modal-subtitle">{subtitle}</p>}
      </header>
      {children}
    </dialog>
  );
}
