/**
 * The rekordbox XML file the tree's rekordbox xml section shows, chosen in
 * the file dialog from the heading's menu. Kept while the app runs; choosing
 * again reads a new file, or the same one as it is now.
 */
import { useCallback, useMemo, useState } from "react";

import { getBackend } from "@/ipc/client";
import type { RekordboxXmlFile, TreeNode } from "@/ipc/types";
import { rekordboxXmlNodes } from "@/lib/rekordboxXml";

export interface RekordboxXml {
  /** The chosen file, or null before one is. */
  file: RekordboxXmlFile | null;
  nodes: TreeNode[];
  /** Asks for a file and reads its tree. False when the dialog was cancelled; throws when the file cannot be read. */
  choose: () => Promise<boolean>;
}

export function useRekordboxXml(): RekordboxXml {
  const [file, setFile] = useState<RekordboxXmlFile | null>(null);
  const choose = useCallback(async () => {
    const picked = await (await getBackend()).chooseRekordboxXml();
    if (picked === null) return false;
    setFile(picked);
    return true;
  }, []);
  const nodes = useMemo(() => rekordboxXmlNodes(file), [file]);
  return useMemo(() => ({ file, nodes, choose }), [file, nodes, choose]);
}
