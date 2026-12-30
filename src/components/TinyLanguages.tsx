import { useEffect, useRef, useState } from "react";
import { Check, Globe, Info, Plus, Search, Trash2, X } from "lucide-react";
import { cancelDownload, deleteModel, getSetting, LanguagePack, listLanguagePacks, setLanguages, setSetting } from "../lib/ipc";
import { langName, LANGUAGES, parseLanguages } from "../lib/languages";
import { useAppStore } from "../lib/store";

const names = (codes: string[]) => codes.map(langName).join(", ");

/**
 * Tiny Flow's languages. Languages come in packs (files) of a few related ones: adding a
 * language downloads its pack and turns on just that language; the others in the pack
 * are a click away. Tiny Flow listens only for the languages that are on.
 */
export default function TinyLanguages({ onDevanagari }: { onDevanagari: (has: boolean) => void }) {
  const [packs, setPacks] = useState<LanguagePack[]>([]);
  const [chosen, setChosen] = useState<string[]>([]);
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [confirm, setConfirm] = useState<string | null>(null);
  const [error, setError] = useState("");
  const boxRef = useRef<HTMLDivElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const language = useAppStore((s) => s.language);
  const setLanguage = useAppStore((s) => s.setLanguage);
  const downloads = useAppStore((s) => s.modelDownloads);
  const startDownload = useAppStore((s) => s.startModelDownload);

  // Reload when a pack download starts or ends, also one started before leaving the page.
  const downloading = Object.keys(downloads).filter((k) => k.startsWith("pack:")).sort().join();
  useEffect(() => {
    listLanguagePacks().then(setPacks).catch(console.error);
  }, [downloading]);
  useEffect(() => {
    getSetting("languages").then((v) => setChosen(parseLanguages(v))).catch(console.error);
  }, []);

  const installed = packs.filter((p) => p.installed);
  const usable = chosen.filter((c) => installed.some((p) => p.langs.includes(c)));
  const on = usable.length ? usable : ["en"]; // what the engine falls back to
  const devanagari = on.includes("hi") || on.includes("mr");
  useEffect(() => onDevanagari(devanagari), [devanagari, onDevanagari]);

  useEffect(() => {
    if (!open) return;
    searchRef.current?.focus();
    const onDown = (e: MouseEvent) => {
      if (boxRef.current && !boxRef.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [open]);

  // Re-reads the setting first: a download may finish long after it was started.
  const change = async (edit: (list: string[]) => string[]) => {
    const edited = edit(parseLanguages(await getSetting("languages")));
    const next = edited.length ? edited : ["en"];
    setChosen(next);
    await setSetting("languages", next.join(","));
    await setLanguages(next);
    // A pinned language that's gone falls back to auto-detect.
    if (language !== "auto" && !next.includes(language)) setLanguage("auto");
  };

  const toggle = (code: string) => {
    if (on.length === 1 && on[0] === code) return; // always keep one on
    change((l) => (l.includes(code) ? l.filter((c) => c !== code) : [...l, code])).catch(console.error);
  };

  const add = async (code: string, pack: LanguagePack) => {
    setOpen(false);
    setQuery("");
    setError("");
    try {
      await startDownload(pack.id);
      setPacks(await listLanguagePacks());
      await change((l) => [...l.filter((c) => !pack.langs.includes(c)), code]);
    } catch (e) {
      if (!String(e).toLowerCase().includes("cancel")) setError(`Couldn't download ${langName(code)}: ${e}`);
    }
  };

  const remove = async (pack: LanguagePack) => {
    if (confirm !== pack.id) {
      setConfirm(pack.id);
      setTimeout(() => setConfirm((c) => (c === pack.id ? null : c)), 4000);
      return;
    }
    setConfirm(null);
    setError("");
    try {
      await deleteModel(pack.id);
      await change((l) => l.filter((c) => !pack.langs.includes(c)));
      setPacks(await listLanguagePacks());
    } catch (e) {
      setError(`Couldn't delete it: ${e}`);
    }
  };

  const q = query.trim().toLowerCase();
  const options = LANGUAGES.flatMap((l) => {
    const pack = packs.find((p) => p.langs.includes(l.code));
    if (!pack || pack.installed || downloads[pack.id] !== undefined) return [];
    if (q && !l.name.toLowerCase().includes(q) && l.code !== q && !(l.native ?? "").toLowerCase().includes(q)) return [];
    return [{ l, pack }];
  });
  const group = (title: string, list: typeof options) => list.length > 0 && (
    <>
      <div className="lang-group">{title}</div>
      {list.map(({ l, pack }) => {
        const others = pack.langs.filter((c) => c !== l.code);
        return (
          <button key={l.code} type="button" className="lang-option" onClick={() => add(l.code, pack)}>
            <span className="lang-name">
              {l.name}
              {others.length > 0 && <small className="pack-with">comes with {names(others)}</small>}
            </span>
            <span className="lang-native">{pack.size_mb} MB</span>
          </button>
        );
      })}
    </>
  );

  return (
    <div className="model-langs">
      <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 8 }}>
        <Globe size={15} color="var(--accent)" />
        <div>
          <span className="row-title" style={{ fontSize: 13 }}>Languages</span>
          <p className="row-desc" style={{ margin: 0, fontSize: 11 }}>
            Click a language to turn it on or off. Keep on only the ones you speak: fewer means fewer wrong guesses.
          </p>
        </div>
      </div>

      <ul className="pack-list">
        {installed.map((p) => (
          <li key={p.id} className="pack-row">
            <div className="lang-chips">
              {p.langs.map((c) => {
                const isOn = on.includes(c);
                return (
                  <button key={c} type="button" className={`pack-lang ${isOn ? "on" : ""}`} aria-pressed={isOn} onClick={() => toggle(c)}>
                    {isOn && <Check size={11} strokeWidth={3} />}{langName(c)}
                  </button>
                );
              })}
            </div>
            <span className="pack-size">{p.base ? "Built in" : `${p.size_mb} MB`}</span>
            {!p.base && (
              <button type="button" className="pack-delete" onClick={() => remove(p)} aria-label={`Delete the ${names(p.langs)} pack`}>
                <Trash2 size={13} />{confirm === p.id && " Click to confirm"}
              </button>
            )}
          </li>
        ))}
        {packs.filter((p) => !p.installed && downloads[p.id] !== undefined).map((p) => (
          <li key={p.id} className="pack-row">
            <span className="row-desc" style={{ flex: 1, margin: 0 }}>Downloading {names(p.langs)} ({downloads[p.id]}%)</span>
            <button type="button" className="pack-delete" onClick={() => cancelDownload(p.id)}><X size={13} /> Cancel</button>
          </li>
        ))}
      </ul>

      <div className="lang-picker" ref={boxRef}>
        <button type="button" className="lang-add" onClick={() => setOpen((o) => !o)} aria-expanded={open}>
          <Plus size={13} strokeWidth={2.6} /> Add a language
        </button>
        {open && (
          <div className="lang-pop" role="dialog" aria-label="Add a language">
            <label className="lang-search">
              <Search size={14} />
              <input ref={searchRef} value={query} onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === "Escape" && setOpen(false)} placeholder="Search languages" />
            </label>
            <div className="lang-list">
              {group("Indian languages", options.filter((o) => o.l.indian))}
              {group("Other languages", options.filter((o) => !o.l.indian))}
              {options.length === 0 && <div className="lang-empty">{q ? `No language matches "${query}"` : "You have every language."}</div>}
            </div>
          </div>
        )}
      </div>

      {error && <p className="lang-note" role="alert"><Info size={13} /><span>{error}</span></p>}
    </div>
  );
}
