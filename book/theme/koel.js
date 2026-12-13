// Put the koel wordmark in the menu bar, linking back to the landing page one level up.
(() => {
  const title = document.querySelector(".menu-title");
  if (!title) return;
  const home = (typeof path_to_root === "string" ? path_to_root : "") + "../";
  title.innerHTML =
    `<a class="koel-home" href="${home}" aria-label="koel home">` +
    `<img class="on-light" src="${home}logo-ink.svg" alt="" width="111" height="32">` +
    `<img class="on-dark" src="${home}logo.svg" alt="" width="111" height="32"></a>` +
    `<span class="koel-sep" aria-hidden="true"></span><span>Book</span>`;
})();
