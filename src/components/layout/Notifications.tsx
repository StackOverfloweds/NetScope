import { CircleAlert, Info, X } from "lucide-react";
import { useEffect } from "react";
import { Button } from "@/components/ui/button";
import { useNotifications, type Notification } from "@/stores/notifications";

const INFO_VISIBLE_MS = 5000;

function Toast({ item }: { item: Notification }) {
  const dismiss = useNotifications((state) => state.dismiss);
  const isError = item.kind === "error";

  // Errors stay until dismissed so they cannot be missed.
  useEffect(() => {
    if (isError) return;
    const timer = setTimeout(() => dismiss(item.id), INFO_VISIBLE_MS);
    return () => clearTimeout(timer);
  }, [dismiss, isError, item.id]);

  const Icon = isError ? CircleAlert : Info;
  return (
    <li className="bg-card flex items-start gap-3 rounded-lg border p-3 shadow-lg">
      <Icon className={isError ? "text-destructive mt-1 size-4 shrink-0" : "text-primary mt-1 size-4 shrink-0"} aria-hidden />
      <p className="min-w-0 flex-1 py-0.5 break-words">{item.message}</p>
      <Button variant="ghost" size="icon" className="size-6" aria-label="Dismiss" onClick={() => dismiss(item.id)}>
        <X />
      </Button>
    </li>
  );
}

export function Notifications() {
  const items = useNotifications((state) => state.items);
  return (
    <ul aria-live="polite" aria-label="Notifications" className="fixed right-4 bottom-4 z-50 flex w-80 flex-col gap-2">
      {items.map((item) => (
        <Toast key={item.id} item={item} />
      ))}
    </ul>
  );
}
