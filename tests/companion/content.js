// A page's process can say anything in the name of this script, but this is all that it is given.
document.documentElement.dataset.has = `${typeof chrome.runtime.connectNative},${typeof chrome.runtime.sendNativeMessage}`;
