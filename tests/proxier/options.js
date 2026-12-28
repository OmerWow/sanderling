// What has happened, for the test to look at.
const seen = { changes: [], errors: [] };
chrome.proxy.settings.onChange.addListener(({ value, levelOfControl }) => seen.changes.push(`${value.mode} ${levelOfControl}`));
chrome.proxy.onProxyError.addListener(({ error, details }) => seen.errors.push(`${error} ${details}`));

let last = "";
// The old way with a callback, as SwitchyOmega does it.
const set = (value) => {
  last = "";
  chrome.proxy.settings.set({ value, scope: "regular" }, () => {
    last = chrome.runtime.lastError?.message ?? "done";
  });
};
const clear = () => {
  last = "";
  chrome.proxy.settings.clear({ scope: "regular" }).then(() => (last = "done"));
};
const get = () => {
  last = "";
  chrome.proxy.settings.get({}, ({ value, levelOfControl }) => (last = `${JSON.stringify(value)} ${levelOfControl}`));
};
