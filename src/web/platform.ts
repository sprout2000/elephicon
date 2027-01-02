export const isDarwin = navigator.userAgent.includes("Macintosh");
export const isLinux = navigator.userAgent.includes("Linux");

/** Makes an element, but not its children, move the window on macOS. */
export const dragRegion = isDarwin ? { "data-tauri-drag-region": true } : {};
