import { useQuery } from "@tanstack/react-query";
import { DescriptionList } from "@/components/DescriptionList";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Card, CardTitle } from "@/components/ui/card";
import { appService } from "@/services/app";

export function AboutPage() {
  const { data: info, error } = useQuery({ queryKey: ["app-info"], queryFn: appService.info, staleTime: Infinity });

  if (error) return <ErrorNotice error={error} />;
  if (!info) return <p className="text-muted-foreground">Loading…</p>;

  return (
    <Card>
      <CardTitle>NetScope</CardTitle>
      <p className="text-muted-foreground mt-1 mb-5 max-w-prose">
        Network discovery, topology and diagnostics. Use it only on networks you own or are allowed to test.
      </p>
      <DescriptionList
        rows={[
          ["Version", info.version],
          ["Operating system", info.host.osName ?? info.host.osFamily],
          ["Architecture", info.host.arch],
          ["Data folder", info.dataDir],
          ["Log folder", info.logDir],
        ]}
      />
    </Card>
  );
}
