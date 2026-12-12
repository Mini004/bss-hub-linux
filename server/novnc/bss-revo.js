// bss-macro: a "Macro" button in every alt's noVNC panel (installed as
// /usr/local/share/bss/novnc/bss-revo.js, loaded by one <script> line added to its vnc.html).
// It sends Ctrl+Alt+Backspace, which their sway binds to `revo-altN toggle` or `aurex-altN toggle`:
// the alt's macro (Revo or Aurex) over the game, and back under it.
// shortcut: vnc.html belongs to the novnc package, so an upgrade drops the line; add it again then.
import UI from "./app/ui.js";

// every alt: revo-setup and aurex-setup give each one the toggle keys
if (/^\/vnc\/\d+$/.test(new URLSearchParams(location.search).get("path") || "")) {
    const b = document.createElement("button");
    b.textContent = "Macro";
    b.title = "The macro (Revo or Aurex) over the game / back under it";
    b.className = "noVNC_button";
    b.style.cssText = "width:auto;height:auto;padding:6px 3px;color:#fff;background:#2a6fdb;font:bold 12px sans-serif;cursor:pointer";
    b.addEventListener("click", () => {
        if (!UI.rfb) return;
        const keys = [[0xffe3, "ControlLeft"], [0xffe9, "AltLeft"], [0xff08, "Backspace"]];
        keys.forEach(([sym, code]) => UI.rfb.sendKey(sym, code, true));
        keys.reverse().forEach(([sym, code]) => UI.rfb.sendKey(sym, code, false));
        UI.rfb.focus();
    });
    document.getElementById("noVNC_toggle_extra_keys_button").before(b);
}
