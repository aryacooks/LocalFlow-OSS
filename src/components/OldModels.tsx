import { useEffect, useState } from "react";
import { Trash2 } from "lucide-react";
import { deleteOldModels, oldModelsSize } from "../lib/ipc";

/** Models we stopped offering still take up space: one line to delete them. Hidden when
 *  there are none. The one in use is never counted or deleted. */
export default function OldModels({ activeModel }: { activeModel: string }) {
  const [bytes, setBytes] = useState(0);
  const [confirm, setConfirm] = useState(false);
  const [error, setError] = useState("");

  const refresh = () => oldModelsSize().then(setBytes).catch(console.error);
  useEffect(() => { refresh(); }, [activeModel]);

  if (!bytes) return null;
  const size = bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.round(bytes / 1e6)} MB`;

  const remove = async () => {
    if (!confirm) {
      setConfirm(true);
      setTimeout(() => setConfirm(false), 4000);
      return;
    }
    setConfirm(false);
    setError("");
    await deleteOldModels().catch((e) => setError(String(e)));
    refresh();
  };

  return (
    <div className="old-models">
      <p className="row-desc">{error || `Older speech models you downloaded still use ${size}. LocalFlow no longer offers them.`}</p>
      <button className="button danger" onClick={remove}>
        <Trash2 size={14} /> {confirm ? "Click to confirm" : "Delete them"}
      </button>
    </div>
  );
}
