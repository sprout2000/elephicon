export const isDarwin = navigator.userAgent.includes("Macintosh");

/** Makes an element, but not its children, move the window on macOS. */
export const dragRegion = isDarwin ? { "data-tauri-drag-region": true } : {};
