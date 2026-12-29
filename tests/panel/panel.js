window.heard = [];
for (const name of ["onOpened", "onClosed"]) {
  chrome.sidePanel[name].addListener(({ path, tabId }) => heard.push([name, path, tabId !== undefined]));
}
chrome.runtime.onMessage.addListener((message) => void heard.push(message));
