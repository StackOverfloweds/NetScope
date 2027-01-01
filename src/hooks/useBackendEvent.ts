import { useEffect } from "react";
import { useNotifications } from "@/stores/notifications";
import { toAppError } from "@/utils/errors";

/** Keeps a backend subscription open while mounted. `subscribe` must be a stable reference. */
export function useBackendEvent(subscribe: () => Promise<() => void>) {
  const notify = useNotifications((state) => state.notify);
  useEffect(() => {
    const subscription = subscribe();
    subscription.catch((error) => notify("error", `Live updates are unavailable. ${toAppError(error).message}`));
    return () => {
      subscription.then((unlisten) => unlisten()).catch(() => undefined);
    };
  }, [subscribe, notify]);
}
