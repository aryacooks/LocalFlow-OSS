import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { startDrag } from "@crabnebula/tauri-plugin-drag";
import { listen } from "@tauri-apps/api/event";
import { ArrowLeft, ArrowUp, X } from "lucide-react";
import appIcon from "../../src-tauri/icons/128x128.png";
import { getPermissionStatus } from "../lib/ipc";

/**
 * PermHelper — floats next to System Settings during setup. Drag the LocalFlow tile
 * into the Accessibility list to add LocalFlow there, then turn its switch on. Closes
 * itself once the permission is granted. Window "permhelper" (permhelper.rs).
 */
export default function PermHelper() {
  const pane = new URLSearchParams(window.location.search).get("pane") ?? "accessibility";
  const [info, setInfo] = useState<{ app_path: string; icon_path: string } | null>(null);
  const [dragging, setDragging] = useState(false);
  const [side, setSide] = useState<"up" | "left">("up");
  const [dark] = useState(() => {
    try { return localStorage.getItem("localflow-theme") === "dark"; } catch { return false; }
  });
  const closing = useRef(false);

  const close = () => {
    if (closing.current) return;
    closing.current = true;
    invoke("hide_perm_helper").catch(() => {});
  };

  useEffect(() => {
    invoke<{ app_path: string; icon_path: string }>("perm_helper_info").then(setInfo).catch(console.error);
    const un = listen<"up" | "left">("permhelper-side", (e) => setSide(e.payload));
    // Granted → done.
    const t = window.setInterval(async () => {
      const p = await getPermissionStatus().catch(() => null);
      if (!p) return;
      if (pane === "microphone" ? p.microphone : p.accessibility) close();
    }, 1000);
    return () => { window.clearInterval(t); un.then((f) => f()); };
  }, []);

  const onDown = async (e: React.MouseEvent) => {
    if (!info || e.button !== 0) return;
    setDragging(true);
    try {
      await startDrag({ item: [info.app_path], icon: info.icon_path });
    } catch (err) {
      console.error(err);
    } finally {
      setDragging(false);
    }
  };

  const c = dark
    ? { card: "#2b2847", ink: "#f1ece2", muted: "rgba(241,236,226,0.66)", tile: "rgba(241,236,226,0.08)", tileBorder: "rgba(241,236,226,0.22)", accent: "#fbb927", border: "1px solid rgba(241,236,226,0.3)", shadow: "0 18px 36px -12px rgba(5,4,20,0.85)" }
    : { card: "#fbf6ec", ink: "#16130f", muted: "rgba(22,19,15,0.62)", tile: "#ffffff", tileBorder: "rgba(22,19,15,0.16)", accent: "#073929", border: "1px solid rgba(22,19,15,0.85)", shadow: "0 16px 32px -10px rgba(110,50,15,0.5)" };

  return (
    <div style={{ position: "fixed", inset: 0, padding: 10, boxSizing: "border-box", fontFamily: "'Geist Variable', 'Inter Variable', system-ui, sans-serif" }}>
      <div
        style={{
          position: "relative", height: "100%", boxSizing: "border-box", padding: "16px 18px 16px 16px",
          background: c.card, color: c.ink, border: c.border, borderRadius: 14, boxShadow: c.shadow,
          display: "flex", flexDirection: "column", gap: 12,
        }}
      >
        <button
          type="button"
          aria-label="Close"
          onClick={close}
          style={{ position: "absolute", top: 10, right: 10, width: 24, height: 24, display: "grid", placeItems: "center", border: 0, borderRadius: 6, background: "transparent", color: c.muted, cursor: "pointer" }}
        >
          <X size={15} />
        </button>
        <div style={{ display: "flex", gap: 10, alignItems: "flex-start", paddingRight: 26 }}>
          {side === "left"
            ? <ArrowLeft size={18} color={c.accent} strokeWidth={2.4} style={{ flexShrink: 0, marginTop: 1 }} />
            : <ArrowUp size={18} color={c.accent} strokeWidth={2.4} style={{ flexShrink: 0, marginTop: 1 }} />}
          <div>
            <div style={{ fontSize: 14, fontWeight: 700, lineHeight: 1.3 }}>Drag LocalFlow into the list {side === "left" ? "on the left" : "above"}</div>
            <div style={{ fontSize: 12.5, color: c.muted, marginTop: 3, lineHeight: 1.35 }}>Then turn its switch on. If it's already there, just turn it on. This closes by itself once it's allowed.</div>
          </div>
        </div>
        <div
          onMouseDown={onDown}
          role="button"
          aria-label="Drag LocalFlow into System Settings"
          style={{
            display: "flex", alignItems: "center", gap: 10, padding: "9px 12px", borderRadius: 10,
            background: c.tile, border: `1px solid ${c.tileBorder}`, cursor: dragging ? "grabbing" : "grab",
            userSelect: "none", opacity: dragging ? 0.6 : 1,
          }}
        >
          <img src={appIcon} alt="" draggable={false} style={{ width: 30, height: 30 }} />
          <span style={{ fontSize: 14, fontWeight: 600 }}>LocalFlow</span>
          <span style={{ marginLeft: "auto", fontSize: 11.5, color: c.muted }}>drag me</span>
        </div>
      </div>
    </div>
  );
}
