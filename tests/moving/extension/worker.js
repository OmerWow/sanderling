chrome.runtime.onInstalled.addListener(({ reason }) => chrome.storage.local.set({ installed: reason }));
