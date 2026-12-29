// What the test calls.
const ask = (name, message) =>
  chrome.runtime.sendNativeMessage(name, message).then(JSON.stringify, (error) => `failed: ${error.message}`);

// Sends messages, and returns what comes back until there are `count` answers or the port closes.
const talk = (name, messages, count) =>
  new Promise((resolve) => {
    const port = chrome.runtime.connectNative(name);
    const heard = [];
    port.onMessage.addListener((message, same) => {
      heard.push(same === port ? message : "another port");
      if (heard.length < count) return;
      port.disconnect();
      resolve(JSON.stringify(heard));
    });
    port.onDisconnect.addListener(() => {
      heard.push(`closed: ${chrome.runtime.lastError?.message}`);
      resolve(JSON.stringify(heard));
    });
    for (const message of messages) port.postMessage(message);
  });
