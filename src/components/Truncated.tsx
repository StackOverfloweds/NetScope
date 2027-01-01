/** Keeps long names from pushing other table columns out of view. The full text is in the tooltip. */
export function Truncated({ text }: { text: string }) {
  return (
    <span className="inline-block max-w-44 truncate align-bottom" title={text}>
      {text}
    </span>
  );
}
