// Holds a program for as long as the page wants, which keeps this worker from going to sleep.
let port;
chrome.runtime.onMessage.addListener(({ hold }, sender, reply) => {
  if (hold) port = chrome.runtime.connectNative(hold);
  else port.disconnect();
  reply(true);
});
