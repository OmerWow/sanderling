const { dataset } = document.documentElement;
dataset.version = chrome.runtime.getManifest().version;

addEventListener("ask", async () => {
    let answer;
    try {
        answer = await chrome.runtime.sendMessage("reasons");
    } catch (error) {
        answer = `error: ${error.message}`;
    }
    dataset.answer = String(answer);
});
