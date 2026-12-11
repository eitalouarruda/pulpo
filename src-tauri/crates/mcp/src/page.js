// Texto visible de la página (o de `selector`), para `read_app`. Solo lee.
async ({ maxChars, selector }) => {
  const root = selector ? document.querySelector(selector) : document.body;
  if (!root) return { error: "selector" };
  // innerText respeta lo que se ve (saltos de línea, nada de <script>/<style>).
  const text = (root.innerText || "").replace(/\n{3,}/g, "\n\n").trim();
  return {
    title: document.title,
    url: location.href,
    text: text.slice(0, maxChars),
    truncated: text.length > maxChars,
  };
}
