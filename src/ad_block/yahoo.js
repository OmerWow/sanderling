// Steps over the slides at the top of Yahoo's front page that stay empty because they are for ads.
// Runs before the page's own scripts, for the filter `+js(yahoo)` in own.txt.
//
// Such a slide would otherwise stay for some seconds, white, with only the arrows on it. Hiding it
// is not enough: the page counts it all the same, and lets nobody click on what shows instead.
() => {
    "use strict";
    const slides = "article[aria-roledescription=slide]";
    // Every story has a picture, also before it has loaded.
    const isEmpty = (slide) =>
        slide.querySelector("[data-ntk-module], #ntkGamAdContainer") && !slide.querySelector("img");
    // By slide show, to go on in the same direction.
    const last = new WeakMap();

    const check = (show) => {
        const all = [...show.querySelectorAll(slides)];
        const current = all.findIndex((slide) => slide.getAttribute("aria-hidden") === "false");
        const before = last.get(show);
        if (current < 0 || current === before) return;
        last.set(show, current);
        if (!isEmpty(all[current]) || all.every(isEmpty)) return;
        const [previous, next] = [...show.querySelectorAll("button")]
            .filter((button) => !button.closest(slides))
            .slice(-2);
        const isBack = (current + 1) % all.length === before;
        (isBack ? previous : next)?.click();
    };
    new MutationObserver((changes) => {
        const shows = changes.map(
            ({ target }) =>
                target.matches(slides) && target.closest("[aria-roledescription=carousel]"),
        );
        for (const show of new Set(shows)) if (show) check(show);
    }).observe(document, { attributes: true, attributeFilter: ["aria-hidden"], subtree: true });
}
