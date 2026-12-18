export function hasDraggedFiles(event: DragEvent): boolean {
  const transfer = event.dataTransfer;
  return !!transfer && (transfer.types.includes('Files') || transfer.files.length > 0);
}

export function preventFileDropNavigation(event: DragEvent) {
  if (hasDraggedFiles(event)) event.preventDefault();
}
