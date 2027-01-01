import { useQuery } from "@tanstack/react-query";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Card, CardTitle } from "@/components/ui/card";
import { appService } from "@/services/app";

export function AboutPage() {
  const { data: info, error } = useQuery({ queryKey: ["app-info"], queryFn: appService.info, staleTime: Infinity });

  if (error) return <ErrorNotice error={error} />;
  if (!info) return <p className="text-muted-foreground">Loading…</p>;

  const rows = [
    ["Version", info.version],
    ["Operating system", info.host.osName ?? info.host.osFamily],
    ["Architecture", info.host.arch],
    ["Data folder", info.dataDir],
    ["Log folder", info.logDir],
  ];
  return (
    <Card>
      <CardTitle>NetScope</CardTitle>
      <p className="text-muted-foreground mt-1 max-w-prose">
        Network discovery, topology and diagnostics. Use it only on networks you own or are allowed to test.
      </p>
      <dl className="mt-5 grid grid-cols-[max-content_1fr] gap-x-8 gap-y-3">
        {rows.map(([label, value]) => (
          <div key={label} className="contents">
            <dt className="text-muted-foreground">{label}</dt>
            <dd className="min-w-0 break-all select-text">{value}</dd>
          </div>
        ))}
      </dl>
    </Card>
  );
}
