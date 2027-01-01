import { Construction } from "lucide-react";
import { Card } from "@/components/ui/card";

/** Shown for features that do not exist yet, in place of any sample data. */
export function NotImplemented({ description, phase }: { description: string; phase: number }) {
  return (
    <Card className="flex items-start gap-4">
      <Construction className="text-muted-foreground mt-0.5 size-5 shrink-0" aria-hidden />
      <div>
        <h2 className="font-semibold">Not Implemented</h2>
        <p className="text-muted-foreground mt-1 max-w-prose">{description}</p>
        <p className="text-muted-foreground mt-1">Planned for Phase {phase}.</p>
      </div>
    </Card>
  );
}
