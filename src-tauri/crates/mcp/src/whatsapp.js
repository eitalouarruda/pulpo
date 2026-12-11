// WhatsApp Web (también WhatsApp Business, que usa la misma web): lista de
// chats y mensajes de la conversación abierta, leídos del DOM. Solo lo que la
// página tiene dibujado: las listas son virtuales (unas decenas de filas).
//
// `action`: "chats" | "messages". Con `chat` en "messages", abre antes ese
// chat haciendo clic en su fila (WhatsApp lo marca como leído).
async ({ action, chat, limit }) => {
  const clean = (s) => (s || "").replace(/\s+/g, " ").trim();
  const side = document.querySelector("#pane-side");
  if (!side) {
    // Sin la lista de chats: cargando, pidiendo el QR o sin sesión.
    const qr = document.querySelector("canvas[aria-label], [data-ref]");
    return { error: qr ? "whatsapp.login" : "whatsapp.loading" };
  }

  // Filas en el orden en que se ven: WhatsApp las coloca con `transform`, así
  // que el orden del DOM no es el de la pantalla.
  const rows = () =>
    [...side.querySelectorAll('[role="row"], [role="listitem"]')]
      .filter((row) => row.querySelector("span[title]"))
      .map((row) => ({ row, top: row.getBoundingClientRect().top }))
      .sort((a, b) => a.top - b.top)
      .map(({ row }) => row);

  const chatInfo = (row) => {
    const titled = [...row.querySelectorAll("span[title]")];
    const name = titled[0]?.getAttribute("title") || "";
    const lines = (row.innerText || "")
      .split("\n")
      .map(clean)
      .filter(Boolean);
    // Contador de no leídos: un número suelto con aria-label (en cualquier idioma).
    const badge = [...row.querySelectorAll("span[aria-label]")]
      .map((s) => clean(s.innerText))
      .find((s) => /^\d+$/.test(s));
    const selected =
      row.getAttribute("aria-selected") === "true" ||
      !!row.querySelector('[aria-selected="true"]');
    return {
      name,
      time: lines[1] && lines[1] !== name ? lines[1] : "",
      preview: titled[1]?.getAttribute("title") || lines.slice(2).join(" · "),
      unread: badge ? Number(badge) : 0,
      selected,
    };
  };

  const currentName = () => {
    const header = document.querySelector("#main header");
    if (!header) return null;
    const titled = header.querySelector("span[title], [title]");
    return clean(titled?.getAttribute("title") || header.querySelector("span[dir=auto]")?.innerText);
  };

  if (action === "chats") {
    return { chats: rows().slice(0, limit).map(chatInfo), open: currentName() };
  }

  if (chat) {
    const wanted = clean(chat).toLowerCase();
    const all = rows();
    const exact = all.find((row) => chatInfo(row).name.toLowerCase() === wanted);
    const row = exact || all.find((row) => chatInfo(row).name.toLowerCase().includes(wanted));
    if (!row) return { error: "whatsapp.chatNotFound", chats: all.map((r) => chatInfo(r).name) };
    const name = chatInfo(row).name;
    if ((currentName() || "").toLowerCase() !== name.toLowerCase()) {
      const target = row.querySelector('[tabindex="-1"], [tabindex="0"]') || row;
      for (const type of ["mousedown", "mouseup", "click"]) {
        target.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, view: window, button: 0 }));
      }
      // Espera a que la cabecera muestre ese chat y lleguen sus mensajes.
      const until = Date.now() + 5000;
      while (Date.now() < until && (currentName() || "").toLowerCase() !== name.toLowerCase()) {
        await new Promise((r) => setTimeout(r, 100));
      }
      await new Promise((r) => setTimeout(r, 400));
      if ((currentName() || "").toLowerCase() !== name.toLowerCase()) return { error: "whatsapp.chatNotOpened" };
    }
  }

  const main = document.querySelector("#main");
  if (!main) return { error: "whatsapp.noChatOpen" };
  const messages = [...main.querySelectorAll("[data-id]")]
    // Solo el nodo más externo de cada mensaje.
    .filter((el) => !el.parentElement?.closest("#main [data-id]"))
    .map((el) => {
      const id = el.getAttribute("data-id") || "";
      const copyable = el.querySelector("[data-pre-plain-text]");
      // "[10:21, 11/12/2026] Ana: "
      const pre = copyable?.getAttribute("data-pre-plain-text") || "";
      const m = pre.match(/^\[([^\]]*)\]\s*(.*?):\s*$/);
      const body = [...el.querySelectorAll("span.selectable-text, .copyable-text span[dir]")]
        .map((s) => s.innerText)
        .find((s) => s && s.trim());
      const quoted = el.querySelector(".quoted-mention");
      return {
        fromMe: id.startsWith("true_"),
        author: m ? m[2] : "",
        time: m ? m[1] : "",
        // Sin texto (foto, audio, sticker…): lo que se lee en la burbuja.
        text: (body ?? clean(el.innerText)).trim(),
        media: !body,
        quoted: quoted ? clean(quoted.innerText) : undefined,
      };
    })
    .filter((m) => m.text);
  return { chat: currentName(), messages: messages.slice(-limit) };
}
