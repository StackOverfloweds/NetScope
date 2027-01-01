import { categories } from "@/features/devices/categories";
import { linkCorners, NODE, type Layout } from "./layout";
import { addressOf, isRouterOnPath } from "./pathRouter";
import { certainty, connections } from "./links";

const MARGIN = 32;
const LINE_LENGTH = 21;
const LARGEST_SIDE = 8000;

const escape = (text: string) =>
  text.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);
const shorten = (text: string, length: number) => (text.length > length ? `${text.slice(0, length - 1)}…` : text);

/** At most two lines. */
function wrap(text: string): string[] {
  const space = text.length > LINE_LENGTH ? text.lastIndexOf(" ", LINE_LENGTH) : -1;
  const lines = space > 0 ? [text.slice(0, space), text.slice(space + 1)] : [text];
  return lines.map((line) => shorten(line, LINE_LENGTH));
}

/** Draws the current view from its data, so the result is sharp and does not depend on the window. */
export function toSvg({ nodes, edges, positions, groups, isTree }: Layout): { svg: string; width: number; height: number } {
  const boxes = [...groups, ...[...positions.values()].map((position) => ({ ...position, ...NODE }))];
  const left = Math.min(...boxes.map((box) => box.x)) - MARGIN;
  const top = Math.min(...boxes.map((box) => box.y)) - MARGIN;
  const width = Math.max(...boxes.map((box) => box.x + box.width)) + MARGIN - left;
  const height = Math.max(...boxes.map((box) => box.y + box.height)) + MARGIN - top;

  const center = (id: string) => {
    const position = positions.get(id)!;
    return { x: position.x + NODE.width / 2, y: position.y + NODE.height / 2 };
  };
  const ranges = groups.map(
    (group) =>
      `<rect x="${group.x}" y="${group.y}" width="${group.width}" height="${group.height}" rx="10" fill="#eef2f4" stroke="#d3dade"/>` +
      `<text x="${group.x + 16}" y="${group.y + 27}" font-weight="600">${escape(group.label)}</text>`,
  );
  const lines = edges.map((edge) => {
    const corners = linkCorners(center(edge.source), center(edge.target), isTree);
    const points = corners.map(({ x, y }) => `${x},${y}`).join(" ");
    const style = certainty(edge);
    return (
      `<polyline points="${points}" fill="none" stroke="${connections[edge.connection].exportColor}" ` +
      `stroke-width="${style.width}"${style.dash ? ` stroke-dasharray="${style.dash}"` : ""}>` +
      `<title>${escape(`${connections[edge.connection].label}, ${style.label}`)}</title></polyline>`
    );
  });
  const cards = nodes.map((node) => {
    const { x, y } = positions.get(node.id)!;
    const ip = addressOf(node);
    const category = node.category === "unknown" || isRouterOnPath(node) ? null : categories[node.category].label;
    const detail = [ip, category]
      .filter((part) => part && !node.label.startsWith(part))
      .join(" · ");
    const titles = detail ? [shorten(node.label, LINE_LENGTH)] : wrap(node.label);
    const firstLine = detail || titles.length > 1 ? 24 : 33;
    const isGuess = node.kind === "unknown_device" && !isRouterOnPath(node);
    return (
      `<rect x="${x}" y="${y}" width="${NODE.width}" height="${NODE.height}" rx="8" fill="#fff" stroke="#8d9aa3"${isGuess ? ' stroke-dasharray="5 4"' : ""}/>` +
titles.map((line, index) => `<text x="${x + 12}" y="${y + firstLine + index * 18}" font-weight="600">${escape(line)}</text>`).join("") +
      (detail ? `<text x="${x + 12}" y="${y + 42}" fill="#55636d" font-size="11">${escape(shorten(detail, 28))}</text>` : "")
    );
  });
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="${left} ${top} ${width} ${height}" ` +
    `font-family="sans-serif" font-size="13" fill="#1d2b33"><rect x="${left}" y="${top}" width="${width}" height="${height}" fill="#fff"/>` +
    `${[...ranges, ...lines, ...cards].join("")}</svg>`;
  return { svg, width, height };
}

/** Returns Base64 without the data URL prefix. */
export async function toPng(layout: Layout): Promise<string> {
  const { svg, width, height } = toSvg(layout);
  const image = new Image();
  image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  await image.decode();
  const scale = Math.min(2, LARGEST_SIDE / Math.max(width, height));
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(width * scale);
  canvas.height = Math.round(height * scale);
  const context = canvas.getContext("2d");
  if (!context) throw new Error("This system cannot draw images");
  context.drawImage(image, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL("image/png").split(",")[1]!;
}
