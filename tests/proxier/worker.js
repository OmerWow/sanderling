// Knows the password of one proxy only.
chrome.webRequest.onAuthRequired.addListener(
  ({ isProxy, challenger, realm }, answer) => {
    const isKnown = isProxy && realm === "known" && challenger.host === "127.0.0.1";
    setTimeout(() => answer(isKnown ? { authCredentials: { username: "wren", password: "a:b" } } : {}), 10);
  },
  { urls: ["<all_urls>"] },
  ["asyncBlocking"],
);
