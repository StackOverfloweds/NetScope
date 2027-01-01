import { CircleAlert } from "lucide-react";
import { toAppError } from "@/utils/errors";

export function ErrorNotice({ error }: { error: unknown }) {
  const { message, remediation } = toAppError(error);
  return (
    <div role="alert" className="border-destructive/50 bg-card flex items-start gap-3 rounded-lg border p-4">
      <CircleAlert className="text-destructive mt-0.5 size-4 shrink-0" aria-hidden />
      <div className="min-w-0 break-words">
        <p className="font-medium">{message}</p>
        {remediation && <p className="text-muted-foreground mt-1">{remediation}</p>}
      </div>
    </div>
  );
}
