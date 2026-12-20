/**
 * The tree's context menus for sections that are not the library's own
 * playlists: a stick's playlists under Devices, and the rekordbox xml
 * section's heading, folders and playlists.
 */
import type { TreeNode } from "@/ipc/types";
import { ContextMenu } from "@/components/ContextMenu";
import { deviceTreeMenu, xmlTreeMenu } from "@/lib/contextMenus";
import { runCommand } from "@/lib/commands";

type MenuAt = { x: number; y: number };

/** A stick's own playlists and folders, which its menus and renames act on. */
export function isDeviceMenuKind(kind: TreeNode["kind"]): kind is "devicePlaylists" | "deviceFolder" | "devicePlaylist" {
  return kind === "devicePlaylists" || kind === "deviceFolder" || kind === "devicePlaylist";
}

/** The rekordbox xml section's heading, folders and playlists. */
export function isXmlMenuKind(kind: TreeNode["kind"]): kind is "rekordboxXml" | "xmlFolder" | "xmlPlaylist" {
  return kind === "rekordboxXml" || kind === "xmlFolder" || kind === "xmlPlaylist";
}

export function DeviceTreeMenu({ at, node, kind, side, readOnly, onCreate, onDelete, onClose }: {
  at: MenuAt;
  node: TreeNode;
  kind: "devicePlaylists" | "deviceFolder" | "devicePlaylist";
  side: "main" | "sub";
  readOnly: boolean;
  onCreate: ((parent: TreeNode, folder: boolean) => void) | undefined;
  onDelete: ((node: TreeNode) => void) | undefined;
  onClose: () => void;
}) {
  return (
    <ContextMenu
      x={at.x}
      y={at.y}
      rows={deviceTreeMenu(kind)}
      label={kind === "deviceFolder" ? "Folder" : kind === "devicePlaylists" ? "Playlists" : "Playlist"}
      context={{ inPlaylist: false, hasFile: false, readOnly }}
      onChoose={(action) => {
        switch (action) {
          case "deviceCreatePlaylist":
            onCreate?.(node, false);
            break;
          case "deviceCreateFolder":
            onCreate?.(node, true);
            break;
          case "deviceDelete":
            onDelete?.(node);
            break;
          case "deviceImportPlaylist":
            runCommand("importPlaylist", { scope: side, subject: node.id });
            break;
        }
      }}
      onClose={onClose}
    />
  );
}

export function XmlTreeMenu({ at, node, kind, readOnly, onChoose, onImport, onClose }: {
  at: MenuAt;
  node: TreeNode;
  kind: "rekordboxXml" | "xmlFolder" | "xmlPlaylist";
  readOnly: boolean;
  onChoose: (() => void) | undefined;
  onImport: ((node: TreeNode) => void) | undefined;
  onClose: () => void;
}) {
  return (
    <ContextMenu
      x={at.x}
      y={at.y}
      rows={xmlTreeMenu(kind)}
      label={kind === "xmlFolder" ? "Folder" : kind === "xmlPlaylist" ? "Playlist" : "rekordbox xml"}
      // Choosing a file only reads it; importing writes the library.
      context={{ inPlaylist: false, hasFile: false, readOnly: readOnly && kind !== "rekordboxXml" }}
      onChoose={(action) => {
        if (action === "chooseRekordboxXml") onChoose?.();
        else onImport?.(node);
      }}
      onClose={onClose}
    />
  );
}
