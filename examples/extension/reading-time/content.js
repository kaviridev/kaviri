// Counts the words on the page and pins a badge with the reading time, at 230 words a minute.
(() => {
  if (document.getElementById("rt-badge")) return;
  const words = (document.body.innerText.match(/\S+/g) || []).length;
  const minutes = Math.max(1, Math.round(words / 230));
  const badge = document.createElement("div");
  badge.id = "rt-badge";
  badge.innerHTML = `<b>${minutes} min read</b><span>${words.toLocaleString()} words</span>`;
  document.body.appendChild(badge);

  // The paragraph under the pointer gets a soft highlight, so a take shows the extension working.
  let lit = null;
  document.addEventListener("mouseover", (e) => {
    const p = e.target.closest("p, li, h1, h2, h3");
    if (p === lit) return;
    lit?.classList.remove("rt-lit");
    lit = p;
    lit?.classList.add("rt-lit");
  });
})();
