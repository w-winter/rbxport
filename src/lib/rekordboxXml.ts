/**
 * The tree's rekordbox xml section, as rekordbox has one: a heading, and
 * under it the folders and playlists of the XML file chosen there, to look
 * through and import from. Nothing is imported until a playlist is.
 *
 * A node's id carries the file's path, as a device node's carries its
 * stick's, so what a node opens and imports is read from the node alone:
 * `xml:<index>:<path>` for a folder or playlist at its place in the file's
 * tree, and `xml:all:<path>` for its All Tracks. The heading's id stays the
 * same whatever file is chosen, so choosing one leaves it selected.
 */
import type { RekordboxXmlFile, TrackSource, TreeNode } from "@/ipc/types";

/** The section's heading. */
export const REKORDBOX_XML_ID = "rekordboxXml";

const NODE_ID = /^xml:(all|\d+):(.*)$/s;

/** The file and the place in its tree a node of the section stands for; null for anything else. */
export function parseXmlNodeId(id: string): { path: string; node: number | null } | null {
  const match = NODE_ID.exec(id);
  if (!match?.[1] || match[2] === undefined) return null;
  return { path: match[2], node: match[1] === "all" ? null : Number(match[1]) };
}

/** The section's nodes: the heading, then the chosen file's tree under it, or a line saying none is chosen. */
export function rekordboxXmlNodes(file: RekordboxXmlFile | null): TreeNode[] {
  const heading: TreeNode = { id: REKORDBOX_XML_ID, name: "rekordbox xml", kind: "rekordboxXml", depth: 0, expanded: true };
  if (file === null) return [heading, { id: `${REKORDBOX_XML_ID}:none`, name: "No file chosen", kind: "note", depth: 1 }];
  return [
    heading,
    { id: `xml:all:${file.path}`, name: "All Tracks", kind: "xmlAllTracks", depth: 1 },
    ...file.tree.map((node): TreeNode => {
      const at = node.id.replace(/^xml:/, "");
      const folder = node.kind === "folder";
      const out: TreeNode = { id: `xml:${at}:${file.path}`, name: node.name, kind: folder ? "xmlFolder" : "xmlPlaylist", depth: node.depth };
      // A folder starts closed, as a large file's tree would otherwise run on.
      if (folder) out.expanded = false;
      if (node.childCount !== undefined) out.childCount = node.childCount;
      return out;
    }),
  ];
}

/** What a node of the section opens in the browser: the folder's, the playlist's or the whole file's tracks. */
export function rekordboxXmlSource(node: TreeNode): TrackSource | null {
  const parsed = parseXmlNodeId(node.id);
  return parsed ? { kind: "rekordboxXml", path: parsed.path, node: parsed.node } : null;
}

/** The backend's id for a folder or playlist of the file: `xml:<index>`. */
export function xmlImportId(node: TreeNode): string | null {
  const parsed = parseXmlNodeId(node.id);
  return parsed?.node === null || parsed === null ? null : `xml:${parsed.node}`;
}
