// Keeps all reasons for which it was started anew, and tells them.
chrome.runtime.onInstalled.addListener(async ({ reason, previousVersion }) => {
    const { reasons = [] } = await chrome.storage.local.get("reasons");
    reasons.push(previousVersion ? `${reason} from ${previousVersion}` : reason);
    await chrome.storage.local.set({ reasons });
});

chrome.runtime.onMessage.addListener((_, __, answer) => {
    chrome.storage.local.get("reasons").then(({ reasons }) => answer(reasons?.join()));
    return true;
});
